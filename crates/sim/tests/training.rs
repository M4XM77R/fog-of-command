//! Training "Dry Run" (M6) played from the first word of the instructor to the
//! last, the way a player follows the steps: the training never gets stuck and
//! cannot be lost.

use sim::{
    Action, ActionKind, Command, Event, Mission, OrderState, Outcome, Phase, Plan, Pos, RadioEntry,
    ReportKind, Simulation, Trigger, Tutorial, Verdict, Waypoint,
};

const TRAINING: &str = include_str!("../../../missions/training.json");

fn mission() -> Mission {
    Mission::from_json(TRAINING).expect("training.json must be valid")
}

/// Clicks "continue" while the instructor talks.
fn listen(t: &mut Tutorial) {
    while t.current().is_some_and(|s| s.until == Trigger::Continue) {
        t.observe(Event::Continue);
    }
}

/// Eagle is still working on the last order: no need to repeat it.
fn busy(sim: &Simulation) -> bool {
    sim.picture().units()[0]
        .last_order
        .as_ref()
        .is_some_and(|o| {
            matches!(
                o.state,
                OrderState::Waiting | OrderState::Sent | OrderState::Acknowledged
            ) && sim.tick().0 < o.queued.0 + 600
        })
}

fn secure() -> Command {
    Command::order("Eagle", Action::Secure("Training House".into()))
}

/// Subdue the first contact Eagle reported that is not yet down.
fn subdue(sim: &Simulation) -> Option<Command> {
    sim.picture()
        .contacts()
        .iter()
        .find(|c| c.id.starts_with('C') && c.detained.is_none())
        .and_then(|c| c.id[1..].parse().ok())
        .map(|n| Command::order("Eagle", Action::Subdue(n)))
}

struct Run {
    outcome: Option<Outcome>,
    takedowns: usize,
    verdict: Option<Verdict>,
    tutorial: Tutorial,
}

/// Plays the training with this seed, doing what each step asks.
fn play(seed: u64) -> Run {
    let mission = mission();
    let mut t = Tutorial::new(mission.tutorial.as_ref().expect("has steps"), "training");
    for phase in [
        Phase::Recon,
        Phase::Planning,
        Phase::Briefing,
        Phase::Running,
    ] {
        listen(&mut t);
        assert_eq!(
            t.current().map(|s| s.until),
            Some(Trigger::Phase { phase }),
            "the instructor asks to move on to {phase:?}"
        );
        t.observe(Event::Phase(phase));
    }
    let plan = Plan::suggested(&mission);
    plan.validate(&mission).expect("suggested plan is valid");
    let mut sim = Simulation::new(&mission, seed, &plan, vec![]);
    let mut seen = 0;
    let mut last: Option<Command> = None;
    let mut asked_report = false;
    // Generous: a slow player at 1x needs less than 15 minutes of game time.
    for _ in 0..9000 {
        listen(&mut t);
        match t.current().map(|s| s.until) {
            Some(Trigger::Paused) => t.observe(Event::Paused),
            Some(Trigger::SpeedChanged) => t.observe(Event::SpeedChanged),
            Some(Trigger::Order {
                action: Some(ActionKind::Report),
            }) if !asked_report => {
                asked_report = true;
                let report = Command::order("Eagle", Action::Report);
                sim.issue(report.clone());
                last = Some(report);
            }
            // Try again whenever Eagle is free: too far off, it says "no contact".
            Some(Trigger::Takedown) if !busy(&sim) => {
                if let Some(order) = subdue(&sim) {
                    sim.issue(order.clone());
                    last = Some(order);
                }
            }
            _ => {}
        }
        listen(&mut t);
        assert!(!t.holds(), "listen() cleared the talking steps");
        sim.step();
        let log = sim.picture().radio_log().to_vec();
        for entry in &log[seen..] {
            t.observe(Event::Radio(entry));
            let RadioEntry::Report(report) = entry else {
                continue;
            };
            let next = match &report.kind {
                ReportKind::SayAgain | ReportKind::ConfirmOrder { .. } => last.clone(),
                // At the door, by whatever report says so.
                ReportKind::RouteComplete => Some(secure()),
                ReportKind::WaypointReached { waypoint, .. } if waypoint == "Door" => {
                    Some(secure())
                }
                ReportKind::Position(pos) | ReportKind::Sitrep { pos, .. }
                    if pos.distance_to(Pos::from_metres(232, 242)) < 5_000
                        && !sim.picture().units()[0].escorting
                        && !busy(&sim) =>
                {
                    Some(secure())
                }
                ReportKind::SecureFailed { .. } => last.clone(),
                // The takedown left Eagle off the route: on to the door, or
                // home if Eagle already has her.
                ReportKind::DetaineesSecured { .. } => {
                    let (name, x, y) = if sim.picture().units()[0].escorting {
                        ("Range Gate", 20, -20)
                    } else {
                        ("Door", 232, 242)
                    };
                    Some(Command::order(
                        "Eagle",
                        Action::SetRoute(vec![Waypoint {
                            name: name.into(),
                            pos: Pos::from_metres(x, y),
                        }]),
                    ))
                }
                ReportKind::ObjectiveSecured { .. } => Some(Command::order(
                    "Eagle",
                    Action::SetRoute(vec![Waypoint {
                        name: "Range Gate".into(),
                        pos: Pos::from_metres(20, -20),
                    }]),
                )),
                _ => None,
            };
            if let Some(command) = next {
                sim.issue(command.clone());
                last = Some(command);
            }
        }
        seen = log.len();
        // "No answer": the player sends it again.
        let no_ack = sim
            .picture()
            .units()
            .first()
            .and_then(|u| u.last_order.as_ref())
            .is_some_and(|o| o.state == OrderState::NoAck);
        if no_ack {
            if let Some(command) = last.clone() {
                sim.issue(command);
            }
        }
        if sim.outcome().is_some() {
            t.observe(Event::Phase(Phase::Debrief));
            listen(&mut t);
            break;
        }
    }
    if std::env::var("DBG").is_ok() && sim.outcome().is_none() {
        for e in sim.picture().radio_log().iter().rev().take(90).rev() {
            match e {
                RadioEntry::Report(r) => eprintln!("{r}"),
                other => eprintln!("{other:?}"),
            }
        }
        eprintln!("step {:?}", t.current());
    }
    Run {
        outcome: sim.outcome(),
        takedowns: sim.debrief().map_or(0, |d| d.takedowns.len()),
        verdict: sim.debrief().map(|d| d.verdict),
        tutorial: t,
    }
}

#[test]
fn training_runs_from_first_to_last_step_with_its_fixed_seed() {
    let seed = mission().fixed_seed.expect("training has a fixed seed");
    let run = play(seed);
    assert_eq!(run.outcome, Some(Outcome::Success));
    assert_eq!(run.verdict, Some(Verdict::Commendation));
    assert_eq!(run.takedowns, 1, "Red Team taken out once, silently");
    assert!(
        run.tutorial.is_done(),
        "stuck at {:?}",
        run.tutorial.current()
    );
}

#[test]
fn training_never_gets_stuck_whatever_the_seed() {
    for seed in 0..25 {
        let run = play(seed);
        assert_eq!(run.outcome, Some(Outcome::Success), "seed {seed}");
        assert!(run.takedowns >= 1, "seed {seed}: no takedown");
        assert!(
            run.tutorial.is_done(),
            "seed {seed}: stuck at {:?}",
            run.tutorial.current()
        );
    }
}

#[test]
fn training_cannot_be_lost() {
    let m = mission();
    assert_eq!(m.time_limit_s, 0, "no dawn");
    assert_eq!(m.alarm_evacuate_s, 0, "nobody is moved away");
    assert_eq!(m.enemy_detect_range_m, 0, "Red Team never spots anyone");
    assert_eq!(m.next_mission.as_deref(), Some("nightlight"));
}
