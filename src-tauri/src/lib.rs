//! Thin bridge between the simulation and the UI (architecture rule 3).
//!
//! A background thread advances the simulation every 100 ms and sends each
//! `Update` to the UI as the event `sim://update`. The UI only ever sees the
//! `PlayerPicture`, never the `WorldState` (rule 1).

mod session;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sim::{Command, Mission};
use tauri::{AppHandle, Emitter, Manager, State};

use session::{Session, View};

const DEFAULT_MISSION: &str = include_str!("../../missions/m1_test.json");
const DEFAULT_SEED: u64 = 42;
/// One tick of game time in real time (1:1).
const TICK: Duration = Duration::from_millis(100);
const UPDATE_EVENT: &str = "sim://update";

/// The session, shared between the ticker thread and the Tauri commands.
type Shared = Arc<Mutex<Session>>;

fn lock(shared: &Shared) -> MutexGuard<'_, Session> {
    // A panic while holding the lock leaves the session usable for display.
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
fn get_view(state: State<'_, Shared>) -> View {
    lock(&state).view()
}

#[tauri::command]
fn issue_command(command: Command, state: State<'_, Shared>) {
    lock(&state).issue(command);
}

#[tauri::command]
fn set_paused(paused: bool, state: State<'_, Shared>) {
    lock(&state).set_paused(paused);
}

/// Mission from `FOG_MISSION` (path to a JSON file), else the bundled test mission.
/// Seed from `FOG_SEED`, else 42.
fn load_session() -> Result<Session, String> {
    let json = match std::env::var("FOG_MISSION") {
        Ok(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?,
        Err(_) => DEFAULT_MISSION.to_owned(),
    };
    let mission = Mission::from_json(&json).map_err(|e| format!("invalid mission: {e}"))?;
    let seed = match std::env::var("FOG_SEED") {
        Ok(s) => s.parse().map_err(|e| format!("FOG_SEED {s:?}: {e}"))?,
        Err(_) => DEFAULT_SEED,
    };
    Ok(Session::new(&mission, seed))
}

fn spawn_ticker(app: AppHandle, shared: Shared) {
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
            if let Some(update) = update {
                if app.emit(UPDATE_EVENT, update).is_err() {
                    break;
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let shared: Shared = Arc::new(Mutex::new(load_session()?));
            app.manage(Arc::clone(&shared));
            spawn_ticker(app.handle().clone(), shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_view,
            issue_command,
            set_paused
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
