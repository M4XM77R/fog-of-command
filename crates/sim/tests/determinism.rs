//! Milestone M1 acceptance: the same seed and commands give the same course of events.

use sim::{Command, Mission, Pos, Report, ScheduledCommand, Simulation, Tick, Waypoint};

const M1_TEST: &str = include_str!("../../../missions/m1_test.json");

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
