//! The same seed and commands give the same course of events (M1), also when
//! commands are given live while the simulation runs (M2), with enemies,
//! sightings and radio delay (M3), and with a plan, several units, code words
//! and the drone (M4).

use sim::{
    Action, Codeword, CodewordOrder, Command, Mission, Plan, Pos, Report, ScheduledCommand,
    Simulation, Tick, Waypoint,
};

const M1_TEST: &str = include_str!("../../../missions/m1_test.json");
const M3_TEST: &str = include_str!("../../../missions/m3_test.json");
const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

fn eagle(action: Action) -> Command {
    Command::order("Eagle", action)
}

fn sim(mission: &Mission, seed: u64, commands: Vec<ScheduledCommand>) -> Simulation {
    Simulation::new(mission, seed, &Plan::suggested(mission), commands)
}

fn script() -> Vec<ScheduledCommand> {
    vec![
        ScheduledCommand::new(Tick::from_secs(12), eagle(Action::Halt)),
        ScheduledCommand::new(Tick::from_secs(20), eagle(Action::Resume)),
        ScheduledCommand::new(Tick::from_secs(25), eagle(Action::Resume)),
        ScheduledCommand::new(
            Tick::from_secs(150),
            eagle(Action::SetRoute(vec![Waypoint {
                name: "Home".into(),
                pos: Pos::new(0, 0),
            }])),
        ),
    ]
}

fn run(seed: u64) -> Vec<Report> {
    let mission = Mission::from_json(M1_TEST).expect("valid mission");
    let mut sim = sim(&mission, seed, script());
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
    let mut live = sim(&mission, 7, vec![]);
    let mut reports = Vec::new();
    while live.tick() <= Tick::from_secs(120) {
        match live.tick().0 {
            83 => live.issue(eagle(Action::Halt)),
            140 => live.issue(eagle(Action::Resume)),
            401 => live.issue(eagle(Action::SetRoute(vec![Waypoint {
                name: "Point 1".into(),
                pos: Pos::from_metres(-10, 5),
            }]))),
            _ => {}
        }
        reports.extend(live.step());
    }

    let mut replay = sim(&mission, 7, live.command_log().to_vec());
    assert_eq!(replay.run_until(Tick::from_secs(120)), reports);
    assert_eq!(replay.picture(), live.picture());
}

#[test]
fn m3_mission_replays_identically_with_sightings_and_delay() {
    let mission = Mission::from_json(M3_TEST).expect("valid mission");
    let mut live = sim(&mission, 42, vec![]);
    let mut reports = Vec::new();
    while live.tick() <= Tick::from_secs(240) {
        match live.tick().0 {
            300 => live.issue(eagle(Action::Halt)),
            420 => live.issue(eagle(Action::Resume)),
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

    let mut replay = sim(&mission, 42, live.command_log().to_vec());
    assert_eq!(replay.run_until(Tick::from_secs(240)), reports);
    assert_eq!(replay.picture(), live.picture());

    let mut other_seed = sim(&mission, 43, live.command_log().to_vec());
    assert_ne!(other_seed.run_until(Tick::from_secs(240)), reports);
}

#[test]
fn nachtlicht_replays_identically_with_plan_drone_and_code_words() {
    let mission = Mission::from_json(NACHTLICHT).expect("valid mission");
    let mut plan = Plan::suggested(&mission);
    plan.recon.drone_points = 2;
    plan.recon.post = Some(1);
    plan.recon.tips = vec![];
    let wp = |name: &str, x: i64, y: i64| Waypoint {
        name: name.into(),
        pos: Pos::from_metres(x, y),
    };
    plan.squads[0].route = vec![wp("E1", 350, 60), wp("E2", 600, 250)];
    plan.squads[1].on_codeword = vec![CodewordOrder {
        codeword: Codeword::Anchor,
        action: Action::SetRoute(vec![wp("V1", 100, 300)]),
    }];
    let mut live = Simulation::new(&mission, 42, &plan, vec![]);
    let mut reports = Vec::new();
    while live.tick() <= Tick::from_secs(400) {
        match live.tick().0 {
            10 => live.issue(Command::order(
                "Hawk",
                Action::SetRoute(vec![wp("Over", 450, 350)]),
            )),
            900 => live.issue(Command::Codeword {
                word: Codeword::Anchor,
            }),
            _ => {}
        }
        reports.extend(live.step());
    }
    assert!(reports.iter().any(|r| r.from == "Hawk"), "the drone flew");
    assert!(
        reports.iter().any(|r| r.from == "Owl"),
        "the post saw something"
    );

    let mut replay = Simulation::new(&mission, 42, &plan, live.command_log().to_vec());
    assert_eq!(replay.run_until(Tick::from_secs(400)), reports);
    assert_eq!(replay.picture(), live.picture());
}
