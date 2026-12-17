//! M8: generated operations are playable. A scripted player who is told where
//! the objective really is (a test may peek, the game never does) walks in on a
//! detour around the checkpoint, secures, and walks out. It must win most
//! operations against weak outposts, and every run must replay identically.

use sim::{
    Action, Campaign, Command, ContactRule, Mission, OrderState, Outcome, Pace, Plan, Pos,
    ReportKind, Simulation, Tick, UnitClass, Waypoint,
};

fn wp(name: &str, x: i64, y: i64) -> Waypoint {
    Waypoint {
        name: name.into(),
        pos: Pos::from_metres(x, y),
    }
}

struct Run {
    outcome: Option<Outcome>,
    log_len: usize,
    end: Tick,
}

/// Plays the operation with the simulation seed `seed`.
fn play(mission: &Mission, seed: u64) -> Run {
    let night = mission.for_seed(seed);
    let target = night
        .buildings
        .iter()
        .find(|b| b.objective)
        .expect("objective");
    let (tx, ty) = (target.x_m, target.y_m);
    let checkpoint = night
        .enemies
        .iter()
        .find(|e| e.id == "checkpoint")
        .expect("checkpoint")
        .start;
    // Detour: the middle of the way in, pushed 130 m away from the checkpoint.
    let (mx, my) = (tx / 2, ty / 2);
    let (nx, ny) = (-ty, tx);
    let len = (nx * nx + ny * ny).isqrt().max(1);
    let away = if (checkpoint.x_m - mx) * nx + (checkpoint.y_m - my) * ny > 0 {
        -1
    } else {
        1
    };
    let detour = wp(
        "Detour",
        mx + away * nx * 130 / len,
        my + away * ny * 130 / len,
    );
    let door = wp("Door", tx - 10, ty - 8);
    let lead = night.squads[0].callsign.clone();

    let mut plan = Plan::suggested(&night);
    for squad in &mut plan.squads {
        squad.pace = Pace::Quiet;
        squad.on_contact = ContactRule::Continue;
    }
    plan.squads[0].route = vec![detour.clone(), door.clone()];
    let mut sim = Simulation::new(mission, seed, &plan, vec![]);

    let secure = Command::order(&lead, Action::Secure(target.name.clone()));
    let home = Command::order(&lead, Action::SetRoute(vec![detour, wp("Pickup", 45, -35)]));
    let mut last: Option<Command> = None;
    while sim.outcome().is_none() && sim.tick() < Tick::from_secs(3600) {
        let reports = sim.step();
        let mut next = None;
        for r in reports.iter().filter(|r| r.from == lead) {
            next = match &r.kind {
                ReportKind::RouteComplete => Some(if sim.picture().objective_secured() {
                    home.clone()
                } else {
                    secure.clone()
                }),
                ReportKind::WaypointReached { waypoint, .. } if waypoint == "Door" => {
                    Some(secure.clone())
                }
                ReportKind::ObjectiveSecured { .. } => Some(home.clone()),
                ReportKind::SecureFailed { .. }
                | ReportKind::SayAgain
                | ReportKind::ConfirmOrder { .. } => last.clone(),
                _ => next,
            };
        }
        // No answer: say it again.
        let lost = sim
            .picture()
            .unit(&lead)
            .and_then(|u| u.last_order.as_ref())
            .is_some_and(|o| {
                matches!(
                    o.state,
                    OrderState::NoAck | OrderState::SayAgain | OrderState::Confirm
                )
            });
        if next.is_none() && lost && sim.tick().0.is_multiple_of(300) {
            next = last.clone();
        }
        if let Some(c) = next {
            sim.issue(c.clone());
            last = Some(c);
        }
    }
    Run {
        outcome: sim.outcome(),
        log_len: sim.command_log().len(),
        end: sim.tick(),
    }
}

/// Operations of new campaigns against their weakest open outposts, with
/// the two rifle squads every campaign starts with.
fn weak_operations() -> Vec<sim::Operation> {
    (0..12)
        .map(|seed| {
            let c = Campaign::new(seed);
            let id = c.region.outposts[0].id;
            let squads: Vec<String> = c.roster.iter().map(|u| u.callsign.clone()).collect();
            c.prepare(id, &squads).expect("valid deployment")
        })
        .collect()
}

#[test]
fn weak_outposts_can_be_taken_by_careful_play() {
    let ops = weak_operations();
    let mut wins = 0;
    for op in &ops {
        let run = play(&op.mission, op.seed);
        if run.outcome == Some(Outcome::Success) {
            wins += 1;
        }
        eprintln!("{}: {:?} at {:?}", op.codename, run.outcome, run.end);
    }
    assert!(
        wins * 3 >= ops.len() * 2,
        "only {wins} of {} won",
        ops.len()
    );
}

#[test]
fn a_generated_operation_replays_identically() {
    let op = &weak_operations()[3];
    let a = play(&op.mission, op.seed);
    let b = play(&op.mission, op.seed);
    assert_eq!((a.outcome, a.log_len, a.end), (b.outcome, b.log_len, b.end));
}

#[test]
fn heavy_units_are_noticed_sooner() {
    let mut c = Campaign::new(5);
    c.credits = 10_000;
    c.build(sim::Facility::MotorPool).unwrap();
    c.build(sim::Facility::MotorPool).unwrap();
    let tank = c.recruit(UnitClass::Tank).unwrap();
    let id = c.region.outposts[0].id;
    let op = c.prepare(id, &[tank]).unwrap();
    let squad = &op.mission.squads[0];
    assert_eq!(squad.class, Some(UnitClass::Tank));
    assert!(squad.signature_pct > 300);
}

/// Win rate of the scripted player by outpost strength: `cargo test -p sim
/// --test operations -- --ignored --nocapture`.
#[test]
#[ignore]
fn show_win_rate_by_strength() {
    for index in 0..7 {
        let mut wins = 0;
        let mut strength = 0;
        for seed in 0..20 {
            let mut c = Campaign::new(seed);
            for o in c.region.outposts.iter_mut().take(4) {
                o.captured = true;
            }
            let o = &c.region.outposts[index];
            strength = o.strength;
            let id = o.id;
            c.region.outposts[index].captured = false;
            let squads: Vec<String> = c.roster.iter().map(|u| u.callsign.clone()).collect();
            let op = c.prepare(id, &squads).unwrap();
            if play(&op.mission, op.seed).outcome == Some(Outcome::Success) {
                wins += 1;
            }
        }
        eprintln!("outpost #{index} (strength {strength}): {wins}/20");
    }
}
