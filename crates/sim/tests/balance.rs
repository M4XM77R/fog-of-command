//! M5 goal (DESIGN.md): two runs feel different. Here measured: a careful scripted
//! player plays "Nightlight" on 50 seeds, using only what Control knows. The runs
//! must differ (night, outcome, radio trouble), and careful play must win often,
//! but not always.

use std::collections::BTreeSet;

use sim::{
    Action, Codeword, Command, ContactRule, Mission, OrderState, Outcome, Pace, Plan, Pos,
    ReportKind, ReportedStatus, Simulation, Tick, Waypoint,
};

const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

fn wp(name: &str, x: i64, y: i64) -> Waypoint {
    Waypoint {
        name: name.into(),
        pos: Pos::from_metres(x, y),
    }
}

fn plan(m: &Mission) -> Plan {
    let mut plan = Plan::suggested(m);
    plan.recon.post = Some(1); // Mill
    plan.recon.drone_points = 3;
    plan.squads[0].route = vec![wp("E1", 350, 60), wp("E2", 600, 250), wp("Watch", 610, 330)];
    plan.squads[1].route = vec![wp("V1", 340, 70), wp("V2", 630, 270)];
    for squad in &mut plan.squads {
        squad.pace = Pace::Quiet;
        squad.on_contact = ContactRule::Continue;
    }
    plan.squads[0].fallback = vec![wp("E2", 600, 250), wp("E1", 350, 60), wp("Pickup", 45, -35)];
    plan.squads[1].fallback = plan.squads[0].fallback.clone();
    plan
}

/// The way in to a building from the watch point, ending at its door.
fn approach(name: &str, at: Pos) -> Vec<Waypoint> {
    let (x, y) = (at.x / 1000, at.y / 1000);
    let mut route = match name {
        "Workshop" => vec![wp("A1", 615, 430)],
        "Silo" => vec![wp("A1", 500, 300)],
        _ => vec![wp("A1", 530, 340)],
    };
    route.push(wp("Door", x + 12, y + 8));
    route
}

#[derive(Default)]
struct Player {
    target: Option<String>,
    tried: Vec<String>,
    secure_sent: bool,
    secure_at: u64,
    support_sent: bool,
    home_sent: bool,
    asked: u64,
}

impl Player {
    fn act(&mut self, sim: &Simulation, reports: &[sim::Report]) -> Vec<Command> {
        let picture = sim.picture();
        let now = sim.tick();
        let mut out = Vec::new();
        if now == Tick(1) {
            out.push(Command::order(
                "Hawk",
                Action::SetRoute(vec![wp("Over", 500, 360)]),
            ));
        }
        let eagle = picture.unit("Eagle").unwrap();
        if picture.objective_secured() {
            if !self.home_sent {
                self.home_sent = true;
                let mut route: Vec<Waypoint> =
                    eagle.reached.iter().rev().filter_map(|_| None).collect();
                route.extend([
                    wp("Back", 610, 330),
                    wp("E2", 600, 250),
                    wp("E1", 350, 60),
                    wp("Pickup", 45, -35),
                ]);
                out.push(Command::order("Eagle", Action::SetRoute(route.clone())));
                out.push(Command::order("Viper", Action::SetRoute(route)));
            }
            return out;
        }
        for r in reports {
            match &r.kind {
                ReportKind::ObjectiveNotFound { .. } => {
                    if let Some(t) = self.target.take() {
                        self.tried.push(t);
                    }
                    self.secure_sent = false;
                }
                // Asked, and still nothing: the secure order got lost. Again.
                ReportKind::Sitrep {
                    moving: false,
                    escorting: false,
                    ..
                } if r.from == "Eagle" && self.secure_sent => {
                    self.secure_sent = false;
                }
                ReportKind::SecureFailed { .. } if !self.support_sent => {
                    // Outnumbered (or not at the door): bring Viper, then both go in.
                    self.support_sent = true;
                    self.secure_sent = false;
                    if let Some(t) = &self.target {
                        let b = picture.buildings().iter().find(|b| &b.name == t).unwrap();
                        out.push(Command::order(
                            "Viper",
                            Action::SetRoute(approach(t, b.pos)),
                        ));
                    }
                }
                _ => {}
            }
        }
        // Choose where to go once Eagle is at the watch point.
        let at_watch = eagle.reached.iter().any(|w| w == "Watch")
            || (eagle.status == ReportedStatus::RouteComplete && self.target.is_none());
        if self.target.is_none() && at_watch {
            let target = choose(sim, &self.tried);
            let b = picture
                .buildings()
                .iter()
                .find(|b| b.name == target)
                .unwrap();
            out.push(Command::order(
                "Eagle",
                Action::SetRoute(approach(&target, b.pos)),
            ));
            self.target = Some(target);
            return out;
        }
        let Some(target) = self.target.clone() else {
            return out;
        };
        let at_door = |callsign: &str| {
            let u = picture.unit(callsign).unwrap();
            u.ordered_route.last().is_some_and(|w| w.name == "Door")
                && u.reached.iter().any(|w| w == "Door")
        };
        let viper_ready = !self.support_sent || at_door("Viper");
        if at_door("Eagle") && viper_ready && !self.secure_sent {
            self.secure_sent = true;
            self.secure_at = now.0;
            self.asked = now.0;
            out.push(Command::order("Eagle", Action::Secure(target.clone())));
            if self.support_sent {
                out.push(Command::order("Viper", Action::Secure(target)));
            }
        }
        // No news for a while: ask.
        if self.secure_sent && now.0 >= self.asked.max(self.secure_at) + Tick::from_secs(60).0 {
            let acked = eagle
                .last_order
                .as_ref()
                .is_some_and(|o| o.state == OrderState::Acknowledged);
            if acked {
                self.asked = now.0;
                out.push(Command::order("Eagle", Action::Report));
            }
        }
        out
    }
}

/// The building with the most people reported in it (not the house: a family lives
/// there, the briefing says no entry with civilians), else the informant's pick.
fn choose(sim: &Simulation, tried: &[String]) -> String {
    let picture = sim.picture();
    let open = |name: &str| name != "House" && !tried.iter().any(|t| t == name);
    let best = picture
        .buildings()
        .iter()
        .filter(|b| open(&b.name))
        .filter_map(|b| Some((b.report.as_ref()?.persons?, b.name.clone())))
        .filter(|(persons, _)| *persons > 0)
        .max();
    if let Some((_, name)) = best {
        return name;
    }
    let tip = picture
        .briefing()
        .objective_tips
        .iter()
        .map(|t| t.building.clone())
        .find(|b| open(b));
    tip.or_else(|| {
        picture
            .buildings()
            .iter()
            .map(|b| b.name.clone())
            .find(|b| open(b))
    })
    .unwrap_or_else(|| "Barn".into())
}

fn play(m: &Mission, seed: u64) -> Simulation {
    let plan = plan(m);
    plan.validate(m).expect("valid plan");
    let mut sim = Simulation::new(m, seed, &plan, Vec::new());
    let mut player = Player::default();
    while sim.outcome().is_none() {
        let reports = sim.step();
        for c in player.act(&sim, &reports) {
            sim.issue(c);
        }
        let mut again: Vec<Command> = Vec::new();
        for u in sim.picture().units() {
            if let Some(o) = &u.last_order {
                let resend = matches!(
                    o.state,
                    OrderState::SayAgain | OrderState::NoAck | OrderState::Confirm
                );
                if resend && !again.contains(&o.command) {
                    again.push(o.command.clone());
                }
            }
        }
        for c in again {
            sim.issue(c);
        }
        if sim.tick() == Tick::from_secs(35 * 60) && !sim.picture().objective_secured() {
            sim.issue(Command::Codeword {
                word: Codeword::Abort,
            });
        }
    }
    sim
}

#[test]
#[ignore]
fn show() {
    let m = Mission::from_json(NACHTLICHT).unwrap();
    let seed = std::env::var("SEED").unwrap().parse().unwrap();
    let sim = play(&m, seed);
    for e in sim.picture().radio_log() {
        match e {
            sim::RadioEntry::Report(r) => eprintln!("{r}"),
            other => eprintln!("{other:?}"),
        }
    }
    eprintln!("{:?}", sim.debrief().unwrap().history.markers);
}

#[test]
fn careful_play_wins_often_but_not_always_and_runs_differ() {
    let m = Mission::from_json(NACHTLICHT).unwrap();
    let mut wins = 0;
    let mut variants = BTreeSet::new();
    let mut outcomes = BTreeSet::new();
    let mut trouble = BTreeSet::new();
    let mut first_contacts = BTreeSet::new();
    for seed in 0..50 {
        let sim = play(&m, seed);
        let debrief = sim.debrief().unwrap();
        if sim.outcome() == Some(Outcome::Success) {
            wins += 1;
        }
        variants.insert(debrief.variant.clone().unwrap());
        outcomes.insert(format!("{:?}", debrief.outcome));
        let h = &debrief.history;
        trouble.insert((h.garbled_calls, h.lost_calls));
        if let Some(c) = h.markers.iter().find(|m| {
            m.kind == sim::MarkerKind::Contact
                && matches!(m.unit.as_deref(), Some("Eagle" | "Viper"))
        }) {
            first_contacts.insert(c.tick);
        }
        eprintln!(
            "seed {seed:2}: {:9} {:?} at {}, garbled {}, lost {}",
            debrief.variant.as_deref().unwrap_or("-"),
            debrief.outcome,
            debrief.ended_at,
            h.garbled_calls,
            h.lost_calls
        );
    }
    eprintln!("wins: {wins}/50");
    assert_eq!(variants.len(), 3, "every variant comes up: {variants:?}");
    assert!(
        (20..=40).contains(&wins),
        "careful play wins {wins}/50, want 40-80 %"
    );
    assert!(outcomes.len() >= 2, "{outcomes:?}");
    assert!(trouble.len() >= 10, "radio trouble differs from run to run");
    assert!(
        first_contacts.len() >= 10,
        "first contact comes at different times"
    );
}
