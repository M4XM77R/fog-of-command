//! The fixed-tick simulation loop.

use std::collections::VecDeque;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};

use crate::command::{Command, ScheduledCommand};
use crate::debrief::{Debrief, FailReason, Outcome};
use crate::geom::Tick;
use crate::mission::Mission;
use crate::picture::{Briefing, PlayerPicture, UnitKind};
use crate::plan::Plan;
use crate::report::{Report, ReportKind};
use crate::world::{Objective, Outbox, WorldState};

/// One random stream per purpose, all from the same seed. Adding a new kind of
/// randomness never shifts the numbers an existing one draws.
const STREAM_MARCH: u64 = 0;
const STREAM_RADIO: u64 = 1;
const STREAM_SPOTTING: u64 = 2;

fn rng(seed: u64, stream: u64) -> ChaCha8Rng {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(stream);
    rng
}

/// One running mission. Same mission, seed, plan and commands always give the
/// same reports.
#[derive(Debug, Clone)]
pub struct Simulation {
    tick: Tick,
    mission: Mission,
    plan: Plan,
    world: WorldState,
    picture: PlayerPicture,
    /// Marching speed jitter.
    rng: ChaCha8Rng,
    /// Radio delay of each report.
    radio_rng: ChaCha8Rng,
    /// Position and strength errors of sightings.
    spot_rng: ChaCha8Rng,
    pending: VecDeque<ScheduledCommand>,
    /// Per unit: reports sent but not yet received, in order of arrival.
    in_flight: Vec<VecDeque<Report>>,
    /// Shortest and longest radio delay.
    radio_delay: (Tick, Tick),
    /// Every executed command with the tick it ran at. Replaying it gives the same run.
    command_log: Vec<ScheduledCommand>,
    report_interval: Tick,
    outcome: Option<Outcome>,
    debrief: Option<Debrief>,
}

impl Simulation {
    /// The plan is used as given. Check it with `Plan::validate` first.
    pub fn new(
        mission: &Mission,
        seed: u64,
        plan: &Plan,
        mut commands: Vec<ScheduledCommand>,
    ) -> Self {
        // Stable sort: commands for the same tick keep their order.
        commands.sort_by_key(|c| c.at);
        let world = WorldState::new(mission, plan);
        Self {
            tick: Tick(0),
            mission: mission.clone(),
            plan: plan.clone(),
            in_flight: vec![VecDeque::new(); world.units.len()],
            world,
            picture: PlayerPicture::new(Briefing::new(mission, plan), plan),
            rng: rng(seed, STREAM_MARCH),
            radio_rng: rng(seed, STREAM_RADIO),
            spot_rng: rng(seed, STREAM_SPOTTING),
            pending: commands.into(),
            radio_delay: mission.radio_delay(),
            command_log: Vec::new(),
            report_interval: mission.position_report_interval(),
            outcome: None,
            debrief: None,
        }
    }

    /// The tick that the next call to `step` will simulate.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn picture(&self) -> &PlayerPicture {
        &self.picture
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Queues a command for the next step (live play), after the commands
    /// already scheduled for it.
    pub fn issue(&mut self, command: Command) {
        let at = self.tick;
        let index = self.pending.partition_point(|c| c.at <= at);
        self.pending
            .insert(index, ScheduledCommand::new(at, command));
    }

    /// Every executed command with its tick. Together with mission, seed and plan
    /// it reproduces the run.
    pub fn command_log(&self) -> &[ScheduledCommand] {
        &self.command_log
    }

    /// Commands not yet executed.
    pub fn pending_commands(&self) -> usize {
        self.pending.len()
    }

    /// Reports on their way to Control.
    pub fn reports_in_flight(&self) -> usize {
        self.in_flight.iter().map(VecDeque::len).sum()
    }

    /// `Some` once the mission is over. Nothing happens after that.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// The debrief with the truth. Only there once the mission is over (rule 1).
    pub fn debrief(&self) -> Option<&Debrief> {
        self.debrief.as_ref()
    }

    /// Simulates one tick: commands first, then movement, sightings, the enemy's
    /// reaction, securing and position reports. Reports are sent now and arrive
    /// after the radio delay. Returns the reports that reached Control during this
    /// tick. Does nothing once the mission is over.
    pub fn step(&mut self) -> Vec<Report> {
        if self.outcome.is_some() {
            return Vec::new();
        }
        let now = self.tick;
        let mut out = Outbox::new();

        while self.pending.front().is_some_and(|c| c.at <= now) {
            let Some(scheduled) = self.pending.pop_front() else {
                break;
            };
            self.picture.note_order(now, &scheduled.command);
            self.command_log
                .push(ScheduledCommand::new(now, scheduled.command.clone()));
            match scheduled.command {
                Command::Order { to, action, on } => {
                    // An order to nobody is logged but goes unanswered.
                    if let Some(i) = self.world.unit_index(&to) {
                        let reports = self.world.order(now, i, action, on);
                        out.extend(reports.into_iter().map(|r| (i, r)));
                    }
                }
                Command::Codeword { word } => out.extend(self.world.codeword(now, word)),
            }
        }

        out.extend(self.world.advance_units(&mut self.rng));
        self.world.advance_enemies();
        out.extend(
            self.world
                .spot(now, self.report_interval, &mut self.spot_rng),
        );
        out.extend(self.world.detect(now));
        out.extend(self.world.resolve_securing(now));

        let interval = self.report_interval.0;
        if interval > 0 && now.0 > 0 && now.0 % interval == 0 {
            for (i, unit) in self.world.units.iter().enumerate() {
                let reports = match unit.kind {
                    UnitKind::Squad => true,
                    UnitKind::Drone => unit.airborne,
                    UnitKind::Post => false,
                };
                if reports {
                    out.push((i, ReportKind::Position(unit.pos)));
                }
            }
        }

        for (unit, kind) in out {
            self.send(now, unit, kind);
        }
        let mut received = Vec::new();
        for queue in &mut self.in_flight {
            while queue.front().is_some_and(|r| r.received <= now) {
                let Some(report) = queue.pop_front() else {
                    break;
                };
                self.picture.apply(&report);
                received.push(report);
            }
        }
        self.tick = now.next();
        self.picture.update_estimates(self.tick);
        self.check_end();
        received
    }

    /// Puts a report on the radio. A unit's reports arrive in the order it sent
    /// them: none overtakes the one before it. The drone's data link has no delay.
    fn send(&mut self, now: Tick, unit: usize, kind: ReportKind) {
        let (min, max) = if self.world.units[unit].delayed {
            self.radio_delay
        } else {
            (Tick(0), Tick(0))
        };
        let delay = if max > min {
            min.0 + self.radio_rng.next_u64() % (max.0 - min.0 + 1)
        } else {
            min.0
        };
        let queue = &mut self.in_flight[unit];
        let earliest = queue.back().map_or(Tick(0), |r| r.received);
        queue.push_back(Report {
            from: self.world.units[unit].callsign.clone(),
            tick: now,
            received: Tick(now.0 + delay).max(earliest),
            kind,
        });
    }

    /// Ends the mission after the tick just simulated, if it is over.
    fn check_end(&mut self) {
        let world = &mut self.world;
        let elapsed = self.tick;
        let has_objective = world.buildings.iter().any(|b| b.objective);
        let escort_home = match world.objective {
            Objective::Secured { by } => world.in_exfil(world.units[by].pos),
            _ => false,
        };
        let evacuated = has_objective
            && world.objective == Objective::Held
            && world.evacuate_after.0 > 0
            && world
                .alarm
                .is_some_and(|t| elapsed.0 > t.0 + world.evacuate_after.0);
        let all_out = world.aborting
            && world.exfil.is_some()
            && world.squads().all(|u| world.in_exfil(u.pos));
        let limit = self.mission.time_limit();
        let outcome = if escort_home {
            Outcome::Success
        } else if evacuated {
            world.objective = Objective::Moved;
            Outcome::Failed {
                reason: FailReason::ObjectiveMoved,
            }
        } else if all_out {
            Outcome::Aborted
        } else if limit.0 > 0 && elapsed >= limit {
            Outcome::Failed {
                reason: FailReason::Dawn,
            }
        } else {
            return;
        };
        self.outcome = Some(outcome);
        self.debrief = Some(Debrief::build(
            &self.world,
            &self.mission,
            &self.plan,
            outcome,
            elapsed,
        ));
    }

    /// The truth next to the player's picture, for checking mistakes after a run.
    /// Only built with the cargo feature `truth-dump`. The app never enables it
    /// (architecture rule 1).
    #[cfg(feature = "truth-dump")]
    pub fn truth_dump(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let _ = writeln!(out, "TRUTH at {}", self.tick);
        for unit in &self.world.units {
            let _ = writeln!(out, "  {} at {}", unit.callsign, unit.pos);
        }
        for (e, enemy) in self.world.enemies.iter().enumerate() {
            let labels: Vec<String> = self
                .world
                .units
                .iter()
                .filter_map(|u| u.sightings[e].map(|s| format!("C{}", s.label)))
                .collect();
            let seen = if labels.is_empty() {
                "never seen".to_owned()
            } else {
                format!("seen as {}", labels.join(", "))
            };
            let _ = writeln!(
                out,
                "  enemy {} x{} at {} ({seen})",
                enemy.id, enemy.strength, enemy.pos
            );
        }
        for b in &self.world.buildings {
            let _ = writeln!(
                out,
                "  building {}: {} civilians, {} guards{}",
                b.name,
                b.civilians,
                b.guards,
                if b.objective { ", OBJECTIVE" } else { "" }
            );
        }
        let _ = writeln!(out, "  alarm: {:?}", self.world.alarm);
        let _ = writeln!(out, "PICTURE");
        for unit in self.picture.units() {
            match unit.last_position() {
                Some((tick, pos)) => {
                    let _ = writeln!(out, "  {} reported at {pos} at {tick}", unit.callsign);
                }
                None => {
                    let _ = writeln!(out, "  {} position unknown", unit.callsign);
                }
            }
        }
        for c in self.picture.contacts() {
            let strength = c.strength.map_or("?".to_owned(), |s| s.to_string());
            let lost = c.lost.map_or(String::new(), |t| format!(", lost at {t}"));
            let _ = writeln!(
                out,
                "  {} x{strength} at {} ({:?}, seen at {:.1}s, received at {}{lost})",
                c.id,
                c.pos,
                c.reliability,
                c.observed as f64 / Tick::PER_SECOND as f64,
                c.received
            );
        }
        let _ = write!(out, "{} reports still in flight", self.reports_in_flight());
        out
    }

    /// Steps until (and including) tick `last`, or until the mission ends.
    /// Returns all reports of those ticks.
    pub fn run_until(&mut self, last: Tick) -> Vec<Report> {
        let mut reports = Vec::new();
        while self.tick <= last && self.outcome.is_none() {
            reports.extend(self.step());
        }
        reports
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Action, ActionKind, Codeword, CodewordOrder};
    use crate::geom::{Pos, Waypoint};
    use crate::intel::Reliability;
    use crate::mission::{DelaySpec, EnemySpec, Point, WaypointSpec};
    use crate::picture::ReportedStatus;
    use crate::plan::{ContactRule, Pace};
    use crate::report::SecureFailure;

    /// One squad "Eagle" at 1 m/s = 100 mm per tick, position report every 5 s.
    fn mission(route: &[(&str, i64, i64)], jitter_mm_per_s: i64) -> Mission {
        let mut m = Mission::from_json(
            r#"{ "name": "test", "position_report_interval_s": 5,
                 "squads": [{ "callsign": "Eagle", "start": { "x_m": 0, "y_m": 0 },
                              "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }] }"#,
        )
        .unwrap();
        m.squads[0].speed_jitter_mm_per_s = jitter_mm_per_s;
        m.squads[0].route = route
            .iter()
            .map(|&(name, x_m, y_m)| WaypointSpec {
                name: name.into(),
                x_m,
                y_m,
            })
            .collect();
        m
    }

    /// A simulation with the mission's suggested plan.
    fn sim_of(m: &Mission, seed: u64, commands: Vec<ScheduledCommand>) -> Simulation {
        Simulation::new(m, seed, &Plan::suggested(m), commands)
    }

    #[test]
    fn estimate_tracks_a_steady_squad() {
        // Without jitter, dead reckoning stays within a step or two of the truth,
        // also around the corner at A.
        let m = mission(&[("A", 10, 0), ("B", 10, 10)], 0);
        let mut sim = sim_of(&m, 1, Vec::new());
        for _ in 0..250 {
            sim.step();
            let truth = sim.world.units[0].pos;
            let guess = sim.picture().units()[0].estimate.pos;
            assert!(truth.distance_to(guess) <= 300, "{truth:?} vs {guess:?}");
        }
    }

    fn halt() -> Command {
        Command::order("Eagle", Action::Halt)
    }

    fn resume() -> Command {
        Command::order("Eagle", Action::Resume)
    }

    fn route_cmd(route: Vec<Waypoint>) -> Command {
        Command::order("Eagle", Action::SetRoute(route))
    }

    fn ack(action: ActionKind) -> ReportKind {
        ReportKind::Acknowledged { action, on: None }
    }

    fn enemy(id: &str, x_m: i64, y_m: i64, patrol: &[(i64, i64)]) -> EnemySpec {
        EnemySpec {
            id: id.into(),
            strength: 3,
            start: Point { x_m, y_m },
            patrol: patrol
                .iter()
                .map(|&(x_m, y_m)| Point { x_m, y_m })
                .collect(),
            speed_mm_per_s: 1000,
        }
    }

    /// Squad walks east at 1 m/s and sees 30 m far.
    fn scouting_mission(enemies: Vec<EnemySpec>) -> Mission {
        let mut m = mission(&[("Blue", 200, 0)], 0);
        m.squads[0].spot_range_m = 30;
        m.enemies = enemies;
        m
    }

    fn contacts(reports: &[Report]) -> Vec<(u64, u32, Reliability)> {
        reports
            .iter()
            .filter_map(|r| match r.kind {
                ReportKind::Contact {
                    contact,
                    reliability,
                    ..
                } => Some((r.tick.0, contact, reliability)),
                _ => None,
            })
            .collect()
    }

    fn at(tick: u64, command: Command) -> ScheduledCommand {
        ScheduledCommand::new(Tick(tick), command)
    }

    fn kinds(reports: &[Report]) -> Vec<(u64, ReportKind)> {
        reports.iter().map(|r| (r.tick.0, r.kind.clone())).collect()
    }

    fn reached(name: &str, x_mm: i64, y_mm: i64) -> ReportKind {
        ReportKind::WaypointReached {
            waypoint: name.into(),
            pos: Pos::new(x_mm, y_mm),
        }
    }

    #[test]
    fn squad_moves_at_base_speed_without_jitter() {
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(9));
        assert_eq!(sim.world.units[0].pos, Pos::new(1000, 0));
    }

    #[test]
    fn waypoint_and_route_complete_are_reported_with_tick() {
        let mut sim = sim_of(&mission(&[("Blue", 1, 0), ("Red", 1, 1)], 0), 1, vec![]);
        let reports = sim.run_until(Tick(30));
        assert_eq!(
            kinds(&reports),
            vec![
                (9, reached("Blue", 1000, 0)),
                (19, reached("Red", 1000, 1000)),
                (19, ReportKind::RouteComplete),
            ]
        );
    }

    #[test]
    fn position_is_reported_at_fixed_interval() {
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        let reports = sim.run_until(Tick(100));
        let ticks: Vec<u64> = reports.iter().map(|r| r.tick.0).collect();
        assert_eq!(ticks, vec![50, 100]);
        assert_eq!(reports[0].kind, ReportKind::Position(Pos::new(5100, 0)));
    }

    #[test]
    fn interval_zero_disables_position_reports() {
        let mut m = mission(&[("Blue", 100, 0)], 0);
        m.position_report_interval_s = 0;
        let mut sim = sim_of(&m, 1, vec![]);
        assert!(sim.run_until(Tick(200)).is_empty());
    }

    #[test]
    fn halt_stops_and_resume_continues() {
        let commands = vec![at(5, halt()), at(15, resume())];
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(4));
        assert!(reports.is_empty());
        assert_eq!(sim.world.units[0].pos, Pos::new(500, 0));

        let reports = sim.run_until(Tick(14));
        assert_eq!(kinds(&reports), vec![(5, ack(ActionKind::Halt))]);
        assert_eq!(sim.world.units[0].pos, Pos::new(500, 0));

        let reports = sim.run_until(Tick(15));
        assert_eq!(kinds(&reports), vec![(15, ack(ActionKind::Resume))]);
        assert_eq!(sim.world.units[0].pos, Pos::new(600, 0));
    }

    #[test]
    fn resume_without_halt_is_acknowledged_and_changes_nothing() {
        let m = mission(&[("Blue", 10, 0)], 300);
        let mut plain = sim_of(&m, 7, vec![]);
        let mut resumed = sim_of(&m, 7, vec![at(3, resume())]);
        let plain_reports = plain.run_until(Tick(200));
        let mut resumed_reports = resumed.run_until(Tick(200));
        assert_eq!(resumed_reports.remove(0).kind, ack(ActionKind::Resume));
        assert_eq!(plain_reports, resumed_reports);
        assert_eq!(plain.world, resumed.world);
    }

    #[test]
    fn empty_route_means_no_movement_and_no_route_reports() {
        let mut sim = sim_of(&mission(&[], 0), 1, vec![]);
        let reports = sim.run_until(Tick(100));
        assert_eq!(
            kinds(&reports),
            vec![
                (50, ReportKind::Position(Pos::new(0, 0))),
                (100, ReportKind::Position(Pos::new(0, 0)))
            ]
        );
    }

    #[test]
    fn setting_an_empty_route_stops_the_squad() {
        let commands = vec![at(5, route_cmd(vec![]))];
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(30));
        assert_eq!(kinds(&reports), vec![(5, ack(ActionKind::SetRoute))]);
        assert_eq!(sim.world.units[0].pos, Pos::new(500, 0));
    }

    #[test]
    fn halt_after_route_end_is_acknowledged_and_nothing_moves() {
        let commands = vec![at(20, halt())];
        let mut sim = sim_of(&mission(&[("Blue", 1, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(30));
        assert_eq!(
            kinds(&reports),
            vec![
                (9, reached("Blue", 1000, 0)),
                (9, ReportKind::RouteComplete),
                (20, ack(ActionKind::Halt)),
            ]
        );
        assert_eq!(sim.world.units[0].pos, Pos::new(1000, 0));
    }

    #[test]
    fn new_route_after_route_end_starts_moving_again() {
        let route = vec![Waypoint {
            name: "Green".into(),
            pos: Pos::new(1000, 1000),
        }];
        let commands = vec![at(20, route_cmd(route))];
        let mut sim = sim_of(&mission(&[("Blue", 1, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(40));
        assert_eq!(
            kinds(&reports)[2..],
            [
                (20, ack(ActionKind::SetRoute)),
                (29, reached("Green", 1000, 1000)),
                (29, ReportKind::RouteComplete),
            ]
        );
    }

    #[test]
    fn new_route_does_not_lift_a_halt() {
        let route = vec![Waypoint {
            name: "Green".into(),
            pos: Pos::new(0, 5000),
        }];
        let commands = vec![at(0, halt()), at(1, route_cmd(route))];
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        sim.run_until(Tick(30));
        assert_eq!(sim.world.units[0].pos, Pos::new(0, 0));
        assert_eq!(
            sim.world.units[0].target().map(|w| w.name.as_str()),
            Some("Green")
        );
    }

    #[test]
    fn commands_run_in_tick_order_and_keep_order_within_a_tick() {
        // Given out of order; Halt then Resume in the same tick leaves the squad moving.
        let commands = vec![
            at(5, resume()),
            at(2, halt()),
            at(5, halt()),
            at(5, resume()),
        ];
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(5));
        assert_eq!(
            kinds(&reports),
            vec![
                (2, ack(ActionKind::Halt)),
                (5, ack(ActionKind::Resume)),
                (5, ack(ActionKind::Halt)),
                (5, ack(ActionKind::Resume)),
            ]
        );
        assert_eq!(sim.world.units[0].pos, Pos::new(300, 0));
        assert_eq!(sim.pending_commands(), 0);
    }

    #[test]
    fn jitter_stays_within_bounds_and_varies() {
        // 1000 mm/s ± 300 mm/s -> 70..=130 mm per tick.
        let mut sim = sim_of(&mission(&[("Blue", 1000, 0)], 300), 99, vec![]);
        let mut steps = Vec::new();
        for _ in 0..500 {
            let before = sim.world.units[0].pos.x;
            sim.step();
            steps.push(sim.world.units[0].pos.x - before);
        }
        assert!(steps.iter().all(|s| (70..=130).contains(s)));
        assert!(steps.iter().any(|&s| s != steps[0]));
    }

    #[test]
    fn picture_knows_only_what_was_reported() {
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(40));
        assert_eq!(sim.picture().units()[0].last_position(), None);

        sim.run_until(Tick(53));
        assert_eq!(
            sim.picture().units()[0].last_position(),
            Some((Tick(50), Pos::new(5100, 0)))
        );
        assert_ne!(sim.world.units[0].pos, Pos::new(5100, 0));
        assert_eq!(sim.picture().radio_log().len(), 1);
    }

    #[test]
    fn picture_tracks_waypoints_and_route_state() {
        let route = vec![Waypoint {
            name: "Green".into(),
            pos: Pos::new(0, 0),
        }];
        let commands = vec![at(25, route_cmd(route))];
        let mut sim = sim_of(&mission(&[("Blue", 1, 0), ("Red", 2, 0)], 0), 1, commands);
        sim.run_until(Tick(20));
        assert_eq!(sim.picture().units()[0].reached, ["Blue", "Red"]);
        assert_eq!(
            sim.picture().units()[0].status,
            ReportedStatus::RouteComplete
        );

        sim.run_until(Tick(25));
        assert_eq!(
            sim.picture().units()[0].status,
            ReportedStatus::Moving,
            "a new route resets the flag"
        );
    }

    #[test]
    fn issued_command_runs_at_the_next_step_and_is_logged() {
        let mut sim = sim_of(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(9));
        sim.issue(halt());
        assert_eq!(sim.pending_commands(), 1);
        let reports = sim.step();
        assert_eq!(kinds(&reports), [(10, ack(ActionKind::Halt))]);
        assert_eq!(sim.command_log(), [at(10, halt())]);
        assert_eq!(sim.picture().units()[0].ordered_route[0].name, "Blue");
    }

    #[test]
    fn issued_command_runs_after_commands_scheduled_for_the_same_tick() {
        let mut sim = sim_of(
            &mission(&[("Blue", 100, 0)], 0),
            1,
            vec![at(5, halt()), at(8, halt())],
        );
        sim.run_until(Tick(4));
        sim.issue(resume());
        sim.step();
        assert_eq!(sim.command_log(), [at(5, halt()), at(5, resume())]);
        assert_eq!(sim.pending_commands(), 1);
    }

    #[test]
    fn enemy_is_reported_when_it_comes_into_sight_and_gets_clearer() {
        // Enemy at 100 m. Squad starts at 0 and moves 0.1 m per tick, range 30 m:
        // in sight from 70 m (tick 699), probable from 80 m, confirmed from 90 m.
        let mut sim = sim_of(&scouting_mission(vec![enemy("E", 100, 0, &[])]), 1, vec![]);
        let reports = sim.run_until(Tick(905));
        let seen = contacts(&reports);
        assert_eq!(seen[0], (699, 1, Reliability::Unclear));
        assert!(seen.contains(&(799, 1, Reliability::Probable)));
        assert!(seen.contains(&(899, 1, Reliability::Confirmed)));
        // Repeated every 5 s while in sight.
        assert!(seen.contains(&(749, 1, Reliability::Unclear)));
        // Confirmed is exact.
        let last = reports
            .iter()
            .rev()
            .find_map(|r| match &r.kind {
                ReportKind::Contact { pos, strength, .. } => Some((*pos, *strength)),
                _ => None,
            })
            .unwrap();
        assert_eq!(last, (Pos::from_metres(100, 0), Some(3)));
    }

    #[test]
    fn sighting_errors_stay_within_the_reliability_limit() {
        let mut sim = sim_of(&scouting_mission(vec![enemy("E", 100, 0, &[])]), 9, vec![]);
        for r in sim.run_until(Tick(1000)) {
            if let ReportKind::Contact {
                pos, reliability, ..
            } = r.kind
            {
                let error = pos.distance_to(Pos::from_metres(100, 0));
                assert!(error <= reliability.max_position_error(), "{r}");
            }
        }
    }

    #[test]
    fn contact_is_lost_when_out_of_sight_and_keeps_its_number() {
        // Enemy patrols north, out of the squad's sight, and comes back.
        let enemies = vec![
            enemy("Far", 0, 500, &[]),
            enemy("Walker", 10, 0, &[(10, 60)]),
        ];
        let mut m = scouting_mission(enemies);
        m.squads[0].route.clear();
        let mut sim = sim_of(&m, 1, vec![]);
        let reports = sim.run_until(Tick(1300));
        let events: Vec<(u64, ReportKind)> = kinds(&reports)
            .into_iter()
            .filter(|(_, k)| {
                matches!(
                    k,
                    ReportKind::ContactLost { .. }
                        | ReportKind::Contact {
                            reliability: Reliability::Unclear,
                            ..
                        }
                )
            })
            .collect();
        // Enemies move before the squad looks. After tick 282 the walker is
        // 28.3 m north and 10 m east: more than 30 m away.
        assert_eq!(
            events
                .iter()
                .find(|(_, k)| matches!(k, ReportKind::ContactLost { .. })),
            Some(&(282, ReportKind::ContactLost { contact: 1 }))
        );
        let numbers: Vec<u32> = contacts(&reports).iter().map(|c| c.1).collect();
        assert!(
            numbers.iter().all(|&n| n == 1),
            "the far group is never seen"
        );
        assert!(
            contacts(&reports).iter().any(|c| c.0 > 900),
            "seen again on the way back"
        );
    }

    #[test]
    fn picture_never_holds_an_enemy_that_was_not_reported() {
        let m = scouting_mission(vec![enemy("Far", 0, 500, &[])]);
        let mut sim = sim_of(&m, 1, vec![]);
        sim.run_until(Tick(2000));
        assert!(sim.picture().contacts().is_empty());
    }

    fn delayed(min: u64, max: u64) -> Mission {
        let mut m = mission(&[("Blue", 100, 0)], 0);
        m.radio_delay_s = DelaySpec { min, max };
        m
    }

    #[test]
    fn reports_arrive_after_the_radio_delay() {
        let mut sim = sim_of(&delayed(3, 3), 1, vec![]);
        assert!(
            sim.run_until(Tick(79)).is_empty(),
            "position of tick 50 still on its way"
        );
        assert_eq!(sim.picture().units()[0].last_position(), None);
        assert_eq!(sim.reports_in_flight(), 1);
        let reports = sim.run_until(Tick(80));
        assert_eq!(reports.len(), 1);
        assert_eq!((reports[0].tick, reports[0].received), (Tick(50), Tick(80)));
        assert_eq!(
            sim.picture().units()[0].last_position(),
            Some((Tick(50), Pos::new(5100, 0))),
            "the picture shows when it was seen, not when it arrived"
        );
    }

    #[test]
    fn delayed_reports_keep_their_order_and_stay_in_range() {
        let commands = (0..40).map(|i| at(i * 3, resume())).collect();
        let mut sim = sim_of(&delayed(2, 8), 5, commands);
        let reports = sim.run_until(Tick(600));
        // 40 acknowledgements and 8 position reports were sent until tick 400.
        assert_eq!(
            reports.iter().filter(|r| r.tick <= Tick(400)).count(),
            40 + 8
        );
        let mut last = Tick(0);
        for r in &reports {
            assert!(r.received >= last, "no report overtakes another");
            assert!(r.received.0 >= r.tick.0 + 20);
            last = r.received;
        }
        assert!(reports.iter().any(|r| r.received.0 > r.tick.0 + 20));
        let sent: Vec<Tick> = reports.iter().map(|r| r.tick).collect();
        assert!(sent.is_sorted());
    }

    #[test]
    fn orders_reach_the_squad_at_once_even_with_radio_delay() {
        let mut sim = sim_of(&delayed(5, 5), 1, vec![at(2, halt())]);
        sim.run_until(Tick(10));
        assert_eq!(sim.world.units[0].pos, Pos::new(200, 0), "halted at tick 2");
        assert_eq!(
            sim.picture().radio_log().len(),
            1,
            "order logged, ack still on its way"
        );
    }

    #[test]
    fn spotting_and_delay_do_not_change_the_march() {
        let plain = mission(&[("Blue", 300, 0)], 300);
        let mut busy = scouting_mission(vec![enemy("E", 150, 10, &[(150, -10)])]);
        busy.squads[0].route = plain.squads[0].route.clone();
        busy.squads[0].speed_jitter_mm_per_s = 300;
        busy.radio_delay_s = DelaySpec { min: 2, max: 8 };
        let mut a = sim_of(&plain, 42, vec![]);
        let mut b = sim_of(&busy, 42, vec![]);
        for _ in 0..2500 {
            a.step();
            b.step();
            assert_eq!(a.world.units[0].pos, b.world.units[0].pos);
        }
    }

    // ---- M4: several units, code words, drone, post, buildings, alarm, end ----

    /// Two squads at 1 m/s without jitter and sight, a house with civilians,
    /// the barn with the objective, a pickup point and recon on offer.
    fn op_mission() -> Mission {
        Mission::from_json(
            r#"{
            "name": "op", "position_report_interval_s": 0, "time_limit_s": 600,
            "squads": [
                { "callsign": "Eagle", "start": { "x_m": 0, "y_m": 0 },
                  "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 },
                { "callsign": "Viper", "start": { "x_m": 0, "y_m": 2 },
                  "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }
            ],
            "enemy_detect_range_m": 10,
            "buildings": [
                { "name": "House", "x_m": 50, "y_m": 0, "civilians": 2 },
                { "name": "Barn", "x_m": 50, "y_m": 40, "guards": 1, "objective": true }
            ],
            "exfil": { "name": "Pickup", "x_m": 0, "y_m": -20, "radius_m": 5 },
            "alarm_evacuate_s": 60, "secure_range_m": 5, "secure_s": 3,
            "recon": { "points": 5, "post_cost": 2, "drone_s_per_point": 20 },
            "drone": { "callsign": "Hawk", "base": { "x_m": 0, "y_m": 0 },
                       "speed_mm_per_s": 10000, "spot_range_m": 40 },
            "observation_post": { "callsign": "Owl", "spot_range_m": 30,
                                  "sites": [{ "name": "Hill", "x_m": 100, "y_m": 100 }] },
            "phase_lines": [{ "name": "Red", "from": { "x_m": 10, "y_m": -50 },
                              "to": { "x_m": 10, "y_m": 50 } }]
        }"#,
        )
        .unwrap()
    }

    fn wp(name: &str, x_m: i64, y_m: i64) -> Waypoint {
        Waypoint {
            name: name.into(),
            pos: Pos::from_metres(x_m, y_m),
        }
    }

    fn plan_with_routes(m: &Mission, eagle: Vec<Waypoint>, viper: Vec<Waypoint>) -> Plan {
        let mut plan = Plan::suggested(m);
        plan.squads[0].route = eagle;
        plan.squads[1].route = viper;
        plan
    }

    fn order(to: &str, action: Action) -> Command {
        Command::order(to, action)
    }

    fn word(word: Codeword) -> Command {
        Command::Codeword { word }
    }

    /// `(tick, from, kind)` of every report.
    fn log(reports: &[Report]) -> Vec<(u64, String, ReportKind)> {
        reports
            .iter()
            .map(|r| (r.tick.0, r.from.clone(), r.kind.clone()))
            .collect()
    }

    fn has(reports: &[Report], from: &str, kind: &ReportKind) -> bool {
        reports.iter().any(|r| r.from == from && &r.kind == kind)
    }

    #[test]
    fn orders_go_to_the_named_unit_only() {
        let m = op_mission();
        let plan = plan_with_routes(&m, vec![wp("A", 10, 0)], vec![wp("B", 0, 12)]);
        let mut sim = Simulation::new(&m, 1, &plan, vec![at(3, order("Viper", Action::Halt))]);
        let reports = sim.run_until(Tick(200));
        assert!(has(&reports, "Viper", &ack(ActionKind::Halt)));
        assert!(!has(&reports, "Eagle", &ack(ActionKind::Halt)));
        assert_eq!(sim.world.units[0].pos, Pos::from_metres(10, 0));
        assert_eq!(
            sim.world.units[1].pos,
            Pos::new(0, 2300),
            "halted after 3 ticks"
        );
    }

    #[test]
    fn an_order_to_nobody_is_logged_and_unanswered() {
        let m = op_mission();
        let mut sim = sim_of(&m, 1, vec![at(0, order("Ghost", Action::Halt))]);
        assert!(sim.run_until(Tick(50)).is_empty());
        assert_eq!(sim.picture().radio_log().len(), 1);
    }

    #[test]
    fn planned_code_word_order_waits_and_fires_once() {
        let m = op_mission();
        let mut plan = Plan::suggested(&m);
        plan.squads[0].on_codeword = vec![CodewordOrder {
            codeword: Codeword::Anchor,
            action: Action::SetRoute(vec![wp("North", 0, 10)]),
        }];
        let commands = vec![
            at(5, word(Codeword::Heron)),
            at(10, word(Codeword::Anchor)),
            at(20, word(Codeword::Anchor)),
        ];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = sim.run_until(Tick(9));
        assert_eq!(sim.world.units[0].pos, Pos::new(0, 0), "waits for its word");
        assert_eq!(
            log(&reports),
            [
                (
                    5,
                    "Eagle".into(),
                    ReportKind::CodewordReceived(Codeword::Heron)
                ),
                (
                    5,
                    "Viper".into(),
                    ReportKind::CodewordReceived(Codeword::Heron)
                ),
            ],
            "every squad confirms a word, even one it has no order for"
        );
        sim.run_until(Tick(200));
        assert_eq!(sim.world.units[0].pos, Pos::from_metres(0, 10));
        assert_eq!(
            sim.world.units[1].pos,
            Pos::from_metres(0, 2),
            "Viper had no order"
        );
        assert!(sim.world.units[0].waiting.is_empty(), "fired once");
        let picture = &sim.picture().units()[0];
        assert!(picture.waiting.is_empty());
        assert_eq!(picture.ordered_route, [wp("North", 0, 10)]);
    }

    #[test]
    fn live_conditional_order_is_acknowledged_and_waits() {
        let m = op_mission();
        let plan = plan_with_routes(&m, vec![], vec![wp("B", 0, 100)]);
        let conditional = Command::Order {
            to: "Viper".into(),
            action: Action::Halt,
            on: Some(Codeword::Lantern),
        };
        let commands = vec![at(1, conditional), at(50, word(Codeword::Lantern))];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = sim.run_until(Tick(49));
        assert!(has(
            &reports,
            "Viper",
            &ReportKind::Acknowledged {
                action: ActionKind::Halt,
                on: Some(Codeword::Lantern)
            }
        ));
        assert_eq!(sim.picture().units()[1].waiting.len(), 1);
        assert!(!sim.world.units[1].halted, "still moving");
        sim.run_until(Tick(60));
        assert!(sim.world.units[1].halted);
        assert_eq!(sim.picture().units()[1].status, ReportedStatus::Halted);
    }

    #[test]
    fn abort_sends_squads_out_and_ends_the_mission_as_aborted() {
        let m = op_mission();
        let mut plan = plan_with_routes(&m, vec![wp("A", 30, 0)], vec![wp("B", 0, 30)]);
        plan.squads[1].fallback = vec![wp("Bend", 10, 10), wp("Pickup", 0, -20)];
        let mut sim = Simulation::new(&m, 1, &plan, vec![at(100, word(Codeword::Abort))]);
        sim.run_until(Tick(2000));
        assert_eq!(sim.outcome(), Some(Outcome::Aborted));
        assert!(sim.world.in_exfil(sim.world.units[0].pos));
        assert!(sim.world.in_exfil(sim.world.units[1].pos));
        let viper = &sim.picture().units()[1];
        assert!(
            viper.reached.contains(&"Bend".to_owned()),
            "took its fallback"
        );
        let eagle = &sim.picture().units()[0];
        assert_eq!(
            eagle.ordered_route[0].name, "Pickup",
            "no fallback: straight out"
        );
    }

    #[test]
    fn drone_flies_burns_its_time_returns_and_lands() {
        let mut m = op_mission();
        m.radio_delay_s = DelaySpec { min: 2, max: 2 };
        let mut plan = Plan::suggested(&m);
        plan.recon.drone_points = 1; // 20 s = 200 ticks
        let route = Action::SetRoute(vec![wp("Over", 50, 0)]);
        let mut sim = Simulation::new(&m, 1, &plan, vec![at(0, order("Hawk", route.clone()))]);
        let reports = sim.run_until(Tick(300));
        let drone: Vec<(u64, ReportKind)> = reports
            .iter()
            .filter(|r| r.from == "Hawk")
            .map(|r| {
                assert_eq!(r.received, r.tick, "data link: no delay");
                (r.tick.0, r.kind.clone())
            })
            .filter(|(_, k)| !matches!(k, ReportKind::Building { .. }))
            .collect();
        // 1 km per tick: over the house at tick 49. At tick 50 it has 149 ticks
        // left and needs 50 home plus 100 reserve: it turns back and lands at tick 99.
        assert_eq!(
            drone,
            [
                (0, ack(ActionKind::SetRoute)),
                (0, ReportKind::DroneLaunched),
                (49, reached("Over", 50_000, 0)),
                (49, ReportKind::RouteComplete),
                (50, ReportKind::DroneReturning),
                (99, ReportKind::DroneLanded),
            ]
        );
        assert_eq!(sim.world.units[2].flight_left, Tick(0));
        sim.issue(order("Hawk", route));
        let reports = sim.step();
        assert_eq!(
            log(&reports)[1],
            (301, "Hawk".into(), ReportKind::DroneUnavailable)
        );
        assert_eq!(sim.picture().units()[2].status, ReportedStatus::Grounded);
    }

    #[test]
    fn drone_sees_at_most_probable_and_only_when_airborne() {
        let mut m = op_mission();
        m.enemies = vec![enemy("E", 0, 5, &[])];
        let mut plan = Plan::suggested(&m);
        plan.recon.drone_points = 1;
        let mut sim = Simulation::new(
            &m,
            1,
            &plan,
            vec![at(
                30,
                order("Hawk", Action::SetRoute(vec![wp("Over", 50, 0)])),
            )],
        );
        let reports = sim.run_until(Tick(29));
        assert!(
            contacts(&reports).is_empty(),
            "on the ground it sees nothing"
        );
        let reports = sim.run_until(Tick(300));
        let seen = contacts(&reports);
        assert!(!seen.is_empty());
        assert!(seen.iter().all(|c| c.2 != Reliability::Confirmed));
        assert!(reports.iter().any(|r| matches!(
            &r.kind,
            ReportKind::Building { building, reliability: Reliability::Probable, armed: None, .. } if building == "House"
        )));
        assert!(
            reports
                .iter()
                .any(|r| matches!(r.kind, ReportKind::ContactLost { .. })),
            "after landing the contact is lost"
        );
    }

    #[test]
    fn post_stays_put_and_reports_what_it_sees() {
        let mut m = op_mission();
        m.enemies = vec![enemy("E", 110, 100, &[])];
        let mut plan = Plan::suggested(&m);
        plan.recon.post = Some(0);
        let commands = vec![at(1, order("Owl", Action::SetRoute(vec![wp("X", 0, 0)])))];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = sim.run_until(Tick(100));
        assert_eq!(sim.world.units[2].pos, Pos::from_metres(100, 100));
        assert!(contacts(&reports).contains(&(0, 1, Reliability::Confirmed)));
        assert!(
            !reports
                .iter()
                .any(|r| matches!(r.kind, ReportKind::Position(_)))
        );
        assert_eq!(sim.picture().units()[2].status, ReportedStatus::Observing);
    }

    #[test]
    fn units_share_contact_numbers() {
        let mut m = op_mission();
        m.squads[0].spot_range_m = 30;
        m.enemies = vec![enemy("Near", 20, 0, &[]), enemy("Far", 110, 100, &[])];
        let mut plan = Plan::suggested(&m);
        plan.recon.post = Some(0);
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        let reports = sim.run_until(Tick(5));
        let by_unit: Vec<(String, u32)> = reports
            .iter()
            .filter_map(|r| match r.kind {
                ReportKind::Contact { contact, .. } => Some((r.from.clone(), contact)),
                _ => None,
            })
            .collect();
        assert_eq!(by_unit, [("Eagle".into(), 1), ("Owl".into(), 2)]);
    }

    #[test]
    fn building_report_improves_with_distance() {
        let mut m = op_mission();
        m.squads[0].spot_range_m = 30;
        let plan = plan_with_routes(&m, vec![wp("Door", 49, 0)], vec![]);
        let mut sim = Simulation::new(&m, 3, &plan, vec![]);
        let reports = sim.run_until(Tick(600));
        let views: Vec<(Reliability, Option<u32>, Option<bool>)> = reports
            .iter()
            .filter_map(|r| match &r.kind {
                ReportKind::Building {
                    building,
                    persons,
                    armed,
                    reliability,
                } if building == "House" => Some((*reliability, *persons, *armed)),
                _ => None,
            })
            .collect();
        assert_eq!(
            views.len(),
            2,
            "unclear is not reported, then probable, then confirmed"
        );
        assert_eq!(views[0].0, Reliability::Probable);
        assert!(views[0].1.is_some_and(|p| (1..=3).contains(&p)) && views[0].2.is_none());
        assert_eq!(views[1], (Reliability::Confirmed, Some(2), Some(false)));
        let entry = &sim.picture().buildings()[0];
        assert_eq!(entry.report.as_ref().map(|r| r.persons), Some(Some(2)));
    }

    #[test]
    fn enemies_notice_squads_at_range_and_quiet_halves_it() {
        let mut m = op_mission();
        m.enemies = vec![enemy("E", 20, 0, &[])];
        let fast = plan_with_routes(&m, vec![wp("A", 30, 0)], vec![]);
        let mut quiet = fast.clone();
        quiet.squads[0].pace = Pace::Quiet;
        let compromised = |plan: &Plan| {
            let mut sim = Simulation::new(&m, 1, plan, vec![]);
            let reports = sim.run_until(Tick(1000));
            let ticks: Vec<u64> = reports
                .iter()
                .filter(|r| r.kind == ReportKind::Compromised)
                .map(|r| r.tick.0)
                .collect();
            (ticks, sim.world.alarm)
        };
        // Fast: 10 m away after 100 ticks of 100 mm.
        assert_eq!(compromised(&fast), (vec![99], Some(Tick(99))));
        // Quiet: 70 mm per tick, noticed at 5 m: 15 m after 215 ticks.
        assert_eq!(compromised(&quiet), (vec![214], Some(Tick(214))));
    }

    #[test]
    fn secure_needs_the_squad_at_the_building() {
        let m = op_mission();
        let mut sim = sim_of(
            &m,
            1,
            vec![at(0, order("Eagle", Action::Secure("Barn".into())))],
        );
        let reports = sim.run_until(Tick(10));
        assert_eq!(
            reports[1].kind,
            ReportKind::SecureFailed {
                building: "Barn".into(),
                reason: SecureFailure::NotInPosition
            }
        );
    }

    #[test]
    fn securing_the_wrong_house_endangers_civilians_and_raises_the_alarm() {
        let m = op_mission();
        let plan = plan_with_routes(&m, vec![wp("House", 50, 0)], vec![]);
        let secure = order("Eagle", Action::Secure("House".into()));
        let mut sim = Simulation::new(&m, 1, &plan, vec![at(500, secure)]);
        let reports = sim.run_until(Tick(530));
        assert_eq!(
            log(&reports).last().unwrap(),
            &(
                530,
                "Eagle".into(),
                ReportKind::ObjectiveNotFound {
                    building: "House".into()
                }
            )
        );
        assert_eq!(sim.world.alarm, Some(Tick(530)));
        assert!(sim.world.civilians_endangered);
        // 60 s after the alarm the objective is gone.
        sim.run_until(Tick(1129));
        assert_eq!(sim.outcome(), None);
        sim.run_until(Tick(1130));
        assert_eq!(
            sim.outcome(),
            Some(Outcome::Failed {
                reason: FailReason::ObjectiveMoved
            })
        );
        let debrief = sim.debrief().unwrap();
        let grade = |c| {
            debrief
                .gradings
                .iter()
                .find(|g| g.criterion == c)
                .unwrap()
                .grade
        };
        assert_eq!(
            grade(crate::debrief::Criterion::Civilians),
            crate::debrief::Grade::Bad
        );
        assert_eq!(
            grade(crate::debrief::Criterion::Rules),
            crate::debrief::Grade::Partial
        );
        assert_eq!(
            grade(crate::debrief::Criterion::Mission),
            crate::debrief::Grade::Bad
        );
        assert!(!debrief.buildings[1].objective, "taken away");
    }

    #[test]
    fn securing_the_barn_and_bringing_her_out_is_a_success() {
        let mut m = op_mission();
        m.time_limit_s = 2000;
        let plan = plan_with_routes(&m, vec![wp("Barn", 50, 40)], vec![]);
        let commands = vec![
            at(700, order("Eagle", Action::Secure("Barn".into()))),
            at(
                731,
                order("Eagle", Action::SetRoute(vec![wp("Pickup", 0, -20)])),
            ),
        ];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = sim.run_until(Tick(730));
        assert!(has(
            &reports,
            "Eagle",
            &ReportKind::ObjectiveSecured {
                building: "Barn".into()
            }
        ));
        assert!(sim.picture().objective_secured());
        assert!(sim.debrief().is_none(), "no truth before the end");
        sim.run_until(Tick(3000));
        assert_eq!(sim.outcome(), Some(Outcome::Success));
        let end = sim.tick();
        assert!(
            sim.step().is_empty() && sim.tick() == end,
            "nothing happens after the end"
        );
        let debrief = sim.debrief().unwrap();
        assert!(
            debrief
                .gradings
                .iter()
                .all(|g| g.grade == crate::debrief::Grade::Good)
        );
        assert_eq!(debrief.ended_at, end);
    }

    #[test]
    fn after_an_alarm_one_squad_alone_cannot_secure() {
        let mut m = op_mission();
        m.enemies = vec![enemy("Guard", 58, 40, &[])];
        m.alarm_evacuate_s = 300;
        let plan = plan_with_routes(&m, vec![wp("Barn", 50, 40)], vec![]);
        let secure = |to| order(to, Action::Secure("Barn".into()));
        let commands = vec![
            at(700, secure("Eagle")),
            at(
                700,
                order("Viper", Action::SetRoute(vec![wp("Barn", 50, 41)])),
            ),
            at(1400, secure("Eagle")),
            at(1400, secure("Viper")),
        ];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = sim.run_until(Tick(730));
        assert!(sim.world.alarm.is_some());
        assert!(has(
            &reports,
            "Eagle",
            &ReportKind::SecureFailed {
                building: "Barn".into(),
                reason: SecureFailure::Outnumbered
            }
        ));
        let reports = sim.run_until(Tick(1430));
        assert!(has(
            &reports,
            "Eagle",
            &ReportKind::ObjectiveSecured {
                building: "Barn".into()
            }
        ));
        assert!(
            has(
                &reports,
                "Viper",
                &ReportKind::ObjectiveNotFound {
                    building: "Barn".into()
                }
            ),
            "she is already out"
        );
    }

    #[test]
    fn phase_lines_are_reported_once_when_crossed() {
        let m = op_mission();
        let plan = plan_with_routes(&m, vec![wp("A", 30, 0), wp("B", 0, 0)], vec![]);
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        let lines: Vec<u64> = sim
            .run_until(Tick(1000))
            .iter()
            .filter(|r| matches!(r.kind, ReportKind::PhaseLine { .. }))
            .map(|r| r.tick.0)
            .collect();
        assert_eq!(lines, [99, 499], "out at 10 m, back at 10 m");
    }

    #[test]
    fn entering_a_no_go_zone_breaks_the_rules_once_per_entry() {
        let mut m = op_mission();
        m.no_go_zones = Mission::from_json(
            r#"{ "name": "z", "position_report_interval_s": 0,
                 "squads": [{ "callsign": "A", "start": { "x_m": 0, "y_m": 0 },
                              "speed_mm_per_s": 1, "speed_jitter_mm_per_s": 0 }],
                 "no_go_zones": [{ "name": "Village", "x_m": 25, "y_m": 0, "radius_m": 5 }] }"#,
        )
        .unwrap()
        .no_go_zones;
        let plan = plan_with_routes(&m, vec![wp("A", 50, 0), wp("B", 0, 0)], vec![]);
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        sim.run_until(Tick(1200));
        assert_eq!(sim.world.rule_violations, 2, "in and out twice");
    }

    #[test]
    fn hold_rule_stops_the_squad_at_first_sight() {
        let mut m = op_mission();
        m.squads[0].spot_range_m = 30;
        m.enemies = vec![enemy("E", 60, 0, &[])];
        let mut plan = plan_with_routes(&m, vec![wp("A", 50, 0)], vec![]);
        plan.squads[0].on_contact = ContactRule::Hold;
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        let reports = sim.run_until(Tick(600));
        assert!(has(
            &reports,
            "Eagle",
            &ReportKind::OnContact {
                rule: ContactRule::Hold,
                contact: 1,
                retreat_to: None
            }
        ));
        assert_eq!(sim.world.units[0].pos, Pos::from_metres(30, 0));
        assert_eq!(sim.picture().units()[0].status, ReportedStatus::Halted);
    }

    #[test]
    fn evade_rule_falls_back_to_the_last_waypoint() {
        let mut m = op_mission();
        m.squads[0].spot_range_m = 30;
        m.enemies = vec![enemy("E", 60, 0, &[])];
        let mut plan = plan_with_routes(&m, vec![wp("A", 10, 0), wp("B", 50, 0)], vec![]);
        plan.squads[0].on_contact = ContactRule::Evade;
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        let reports = sim.run_until(Tick(1000));
        assert!(has(
            &reports,
            "Eagle",
            &ReportKind::OnContact {
                rule: ContactRule::Evade,
                contact: 1,
                retreat_to: Some(wp("A", 10, 0))
            }
        ));
        assert_eq!(sim.world.units[0].pos, Pos::from_metres(10, 0));
        assert_eq!(
            sim.picture().units()[0].status,
            ReportedStatus::RouteComplete
        );
    }

    #[test]
    fn dawn_ends_the_mission_and_only_then_is_there_a_debrief() {
        let m = op_mission();
        let mut sim = sim_of(&m, 1, vec![]);
        sim.run_until(Tick(5998));
        assert!(sim.debrief().is_none());
        sim.step();
        assert_eq!(
            sim.outcome(),
            Some(Outcome::Failed {
                reason: FailReason::Dawn
            })
        );
        assert_eq!(sim.debrief().unwrap().ended_at, Tick(6000));
    }
}
