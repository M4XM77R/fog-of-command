//! Thin Tauri bridge over `crates/game` (architecture rule 3).
//!
//! Kept until the native app (`crates/app`) can do everything, then removed.
//! A background thread advances the open mission every 100 ms and sends each
//! `Update` to the UI as the event `sim://update`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use game::{APP_ID, Game, GameError, MissionEntry, Phase, Progress, Settings, View};
use sim::{CampaignView, Cell, Command, Difficulty, Facility, Plan, ReplayFrame, Tick, UnitClass};
use tauri::{AppHandle, Emitter, Manager, State};

const TICK: Duration = Duration::from_millis(game::TICK_MS);
const UPDATE_EVENT: &str = "sim://update";

/// Shared between the ticker thread and the Tauri commands.
type Shared = Arc<Mutex<Game>>;

fn lock(shared: &Shared) -> MutexGuard<'_, Game> {
    // A panic while holding the lock leaves the state usable for display.
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
fn get_view(state: State<'_, Shared>) -> Option<View> {
    lock(&state).view()
}

#[tauri::command]
fn list_missions(state: State<'_, Shared>) -> Vec<MissionEntry> {
    lock(&state).missions()
}

#[tauri::command]
fn open_mission(id: String, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).open_mission(&id)
}

#[tauri::command]
fn close_mission(state: State<'_, Shared>) {
    lock(&state).close_mission();
}

#[tauri::command]
fn issue_command(command: Command, state: State<'_, Shared>) -> Result<(), GameError> {
    lock(&state).issue(command)
}

#[tauri::command]
fn set_paused(paused: bool, state: State<'_, Shared>) -> Result<(), GameError> {
    lock(&state).set_paused(paused)
}

#[tauri::command]
fn set_speed(speed: u8, state: State<'_, Shared>) -> Result<(), GameError> {
    lock(&state).set_speed(speed)
}

#[tauri::command]
fn set_plan(phase: Phase, plan: Plan, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).set_plan(phase, plan)
}

#[tauri::command]
fn start_mission(plan: Plan, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).start_mission(plan)
}

#[tauri::command]
fn restart(same_seed: bool, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).restart(same_seed)
}

#[tauri::command]
fn replay_frame(tick: Tick, state: State<'_, Shared>) -> Result<ReplayFrame, GameError> {
    lock(&state).replay_frame(tick)
}

#[tauri::command]
fn tutorial_continue(state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).tutorial_continue()
}

#[tauri::command]
fn tutorial_skip(state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).tutorial_skip()
}

#[tauri::command]
fn get_campaign(state: State<'_, Shared>) -> Option<CampaignView> {
    lock(&state).campaign()
}

#[tauri::command]
fn new_campaign(difficulty: Difficulty, state: State<'_, Shared>) -> CampaignView {
    lock(&state).new_campaign(difficulty)
}

#[tauri::command]
fn build_facility(facility: Facility, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).build_facility(facility)
}

#[tauri::command]
fn recruit_unit(class: UnitClass, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).recruit_unit(class)
}

#[tauri::command]
fn form_group(units: Vec<String>, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).form_group(&units)
}

#[tauri::command]
fn disband_group(group: u32, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).disband_group(group)
}

#[tauri::command]
fn move_group(group: u32, to: Cell, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).move_group(group, to)
}

#[tauri::command]
fn attack(group: u32, target: Cell, state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).attack(group, target)
}

#[tauri::command]
fn end_day(state: State<'_, Shared>) -> Result<CampaignView, GameError> {
    lock(&state).end_day()
}

#[tauri::command]
fn launch_operation(group: u32, outpost: u32, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).launch_operation(group, outpost)
}

#[tauri::command]
fn launch_battle(group: u32, target: Cell, state: State<'_, Shared>) -> Result<View, GameError> {
    lock(&state).launch_battle(group, target)
}

#[tauri::command]
fn get_settings(state: State<'_, Shared>) -> Settings {
    lock(&state).settings().clone()
}

/// Stores the settings and applies the window mode. Returns them as kept.
#[tauri::command]
fn save_settings(settings: Settings, app: AppHandle, state: State<'_, Shared>) -> Settings {
    let settings = lock(&state).save_settings(settings);
    apply_window(&app, &settings);
    settings
}

#[tauri::command]
fn get_progress(state: State<'_, Shared>) -> Progress {
    lock(&state).progress().clone()
}

#[tauri::command]
fn mark_intro_seen(state: State<'_, Shared>) {
    lock(&state).mark_intro_seen();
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
            let update = lock(&shared).tick();
            if let Some(update) = update
                && handle.emit(UPDATE_EVENT, update).is_err()
            {
                break;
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
            debug_assert!(dir.as_ref().is_none_or(|d| d.ends_with(APP_ID)));
            let game = Game::load(dir.as_deref())?;
            apply_window(app.handle(), game.settings());
            let shared: Shared = Arc::new(Mutex::new(game));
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
