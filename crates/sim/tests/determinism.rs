//! The same seed and commands give the same course of events (M1), also when
//! commands are given live while the simulation runs (M2), and with enemies,
//! sightings and radio delay (M3).

use sim::{Command, Mission, Pos, Report, ScheduledCommand, Simulation, Tick, Waypoint};

const M1_TEST: &str = include_str!("../../../missions/m1_test.json");
const M3_TEST: &str = include_str!("../../../missions/m3_test.json");

fn script() -> Vec<ScheduledCommand> {
    vec![
        ScheduledCommand::new(Tick::from_secs(12), Command::Halt),
        ScheduledCommand::new(Tick::from_secs(20), Command::Resume),
        ScheduledCommand::new(Tick::from_secs(25), Command::Resume),
        ScheduledCommand::new(
            Tick::from_secs(150),
            Command::SetRoute(vec![Waypoint {
                name: "Home".into(),
                pos: Pos::new(0, 0),
            }]),
        ),
    ]
}

fn run(seed: u64) -> Vec<Report> {
    let mission = Mission::from_json(M1_TEST).expect("valid mission");
    let mut sim = Simulation::new(&mission, seed, script());
    sim.run_until(Tick::from_secs(300))
}

#[test]
fn same_seed_and_commands_give_identical_reports() {
    let first = run(42);
    assert_eq!(first, run(42));
    assert!(first.len() > 10, "the run should produce a meaningful log");
}

#[test]
fn different_seeds_give_different_reports() {
    assert_ne!(run(1), run(2));
}

#[test]
fn route_is_completed_in_order_with_any_seed() {
    for seed in [1, 2, 42] {
        let waypoints: Vec<String> = run(seed)
            .into_iter()
            .filter_map(|r| match r.kind {
                sim::ReportKind::WaypointReached { waypoint, .. } => Some(waypoint),
                _ => None,
            })
            .collect();
        assert_eq!(
            waypoints,
            ["Blue", "Green", "Anchor", "Home"],
            "seed {seed}"
        );
    }
}

#[test]
fn live_commands_replay_identically_from_the_command_log() {
    let mission = Mission::from_json(M1_TEST).expect("valid mission");
    let mut live = Simulation::new(&mission, 7, vec![]);
    let mut reports = Vec::new();
    while live.tick() <= Tick::from_secs(120) {
        match live.tick().0 {
            83 => live.issue(Command::Halt),
            140 => live.issue(Command::Resume),
            401 => live.issue(Command::SetRoute(vec![Waypoint {
                name: "Point 1".into(),
                pos: Pos::from_metres(-10, 5),
            }])),
            _ => {}
        }
        reports.extend(live.step());
    }

    let mut replay = Simulation::new(&mission, 7, live.command_log().to_vec());
    assert_eq!(replay.run_until(Tick::from_secs(120)), reports);
    assert_eq!(replay.picture(), live.picture());
}

#[test]
fn m3_mission_replays_identically_with_sightings_and_delay() {
    let mission = Mission::from_json(M3_TEST).expect("valid mission");
    let mut live = Simulation::new(&mission, 42, vec![]);
    let mut reports = Vec::new();
    while live.tick() <= Tick::from_secs(240) {
        match live.tick().0 {
            300 => live.issue(Command::Halt),
            420 => live.issue(Command::Resume),
            _ => {}
        }
        reports.extend(live.step());
    }
    assert!(
        reports
            .iter()
            .any(|r| matches!(r.kind, sim::ReportKind::Contact { .. })),
        "the test mission should produce sightings"
    );
    assert!(
        reports.iter().any(|r| r.received > r.tick),
        "and delayed reports"
    );

    let mut replay = Simulation::new(&mission, 42, live.command_log().to_vec());
    assert_eq!(replay.run_until(Tick::from_secs(240)), reports);
    assert_eq!(replay.picture(), live.picture());

    let mut other_seed = Simulation::new(&mission, 43, live.command_log().to_vec());
    assert_ne!(other_seed.run_until(Tick::from_secs(240)), reports);
}
