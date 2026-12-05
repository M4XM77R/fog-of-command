//! Terminal runner: `cargo run -p sim --example run -- <seed> [mission.json] [--truth]`
//!
//! `--truth` prints the true world next to the player's picture at the end.
//! It needs the cargo feature `truth-dump`:
//! `cargo run -p sim --features truth-dump --example run -- 42 --truth`

use std::process::ExitCode;

use sim::{Action, Command, Mission, Plan, ReportedStatus, ScheduledCommand, Simulation, Tick};

const DEFAULT_MISSION: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../missions/m3_test.json");
/// Safety stop: 10 minutes of game time.
const MAX_TICK: Tick = Tick::from_secs(600);
const USAGE: &str = "usage: cargo run -p sim --example run -- <seed> [mission.json] [--truth]";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let truth = args.iter().any(|a| a == "--truth");
    args.retain(|a| a != "--truth");
    let Some(seed) = args.first().and_then(|s| s.parse::<u64>().ok()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if truth && !cfg!(feature = "truth-dump") {
        eprintln!("--truth needs the feature: add `--features truth-dump` after `-p sim`");
        return ExitCode::from(2);
    }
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

    // Demo script: the first squad halts for a short while to show acknowledgements.
    let first = mission.squads[0].callsign.as_str();
    let script = vec![
        ScheduledCommand::new(Tick::from_secs(12), Command::order(first, Action::Halt)),
        ScheduledCommand::new(Tick::from_secs(20), Command::order(first, Action::Resume)),
    ];

    let callsigns: Vec<&str> = mission.squads.iter().map(|s| s.callsign.as_str()).collect();
    println!(
        "mission: {}  seed: {seed}  squads: {}",
        mission.name,
        callsigns.join(", ")
    );
    // The mission's suggested routes, no recon bought.
    let mut sim = Simulation::new(&mission, seed, &Plan::suggested(&mission), script);
    for intel in &sim.picture().briefing().intel {
        let strength = intel.strength.map_or("?".to_owned(), |s| s.to_string());
        println!(
            "briefing: {} x{strength} at {} ({:?})",
            intel.id, intel.pos, intel.reliability
        );
    }
    while sim.tick() <= MAX_TICK {
        for report in sim.step() {
            println!("{report}");
        }
        let all_done = sim
            .picture()
            .units()
            .iter()
            .all(|u| u.status == ReportedStatus::RouteComplete);
        let done = sim.outcome().is_some()
            || (all_done && sim.pending_commands() == 0 && sim.reports_in_flight() == 0);
        if done {
            break;
        }
    }
    if let Some(outcome) = sim.outcome() {
        println!("outcome: {outcome:?}");
    }
    if truth {
        print_truth(&sim);
    }
    ExitCode::SUCCESS
}

#[cfg(feature = "truth-dump")]
fn print_truth(sim: &Simulation) {
    println!("\n{}", sim.truth_dump());
}

#[cfg(not(feature = "truth-dump"))]
fn print_truth(_: &Simulation) {}
