//! Mission "Nightlight" (DESIGN.md: "Nachtlicht") played from briefing to the end,
//! the way a player would: orders depend only on what Control has been told.

use sim::{
    Action, Codeword, CodewordOrder, Command, Criterion, FailReason, Grade, Mission, OrderState,
    Outcome, Pace, Plan, Pos, Simulation, Tick, Waypoint,
};

const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

/// The night as DESIGN.md tells it: the engineer is in the barn.
fn mission() -> Mission {
    Mission::from_json(NACHTLICHT)
        .expect("valid mission")
        .variant_named("barn")
        .expect("variant barn")
}

fn wp(name: &str, x: i64, y: i64) -> Waypoint {
    Waypoint {
        name: name.into(),
        pos: Pos::from_metres(x, y),
    }
}

/// Runs to the end. `react` sees the picture after every step and may send orders.
fn play(
    plan: &Plan,
    seed: u64,
    mut react: impl FnMut(&Simulation, &[sim::Report]) -> Vec<Command>,
) -> Simulation {
    let mission = mission();
    plan.validate(&mission).expect("valid plan");
    let mut sim = Simulation::new(&mission, seed, plan, vec![]);
    while sim.outcome().is_none() {
        let reports = sim.step();
        for command in react(&sim, &reports) {
            sim.issue(command);
        }
        for command in say_again(&sim) {
            sim.issue(command);
        }
    }
    sim
}

/// What any radio operator does: an order that was not understood, not answered
/// or doubted goes out again.
fn say_again(sim: &Simulation) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    for unit in sim.picture().units() {
        if let Some(order) = &unit.last_order {
            let again = matches!(
                order.state,
                OrderState::SayAgain | OrderState::NoAck | OrderState::Confirm
            );
            if again && !out.contains(&order.command) {
                out.push(order.command.clone());
            }
        }
    }
    out
}

fn grade(sim: &Simulation, criterion: Criterion) -> Grade {
    let debrief = sim.debrief().expect("debrief after the end");
    debrief
        .gradings
        .iter()
        .find(|g| g.criterion == criterion)
        .expect("all five criteria")
        .grade
}

/// The careful plan: buy the tip about the barn, approach quietly from the east,
/// secure the barn on code word Anchor and bring her out.
fn careful_plan() -> Plan {
    let m = mission();
    let mut plan = Plan::suggested(&m);
    plan.recon.tips = vec![2];
    plan.recon.drone_points = 4;
    let approach = vec![
        wp("E1", 350, 60),
        wp("E2", 600, 250),
        wp("E3", 600, 340),
        wp("Door", 492, 338),
    ];
    plan.squads[0].route = approach;
    plan.squads[0].pace = Pace::Quiet;
    plan.squads[0].on_codeword = vec![CodewordOrder {
        codeword: Codeword::Anchor,
        action: Action::Secure("Barn".into()),
    }];
    plan.squads[1].route = vec![wp("V1", 350, 60), wp("V2", 560, 200)];
    plan.squads[1].pace = Pace::Quiet;
    plan
}

#[test]
fn careful_plan_frees_the_engineer() {
    let mut anchor_sent = false;
    let mut out_sent = false;
    let mut asked = Tick(0);
    let sim = play(&careful_plan(), 42, |sim, _| {
        let mut orders = Vec::new();
        let eagle = sim.picture().unit("Eagle").unwrap();
        let at_door = eagle.reached.iter().any(|w| w == "Door")
            || eagle.status == sim::ReportedStatus::RouteComplete;
        if at_door && !anchor_sent {
            anchor_sent = true;
            orders.push(Command::Codeword {
                word: Codeword::Anchor,
            });
        }
        // Heard nothing for a minute after the code word: ask.
        let acked = eagle
            .last_order
            .as_ref()
            .is_some_and(|o| o.state == OrderState::Acknowledged);
        let quiet = sim.tick().0 >= asked.0 + Tick::from_secs(60).0;
        if anchor_sent && acked && !sim.picture().objective_secured() && quiet {
            asked = sim.tick();
            orders.push(Command::order("Eagle", Action::Report));
        }
        if sim.picture().objective_secured() && !out_sent {
            out_sent = true;
            orders.push(Command::order(
                "Eagle",
                Action::SetRoute(vec![
                    wp("E3", 600, 340),
                    wp("E2", 600, 250),
                    wp("E1", 350, 60),
                    wp("Pickup", 45, -35),
                ]),
            ));
        }
        orders
    });
    let debrief = sim.debrief().unwrap();
    assert_eq!(sim.outcome(), Some(Outcome::Success), "{debrief:#?}");
    assert_eq!(grade(&sim, Criterion::Civilians), Grade::Good);
    assert_eq!(grade(&sim, Criterion::Rules), Grade::Good);
    assert!(sim.tick() < Tick::from_secs(2400));
    let checked: Vec<(String, bool)> = debrief
        .intel
        .iter()
        .map(|c| (c.id.clone(), c.correct))
        .collect();
    assert_eq!(checked, [("INF1".into(), false), ("INF3".into(), true)]);
}

#[test]
fn believing_the_informant_goes_wrong() {
    let m = mission();
    let mut plan = Plan::suggested(&m);
    // Straight for the house the informant named, and in.
    plan.squads[0].route = vec![wp("W1", 100, 300), wp("Yard", 410, 372)];
    let mut sent = false;
    let sim = play(&plan, 42, |sim, _| {
        let at_house = sim.picture().units()[0].reached.iter().any(|w| w == "Yard");
        if at_house && !sent {
            sent = true;
            vec![Command::order("Eagle", Action::Secure("House".into()))]
        } else {
            vec![]
        }
    });
    assert_eq!(
        sim.outcome(),
        Some(Outcome::Failed {
            reason: FailReason::ObjectiveMoved
        })
    );
    assert_eq!(grade(&sim, Criterion::Civilians), Grade::Bad);
    assert_ne!(grade(&sim, Criterion::Rules), Grade::Good);
}

#[test]
fn aborting_is_a_clean_way_out() {
    let m = mission();
    let mut plan = Plan::suggested(&m);
    plan.squads[0].route = vec![wp("E1", 350, 60)];
    plan.squads[1].route = vec![wp("V1", 100, 300)];
    let sim = play(&plan, 7, |sim, _| {
        if sim.tick() == Tick::from_secs(120) {
            vec![Command::Codeword {
                word: Codeword::Abort,
            }]
        } else {
            vec![]
        }
    });
    assert_eq!(sim.outcome(), Some(Outcome::Aborted));
    assert_eq!(grade(&sim, Criterion::Mission), Grade::Partial);
    assert_eq!(grade(&sim, Criterion::Civilians), Grade::Good);
}

#[test]
fn doing_nothing_fails_at_dawn() {
    let m = mission();
    let sim = play(&Plan::suggested(&m), 1, |_, _| vec![]);
    assert_eq!(
        sim.outcome(),
        Some(Outcome::Failed {
            reason: FailReason::Dawn
        })
    );
    assert_eq!(sim.tick(), Tick::from_secs(2400));
}
