//! Thin bridge between the simulation and the UI (architecture rule 3).
//!
//! The app starts in the main menu, without a mission. Once one is open, a
//! background thread advances it every 100 ms and sends each `Update` to the UI
//! as the event `sim://update`. The UI only ever sees the `PlayerPicture`, never
//! the `WorldState`, and the `Debrief` only after the mission (rule 1).

mod session;
mod store;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use sim::{
    Campaign, CampaignError, CampaignView, Cell, Command, Difficulty, Facility, Mission, Operation,
    Plan, ReplayFrame, Tick, UnitClass,
};
use tauri::{AppHandle, Emitter, Manager, State};

use session::{Phase, SPEEDS, Session, SessionError, View};
use store::{Progress, Settings, Store};

/// The missions of the game, in story order: id and file. A new mission is
/// a JSON file plus one line here.
const MISSIONS: [(&str, &str); 2] = [
    ("training", include_str!("../../missions/training.json")),
    ("nightlight", NIGHTLIGHT),
];
const NIGHTLIGHT: &str = include_str!("../../missions/nachtlicht.json");
/// Id of a mission loaded from `FOG_MISSION`.
const CUSTOM: &str = "custom";
/// Id of a generated campaign operation (M8).
const OPERATION: &str = "operation";
/// One tick of game time in real time (1:1).
const TICK: Duration = Duration::from_millis(100);
const UPDATE_EVENT: &str = "sim://update";

/// Everything behind the window: the open mission (none in the main menu),
/// the save file, and the seed `FOG_SEED` asks for the first run.
struct App {
    session: Option<Session>,
    store: Store,
    first_seed: Option<u64>,
    /// Mission from `FOG_MISSION`, listed after the others.
    custom: Option<Mission>,
    /// The campaign operation that is open, until its result is settled.
    operation: Option<Operation>,
}

/// Shared between the ticker thread and the Tauri commands.
type Shared = Arc<Mutex<App>>;

fn lock(shared: &Shared) -> MutexGuard<'_, App> {
    // A panic while holding the lock leaves the state usable for display.
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A mission as the main menu lists it.
#[derive(Debug, Clone, Serialize)]
struct MissionEntry {
    id: String,
    name: String,
    /// Key of its texts in the language file.
    text_key: Option<String>,
    training: bool,
    time_limit: Tick,
    squads: usize,
}

/// Why the UI's request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum BridgeError {
    /// In the main menu: no mission is open.
    NoMission,
    UnknownMission,
    Invalid {
        message: String,
    },
    Session {
        error: SessionError,
    },
    /// No campaign started yet.
    NoCampaign,
    Campaign {
        error: CampaignError,
    },
    /// Operations are played once: no restart, no second try of the same night.
    NoRestart,
}

impl From<CampaignError> for BridgeError {
    fn from(error: CampaignError) -> Self {
        BridgeError::Campaign { error }
    }
}

impl From<SessionError> for BridgeError {
    fn from(error: SessionError) -> Self {
        BridgeError::Session { error }
    }
}

impl App {
    fn mission(&self, id: &str) -> Result<Mission, BridgeError> {
        if id == CUSTOM {
            return self.custom.clone().ok_or(BridgeError::UnknownMission);
        }
        let (_, json) = MISSIONS
            .iter()
            .find(|(m, _)| *m == id)
            .ok_or(BridgeError::UnknownMission)?;
        Mission::from_json(json).map_err(|e| BridgeError::Invalid {
            message: e.to_string(),
        })
    }

    fn campaign(&mut self) -> Result<&mut Campaign, BridgeError> {
        self.store
            .data
            .campaign
            .as_mut()
            .ok_or(BridgeError::NoCampaign)
    }

    /// Settles the open operation once its mission is over: pays out,
    /// captures or reinforces the outpost. Called by the ticker.
    fn settle_operation(&mut self) {
        let Some(session) = self.session.as_ref().filter(|s| s.id() == OPERATION) else {
            return;
        };
        let Some(outcome) = session.outcome() else {
            return;
        };
        let verdict = session.verdict();
        let strengths = session.squad_strengths();
        if let (Some(op), Some(campaign)) =
            (self.operation.take(), self.store.data.campaign.as_mut())
        {
            campaign.finish(&op, &outcome, verdict, &strengths);
        }
    }

    fn session(&mut self) -> Result<&mut Session, BridgeError> {
        self.session.as_mut().ok_or(BridgeError::NoMission)
    }

    /// Writes the save file. A failure only costs the progress, never the game.
    fn save(&self) {
        if let Err(e) = self.store.save() {
            eprintln!("could not save: {e}");
        }
    }
}

/// The open mission, or `None` in the main menu.
#[tauri::command]
fn get_view(state: State<'_, Shared>) -> Option<View> {
    lock(&state).session.as_ref().map(Session::view)
}

#[tauri::command]
fn list_missions(state: State<'_, Shared>) -> Vec<MissionEntry> {
    let app = lock(&state);
    let custom = app.custom.iter().map(|m| (CUSTOM, m.clone()));
    MISSIONS
        .iter()
        .filter_map(|(id, json)| Mission::from_json(json).ok().map(|m| (*id, m)))
        .chain(custom)
        .map(|(id, m)| MissionEntry {
            id: id.to_owned(),
            name: m.name.clone(),
            text_key: m.text_key.clone(),
            training: m.tutorial.is_some(),
            time_limit: m.time_limit(),
            squads: m.squads.len(),
        })
        .collect()
}

/// Opens a mission at its briefing, with a new night (seed).
#[tauri::command]
fn open_mission(id: String, state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let mission = app.mission(&id)?;
    let seed = app.first_seed.take().unwrap_or_else(fresh_seed);
    let session = Session::new(&id, mission, seed);
    let view = session.view();
    app.session = Some(session);
    app.operation = None;
    Ok(view)
}

/// Back to the main menu. The open mission is dropped.
#[tauri::command]
fn close_mission(state: State<'_, Shared>) {
    let mut app = lock(&state);
    app.session = None;
    app.operation = None;
}

#[tauri::command]
fn issue_command(command: Command, state: State<'_, Shared>) -> Result<(), BridgeError> {
    Ok(lock(&state).session()?.issue(command)?)
}

#[tauri::command]
fn set_paused(paused: bool, state: State<'_, Shared>) -> Result<(), BridgeError> {
    lock(&state).session()?.set_paused(paused);
    Ok(())
}

#[tauri::command]
fn set_speed(speed: u8, state: State<'_, Shared>) -> Result<(), BridgeError> {
    Ok(lock(&state).session()?.set_speed(speed)?)
}

/// Moves between the phases before the mission and stores the plan draft.
#[tauri::command]
fn set_plan(phase: Phase, plan: Plan, state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let session = app.session()?;
    session.plan(phase, plan)?;
    Ok(session.view())
}

/// Starts the mission at the player's default speed and counts the attempt.
#[tauri::command]
fn start_mission(plan: Plan, state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let speed = app.store.data.settings.start_speed;
    let session = app.session()?;
    session.start(plan, speed)?;
    let view = session.view();
    let id = session.id().to_owned();
    if id == OPERATION {
        // Borrow the `App` behind the lock once, so that two of its fields can
        // be borrowed separately (through the guard they count as one borrow).
        let app = &mut *app;
        if let (Some(op), Some(campaign)) = (&app.operation, app.store.data.campaign.as_mut()) {
            campaign.begin(op);
        }
    } else {
        app.store.data.progress.started(&id);
    }
    app.save();
    Ok(view)
}

/// Back to the start: the same night again (`same_seed`) or a new one.
#[tauri::command]
fn restart(same_seed: bool, state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let session = app.session()?;
    if session.id() == OPERATION {
        return Err(BridgeError::NoRestart);
    }
    let seed = if same_seed {
        session.seed()
    } else {
        fresh_seed()
    };
    session.restart(seed);
    Ok(session.view())
}

/// One moment of the finished run with the truth (debrief only).
#[tauri::command]
fn replay_frame(tick: Tick, state: State<'_, Shared>) -> Result<ReplayFrame, BridgeError> {
    Ok(lock(&state).session()?.replay_frame(tick)?)
}

/// The player clicked "continue" on the instructor's card.
#[tauri::command]
fn tutorial_continue(state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let session = app.session()?;
    session.tutorial_continue();
    Ok(session.view())
}

/// The player skipped the rest of the training's steps (the mission goes on).
#[tauri::command]
fn tutorial_skip(state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let session = app.session()?;
    session.tutorial_skip();
    Ok(session.view())
}

/// The running campaign as the base screen shows it, or `None`.
#[tauri::command]
fn get_campaign(state: State<'_, Shared>) -> Option<CampaignView> {
    lock(&state)
        .store
        .data
        .campaign
        .as_ref()
        .map(Campaign::view)
}

/// Starts a new campaign in a new region. A running one is replaced.
#[tauri::command]
fn new_campaign(difficulty: Difficulty, state: State<'_, Shared>) -> CampaignView {
    let mut app = lock(&state);
    let seed = app.first_seed.take().unwrap_or_else(fresh_seed);
    let campaign = Campaign::start(seed, difficulty);
    let view = campaign.view();
    app.store.data.campaign = Some(campaign);
    app.save();
    view
}

/// Runs one change on the campaign, saves it and returns the new view.
fn with_campaign(
    state: &State<'_, Shared>,
    change: impl FnOnce(&mut Campaign) -> Result<(), CampaignError>,
) -> Result<CampaignView, BridgeError> {
    let mut app = lock(state);
    let campaign = app.campaign()?;
    change(campaign)?;
    let view = campaign.view();
    app.save();
    Ok(view)
}

#[tauri::command]
fn build_facility(
    facility: Facility,
    state: State<'_, Shared>,
) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.build(facility))
}

#[tauri::command]
fn recruit_unit(class: UnitClass, state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.recruit(class).map(|_| ()))
}

#[tauri::command]
fn form_group(units: Vec<String>, state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.form_group(&units).map(|_| ()))
}

#[tauri::command]
fn disband_group(group: u32, state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.disband_group(group))
}

#[tauri::command]
fn move_group(group: u32, to: Cell, state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.move_group(group, to))
}

/// An auto-resolved attack. The result is in the view's log.
#[tauri::command]
fn attack(group: u32, target: Cell, state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, |c| c.attack(group, target).map(|_| ()))
}

#[tauri::command]
fn end_day(state: State<'_, Shared>) -> Result<CampaignView, BridgeError> {
    with_campaign(&state, Campaign::end_day)
}

/// Generates the operation of a group against the outpost next to it and
/// opens it at its briefing. Fuel is paid when the mission starts.
#[tauri::command]
fn launch_operation(
    group: u32,
    outpost: u32,
    state: State<'_, Shared>,
) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let op = app.campaign()?.prepare_group(group, outpost)?;
    let session = Session::new(OPERATION, op.mission.clone(), op.seed);
    let view = session.view();
    app.session = Some(session);
    app.operation = Some(op);
    Ok(view)
}

/// Opens a battle the player commands (M10): the group takes the
/// neighbouring cell or holds its ground. Fuel is paid when it starts.
#[tauri::command]
fn launch_battle(group: u32, target: Cell, state: State<'_, Shared>) -> Result<View, BridgeError> {
    let mut app = lock(&state);
    let op = app.campaign()?.prepare_battle(group, target)?;
    let session = Session::new(OPERATION, op.mission.clone(), op.seed);
    let view = session.view();
    app.session = Some(session);
    app.operation = Some(op);
    Ok(view)
}

#[tauri::command]
fn get_settings(state: State<'_, Shared>) -> Settings {
    lock(&state).store.data.settings.clone()
}

/// Stores the settings and applies the window mode. Returns them as kept.
#[tauri::command]
fn save_settings(settings: Settings, app: AppHandle, state: State<'_, Shared>) -> Settings {
    let settings = settings.clamped(&SPEEDS);
    {
        let mut shared = lock(&state);
        shared.store.data.settings = settings.clone();
        shared.save();
    }
    apply_window(&app, &settings);
    settings
}

#[tauri::command]
fn get_progress(state: State<'_, Shared>) -> Progress {
    lock(&state).store.data.progress.clone()
}

#[tauri::command]
fn mark_intro_seen(state: State<'_, Shared>) {
    let mut app = lock(&state);
    app.store.data.progress.intro_seen = true;
    app.save();
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

fn apply_window(app: &AppHandle, settings: &Settings) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_fullscreen(settings.fullscreen);
    }
}

/// A new seed for every run, from the clock. The simulation itself never reads
/// the clock (architecture rule 2): the seed is all it gets.
fn fresh_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // Keep it short enough to read off the screen and type into FOG_SEED.
    (nanos % 1_000_000) as u64
}

/// `FOG_MISSION` (path to a JSON file) opens that mission straight away instead
/// of the menu. `FOG_SEED` sets the seed of the first run.
fn load_app(store: Store) -> Result<App, String> {
    let first_seed = match std::env::var("FOG_SEED") {
        Ok(s) => Some(s.parse().map_err(|e| format!("FOG_SEED {s:?}: {e}"))?),
        Err(_) => None,
    };
    let mut app = App {
        session: None,
        store,
        first_seed,
        custom: None,
        operation: None,
    };
    if let Ok(path) = std::env::var("FOG_MISSION") {
        let json = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let mission = Mission::from_json(&json).map_err(|e| format!("invalid mission: {e}"))?;
        let seed = app.first_seed.take().unwrap_or_else(fresh_seed);
        app.session = Some(Session::new(CUSTOM, mission.clone(), seed));
        app.custom = Some(mission);
    }
    Ok(app)
}

fn spawn_ticker(handle: AppHandle, shared: Shared) {
    std::thread::spawn(move || {
        let mut next = Instant::now() + TICK;
        loop {
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            next += TICK;
            // After a long stall (e.g. suspend) skip ahead instead of racing to catch up.
            if Instant::now() > next + 5 * TICK {
                next = Instant::now() + TICK;
            }
            let update = {
                let mut app = lock(&shared);
                let Some(session) = app.session.as_mut() else {
                    continue;
                };
                let update = session.tick();
                // The tick that ends the mission: note it in the progress.
                let ended = update.as_ref().is_some_and(|u| u.phase == Phase::Debrief);
                if let Some(verdict) = session.verdict().filter(|_| ended) {
                    let (id, training) = (session.id().to_owned(), session.is_training());
                    if id == OPERATION {
                        app.settle_operation();
                    } else {
                        app.store.data.progress.finished(&id, verdict, training);
                    }
                    app.save();
                }
                update
            };
            if let Some(update) = update {
                if handle.emit(UPDATE_EVENT, update).is_err() {
                    break;
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Update check at start (M9): signed releases on GitHub.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let dir = app.path().app_data_dir().ok();
            let store = Store::load(dir.as_deref(), &SPEEDS);
            apply_window(app.handle(), &store.data.settings);
            let shared: Shared = Arc::new(Mutex::new(load_app(store)?));
            app.manage(Arc::clone(&shared));
            spawn_ticker(app.handle().clone(), shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_view,
            list_missions,
            open_mission,
            close_mission,
            issue_command,
            set_paused,
            set_speed,
            set_plan,
            start_mission,
            restart,
            replay_frame,
            tutorial_continue,
            tutorial_skip,
            get_settings,
            save_settings,
            get_progress,
            mark_intro_seen,
            get_campaign,
            new_campaign,
            build_facility,
            recruit_unit,
            form_group,
            disband_group,
            move_group,
            attack,
            end_day,
            launch_operation,
            launch_battle,
            quit
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Codeword;
    use store::SaveFile;

    #[test]
    fn an_operation_is_paid_at_the_start_and_settled_once_at_the_end() {
        let mut campaign = Campaign::new(3);
        let id = campaign.region.outposts[0].id;
        let squads: Vec<String> = campaign.roster.iter().map(|u| u.callsign.clone()).collect();
        let group = campaign.form_group(&squads).unwrap();
        let target = campaign.region.outposts[0].cell;
        campaign.groups[0].cell = campaign
            .region
            .neighbours(target)
            .find(|&n| campaign.region.is_land(n))
            .unwrap();
        let op = campaign.prepare_group(group, id).unwrap();
        let mut app = App {
            session: Some(Session::new(OPERATION, op.mission.clone(), op.seed)),
            store: Store {
                path: None,
                data: SaveFile {
                    campaign: Some(campaign),
                    ..SaveFile::default()
                },
            },
            first_seed: None,
            custom: None,
            operation: Some(op.clone()),
        };
        let session = app.session.as_mut().unwrap();
        let plan = session.view().plan;
        session.plan(Phase::Briefing, plan.clone()).unwrap();
        session.start(plan, 4).unwrap();
        app.campaign().unwrap().begin(&op);
        // Everyone back to the pickup: the operation ends as aborted.
        let session = app.session.as_mut().unwrap();
        session
            .issue(Command::Codeword {
                word: Codeword::Abort,
            })
            .unwrap();
        while session.outcome().is_none() {
            session.tick();
        }
        app.settle_operation();
        app.settle_operation();
        let c = app.store.data.campaign.as_ref().unwrap();
        assert_eq!(c.credits, sim::START_CREDITS - op.sortie_cost);
        let settled = c
            .log
            .iter()
            .filter(|e| matches!(e, sim::LogEntry::Operation { .. }))
            .count();
        assert_eq!(settled, 1, "settled once");
        assert!(c.group(group).unwrap().fought);
        assert!(app.operation.is_none());
    }

    #[test]
    fn a_commanded_battle_runs_through_the_session_and_is_settled() {
        let mut campaign = Campaign::new(3);
        let squads: Vec<String> = campaign.roster.iter().map(|u| u.callsign.clone()).collect();
        let group = campaign.form_group(&squads).unwrap();
        let target = campaign.region.outposts[0].cell;
        campaign.groups[0].cell = campaign
            .region
            .neighbours(target)
            .find(|&n| campaign.region.is_land(n))
            .unwrap();
        let op = campaign.prepare_battle(group, target).unwrap();
        let mut app = App {
            session: Some(Session::new(OPERATION, op.mission.clone(), op.seed)),
            store: Store {
                path: None,
                data: SaveFile {
                    campaign: Some(campaign),
                    ..SaveFile::default()
                },
            },
            first_seed: None,
            custom: None,
            operation: Some(op.clone()),
        };
        let session = app.session.as_mut().unwrap();
        let plan = session.view().plan;
        session.plan(Phase::Briefing, plan.clone()).unwrap();
        session.start(plan, 4).unwrap();
        app.campaign().unwrap().begin(&op);
        // No orders: the squads stay at the start line until time runs out.
        let session = app.session.as_mut().unwrap();
        while session.outcome().is_none() {
            session.tick();
        }
        app.settle_operation();
        let c = app.store.data.campaign.as_ref().unwrap();
        assert!(matches!(
            c.log.last(),
            Some(sim::LogEntry::Battle { won: false, .. })
        ));
        assert!(app.operation.is_none());
    }

    #[test]
    fn every_listed_mission_is_valid_and_its_next_mission_exists() {
        for (id, json) in MISSIONS {
            let m = Mission::from_json(json).unwrap_or_else(|e| panic!("{id}: {e}"));
            if let Some(next) = &m.next_mission {
                assert!(MISSIONS.iter().any(|(i, _)| i == next), "{id} -> {next}");
            }
        }
        assert_eq!(
            MISSIONS[0].0, "training",
            "the story starts with the training"
        );
    }
}
