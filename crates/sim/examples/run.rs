//! Terminal runner for M1: `cargo run -p sim --example run -- <seed> [mission.json]`

use std::process::ExitCode;

use sim::{Command, Mission, ScheduledCommand, Simulation, Tick};

const DEFAULT_MISSION: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../missions/m1_test.json");
/// Safety stop: 10 minutes of game time.
const MAX_TICK: Tick = Tick::from_secs(600);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(seed) = args.first().and_then(|s| s.parse::<u64>().ok()) else {
        eprintln!("usage: cargo run -p sim --example run -- <seed> [mission.json]");
        return ExitCode::from(2);
    };
    let path = args.get(1).map_or(DEFAULT_MISSION, String::as_str);

    let mission = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|json| Mission::from_json(&json).map_err(|e| e.to_string()))
    {
        Ok(mission) => mission,
        Err(err) => {
            eprintln!("cannot load mission {path}: {err}");
            return ExitCode::FAILURE;
        }
    };

    // Demo script: halt for a short while to show acknowledgements.
    let script = vec![
        ScheduledCommand::new(Tick::from_secs(12), Command::Halt),
        ScheduledCommand::new(Tick::from_secs(20), Command::Resume),
    ];

    println!(
        "mission: {}  seed: {seed}  squad: {}",
        mission.name, mission.squad.callsign
    );
    let mut sim = Simulation::new(&mission, seed, script);
    while sim.tick() <= MAX_TICK {
        for report in sim.step() {
            println!("{}: {report}", mission.squad.callsign);
        }
        if sim.picture().route_complete() && sim.pending_commands() == 0 {
            break;
        }
    }
    ExitCode::SUCCESS
}
