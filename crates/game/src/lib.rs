//! Everything between the simulation and a screen: the open mission, the
//! campaign, the save file. Free of any UI toolkit, so the native app
//! (`crates/app`) and the Tauri shell (`src-tauri`) share it, and it is tested
//! like any other Rust code.
//!
//! The UI only ever sees the `PlayerPicture`, never the `WorldState`, and the
//! `Debrief` only after the mission (architecture rule 1).

mod session;
mod store;

use std::path::Path;

use serde::Serialize;
use sim::{
    Campaign, CampaignError, CampaignView, Cell, Command, Difficulty, Facility, Mission, Operation,
    Plan, ReplayFrame, Tick, UnitClass,
};

pub use session::{Phase, SPEEDS, Session, SessionError, Update, View};
pub use store::{FILE, MissionRecord, Progress, SaveFile, Settings, Store};

/// The missions of the game, in story order: id and file. A new mission is
/// a JSON file plus one line here.
pub const MISSIONS: [(&str, &str); 2] = [
    ("training", include_str!("../../../missions/training.json")),
    ("nightlight", NIGHTLIGHT),
];
const NIGHTLIGHT: &str = include_str!("../../../missions/nachtlicht.json");
/// Id of a mission loaded from `FOG_MISSION`.
pub const CUSTOM: &str = "custom";
/// Id of a generated campaign operation (M8).
pub const OPERATION: &str = "operation";
/// One tick of game time in real time (1:1), in milliseconds.
pub const TICK_MS: u64 = 100;
/// Folder name of the save file inside the platform's data folder. Kept from
/// the Tauri version, so the progress carries over.
pub const APP_ID: &str = "local.fogofcommand.app";

/// A mission as the main menu lists it.
#[derive(Debug, Clone, Serialize)]
pub struct MissionEntry {
    pub id: String,
    pub name: String,
    /// Key of its texts in the language file.
    pub text_key: Option<String>,
    pub training: bool,
    pub time_limit: Tick,
    pub squads: usize,
}

/// Why the UI's request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GameError {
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

impl From<CampaignError> for GameError {
    fn from(error: CampaignError) -> Self {
        GameError::Campaign { error }
    }
}

impl From<SessionError> for GameError {
    fn from(error: SessionError) -> Self {
        GameError::Session { error }
    }
}

/// Everything behind the window: the open mission (none in the main menu),
/// the save file, and the seed `FOG_SEED` asks for the first run.
pub struct Game {
    session: Option<Session>,
    store: Store,
    first_seed: Option<u64>,
    /// Mission from `FOG_MISSION`, listed after the others.
    custom: Option<Mission>,
    /// The campaign operation that is open, until its result is settled.
    operation: Option<Operation>,
}

impl Game {
    /// Loads the save file from `dir` (`None`: nothing is saved). Reads
    /// `FOG_SEED` (seed of the first run) and `FOG_MISSION` (path to a JSON
    /// file, opened straight away instead of the menu).
    pub fn load(dir: Option<&Path>) -> Result<Self, String> {
        let first_seed = match std::env::var("FOG_SEED") {
            Ok(s) => Some(s.parse().map_err(|e| format!("FOG_SEED {s:?}: {e}"))?),
            Err(_) => None,
        };
        let mut game = Self::new(Store::load(dir, &SPEEDS), first_seed);
        if let Ok(path) = std::env::var("FOG_MISSION") {
            let json = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
            let mission = Mission::from_json(&json).map_err(|e| format!("invalid mission: {e}"))?;
            let seed = game.next_seed();
            game.session = Some(Session::new(CUSTOM, mission.clone(), seed));
            game.custom = Some(mission);
        }
        Ok(game)
    }

    pub fn new(store: Store, first_seed: Option<u64>) -> Self {
        Self {
            session: None,
            store,
            first_seed,
            custom: None,
            operation: None,
        }
    }

    fn next_seed(&mut self) -> u64 {
        self.first_seed.take().unwrap_or_else(fresh_seed)
    }

    fn mission(&self, id: &str) -> Result<Mission, GameError> {
        if id == CUSTOM {
            return self.custom.clone().ok_or(GameError::UnknownMission);
        }
        let (_, json) = MISSIONS
            .iter()
            .find(|(m, _)| *m == id)
            .ok_or(GameError::UnknownMission)?;
        Mission::from_json(json).map_err(|e| GameError::Invalid {
            message: e.to_string(),
        })
    }

    fn campaign_mut(&mut self) -> Result<&mut Campaign, GameError> {
        self.store
            .data
            .campaign
            .as_mut()
            .ok_or(GameError::NoCampaign)
    }

    fn session_mut(&mut self) -> Result<&mut Session, GameError> {
        self.session.as_mut().ok_or(GameError::NoMission)
    }

    /// Writes the save file. A failure only costs the progress, never the game.
    fn save(&self) {
        if let Err(e) = self.store.save() {
            eprintln!("could not save: {e}");
        }
    }

    /// Settles the open operation once its mission is over: pays out,
    /// captures or reinforces the outpost.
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

    // --- Missions -------------------------------------------------------

    /// The open mission, or `None` in the main menu.
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn view(&self) -> Option<View> {
        self.session.as_ref().map(Session::view)
    }

    pub fn missions(&self) -> Vec<MissionEntry> {
        let custom = self.custom.iter().map(|m| (CUSTOM, m.clone()));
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
    pub fn open_mission(&mut self, id: &str) -> Result<View, GameError> {
        let mission = self.mission(id)?;
        let seed = self.next_seed();
        let session = Session::new(id, mission, seed);
        let view = session.view();
        self.session = Some(session);
        self.operation = None;
        Ok(view)
    }

    /// Back to the main menu. The open mission is dropped.
    pub fn close_mission(&mut self) {
        self.session = None;
        self.operation = None;
    }

    pub fn issue(&mut self, command: Command) -> Result<(), GameError> {
        Ok(self.session_mut()?.issue(command)?)
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), GameError> {
        self.session_mut()?.set_paused(paused);
        Ok(())
    }

    pub fn set_speed(&mut self, speed: u8) -> Result<(), GameError> {
        Ok(self.session_mut()?.set_speed(speed)?)
    }

    /// Moves between the phases before the mission and stores the plan draft.
    pub fn set_plan(&mut self, phase: Phase, plan: Plan) -> Result<View, GameError> {
        let session = self.session_mut()?;
        session.plan(phase, plan)?;
        Ok(session.view())
    }

    /// Starts the mission at the player's default speed and counts the attempt.
    pub fn start_mission(&mut self, plan: Plan) -> Result<View, GameError> {
        let speed = self.store.data.settings.start_speed;
        let session = self.session_mut()?;
        session.start(plan, speed)?;
        let view = session.view();
        let id = session.id().to_owned();
        if id == OPERATION {
            if let (Some(op), Some(campaign)) = (&self.operation, self.store.data.campaign.as_mut())
            {
                campaign.begin(op);
            }
        } else {
            self.store.data.progress.started(&id);
        }
        self.save();
        Ok(view)
    }

    /// Back to the start: the same night again (`same_seed`) or a new one.
    pub fn restart(&mut self, same_seed: bool) -> Result<View, GameError> {
        let session = self.session_mut()?;
        if session.id() == OPERATION {
            return Err(GameError::NoRestart);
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
    pub fn replay_frame(&self, tick: Tick) -> Result<ReplayFrame, GameError> {
        let session = self.session.as_ref().ok_or(GameError::NoMission)?;
        Ok(session.replay_frame(tick)?)
    }

    pub fn tutorial_continue(&mut self) -> Result<View, GameError> {
        let session = self.session_mut()?;
        session.tutorial_continue();
        Ok(session.view())
    }

    pub fn tutorial_skip(&mut self) -> Result<View, GameError> {
        let session = self.session_mut()?;
        session.tutorial_skip();
        Ok(session.view())
    }

    /// One real-time tick (every `TICK_MS`). When the mission ends, notes the
    /// result in the progress or settles the operation, and saves.
    pub fn tick(&mut self) -> Option<Update> {
        let session = self.session.as_mut()?;
        let update = session.tick();
        let ended = update.as_ref().is_some_and(|u| u.phase == Phase::Debrief);
        if let Some(verdict) = session.verdict().filter(|_| ended) {
            let (id, training) = (session.id().to_owned(), session.is_training());
            if id == OPERATION {
                self.settle_operation();
            } else {
                self.store.data.progress.finished(&id, verdict, training);
            }
            self.save();
        }
        update
    }

    // --- Campaign -------------------------------------------------------

    /// The running campaign as the base screen shows it, or `None`.
    pub fn campaign(&self) -> Option<CampaignView> {
        self.store.data.campaign.as_ref().map(Campaign::view)
    }

    /// Starts a new campaign in a new region. A running one is replaced.
    pub fn new_campaign(&mut self, difficulty: Difficulty) -> CampaignView {
        let seed = self.next_seed();
        let campaign = Campaign::start(seed, difficulty);
        let view = campaign.view();
        self.store.data.campaign = Some(campaign);
        self.save();
        view
    }

    /// Runs one change on the campaign, saves it and returns the new view.
    fn with_campaign(
        &mut self,
        change: impl FnOnce(&mut Campaign) -> Result<(), CampaignError>,
    ) -> Result<CampaignView, GameError> {
        let campaign = self.campaign_mut()?;
        change(campaign)?;
        let view = campaign.view();
        self.save();
        Ok(view)
    }

    pub fn build_facility(&mut self, facility: Facility) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.build(facility))
    }

    pub fn recruit_unit(&mut self, class: UnitClass) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.recruit(class).map(|_| ()))
    }

    pub fn form_group(&mut self, units: &[String]) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.form_group(units).map(|_| ()))
    }

    pub fn disband_group(&mut self, group: u32) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.disband_group(group))
    }

    pub fn move_group(&mut self, group: u32, to: Cell) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.move_group(group, to))
    }

    /// An auto-resolved attack. The result is in the view's log.
    pub fn attack(&mut self, group: u32, target: Cell) -> Result<CampaignView, GameError> {
        self.with_campaign(|c| c.attack(group, target).map(|_| ()))
    }

    pub fn end_day(&mut self) -> Result<CampaignView, GameError> {
        self.with_campaign(Campaign::end_day)
    }

    /// Generates the operation of a group against the outpost next to it and
    /// opens it at its briefing. Fuel is paid when the mission starts.
    pub fn launch_operation(&mut self, group: u32, outpost: u32) -> Result<View, GameError> {
        let op = self.campaign_mut()?.prepare_group(group, outpost)?;
        Ok(self.open_operation(op))
    }

    /// Opens a battle the player commands (M10): the group takes the
    /// neighbouring cell or holds its ground. Fuel is paid when it starts.
    pub fn launch_battle(&mut self, group: u32, target: Cell) -> Result<View, GameError> {
        let op = self.campaign_mut()?.prepare_battle(group, target)?;
        Ok(self.open_operation(op))
    }

    fn open_operation(&mut self, op: Operation) -> View {
        let session = Session::new(OPERATION, op.mission.clone(), op.seed);
        let view = session.view();
        self.session = Some(session);
        self.operation = Some(op);
        view
    }

    // --- Settings and progress -----------------------------------------

    pub fn settings(&self) -> &Settings {
        &self.store.data.settings
    }

    /// Stores the settings. Returns them as kept.
    pub fn save_settings(&mut self, settings: Settings) -> Settings {
        self.store.data.settings = settings.clamped(&SPEEDS);
        self.save();
        self.store.data.settings.clone()
    }

    pub fn progress(&self) -> &Progress {
        &self.store.data.progress
    }

    pub fn mark_intro_seen(&mut self) {
        self.store.data.progress.intro_seen = true;
        self.save();
    }
}

/// A new seed for every run, from the clock. The simulation itself never reads
/// the clock (architecture rule 2): the seed is all it gets.
pub fn fresh_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // Keep it short enough to read off the screen and type into FOG_SEED.
    (nanos % 1_000_000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Codeword;

    fn with_campaign(campaign: Campaign) -> Game {
        Game::new(
            Store {
                path: None,
                data: SaveFile {
                    campaign: Some(campaign),
                    ..SaveFile::default()
                },
            },
            None,
        )
    }

    /// A campaign whose first group stands next to the first outpost.
    fn campaign_next_to_outpost() -> (Campaign, u32) {
        let mut campaign = Campaign::new(3);
        let squads: Vec<String> = campaign.roster.iter().map(|u| u.callsign.clone()).collect();
        let group = campaign.form_group(&squads).unwrap();
        let target = campaign.region.outposts[0].cell;
        campaign.groups[0].cell = campaign
            .region
            .neighbours(target)
            .find(|&n| campaign.region.is_land(n))
            .unwrap();
        (campaign, group)
    }

    fn start(game: &mut Game) {
        let plan = game.view().unwrap().plan;
        game.set_plan(Phase::Briefing, plan.clone()).unwrap();
        game.start_mission(plan).unwrap();
        game.set_speed(4).unwrap();
    }

    #[test]
    fn an_operation_is_paid_at_the_start_and_settled_once_at_the_end() {
        let (campaign, group) = campaign_next_to_outpost();
        let outpost = campaign.region.outposts[0].id;
        let mut game = with_campaign(campaign);
        game.launch_operation(group, outpost).unwrap();
        let cost = game.operation.as_ref().unwrap().sortie_cost;
        start(&mut game);
        // Everyone back to the pickup: the operation ends as aborted.
        game.issue(Command::Codeword {
            word: Codeword::Abort,
        })
        .unwrap();
        while game.session().unwrap().outcome().is_none() {
            game.tick();
        }
        game.settle_operation();
        let c = game.store.data.campaign.as_ref().unwrap();
        assert_eq!(c.credits, sim::START_CREDITS - cost);
        let settled = c
            .log
            .iter()
            .filter(|e| matches!(e, sim::LogEntry::Operation { .. }))
            .count();
        assert_eq!(settled, 1, "settled once");
        assert!(c.group(group).unwrap().fought);
        assert!(game.operation.is_none());
        assert!(matches!(game.restart(true), Err(GameError::NoRestart)));
    }

    #[test]
    fn a_commanded_battle_runs_through_the_session_and_is_settled() {
        let (campaign, group) = campaign_next_to_outpost();
        let target = campaign.region.outposts[0].cell;
        let mut game = with_campaign(campaign);
        game.launch_battle(group, target).unwrap();
        start(&mut game);
        // No orders: the squads stay at the start line until time runs out.
        while game.session().unwrap().outcome().is_none() {
            game.tick();
        }
        let c = game.store.data.campaign.as_ref().unwrap();
        assert!(matches!(
            c.log.last(),
            Some(sim::LogEntry::Battle { won: false, .. })
        ));
        assert!(game.operation.is_none());
    }

    #[test]
    fn a_story_mission_counts_attempts_and_keeps_the_verdict() {
        let mut game = Game::new(Store::load(None, &SPEEDS), Some(42));
        assert_eq!(game.missions().len(), MISSIONS.len());
        assert_eq!(
            game.issue(Command::Codeword {
                word: Codeword::Abort
            }),
            Err(GameError::NoMission)
        );
        game.open_mission("nightlight").unwrap();
        assert_eq!(game.view().unwrap().seed, 42, "FOG_SEED sets the first run");
        start(&mut game);
        while game.view().unwrap().phase == Phase::Running {
            game.tick();
        }
        let record = &game.progress().missions["nightlight"];
        assert_eq!(record.attempts, 1);
        assert!(record.best.is_some());
        game.close_mission();
        assert!(game.view().is_none());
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
