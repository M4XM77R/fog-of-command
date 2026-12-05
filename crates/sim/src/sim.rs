//! The fixed-tick simulation loop.

use std::collections::VecDeque;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};

use crate::command::{Command, ScheduledCommand};
use crate::geom::Tick;
use crate::mission::Mission;
use crate::picture::{Briefing, PlayerPicture};
use crate::report::{Report, ReportKind};
use crate::world::{MoveEvent, SpotEvent, WorldState};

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

/// One running mission. Same mission, seed and commands always give the same reports.
#[derive(Debug, Clone)]
pub struct Simulation {
    tick: Tick,
    world: WorldState,
    picture: PlayerPicture,
    /// Marching speed jitter.
    rng: ChaCha8Rng,
    /// Radio delay of each report.
    radio_rng: ChaCha8Rng,
    /// Position and strength errors of sightings.
    spot_rng: ChaCha8Rng,
    pending: VecDeque<ScheduledCommand>,
    /// Reports sent but not yet received, in order of arrival.
    in_flight: VecDeque<Report>,
    /// Shortest and longest radio delay.
    radio_delay: (Tick, Tick),
    /// Every executed command with the tick it ran at. Replaying it gives the same run.
    command_log: Vec<ScheduledCommand>,
    report_interval: Tick,
}

impl Simulation {
    pub fn new(mission: &Mission, seed: u64, mut commands: Vec<ScheduledCommand>) -> Self {
        // Stable sort: commands for the same tick keep their order.
        commands.sort_by_key(|c| c.at);
        Self {
            tick: Tick(0),
            world: WorldState::from_mission(mission),
            picture: PlayerPicture::new(Briefing::from_mission(mission)),
            rng: rng(seed, STREAM_MARCH),
            radio_rng: rng(seed, STREAM_RADIO),
            spot_rng: rng(seed, STREAM_SPOTTING),
            pending: commands.into(),
            in_flight: VecDeque::new(),
            radio_delay: mission.radio_delay(),
            command_log: Vec::new(),
            report_interval: mission.position_report_interval(),
        }
    }

    /// The tick that the next call to `step` will simulate.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn picture(&self) -> &PlayerPicture {
        &self.picture
    }

    /// Gives a command now. It runs at the start of the next `step`, after any
    /// commands already scheduled for that tick.
    pub fn issue(&mut self, command: Command) {
        let now = self.tick;
        let index = self.pending.partition_point(|c| c.at <= now);
        self.pending
            .insert(index, ScheduledCommand::new(now, command));
    }

    /// Every command executed so far, with its tick. Pass it to `Simulation::new`
    /// with the same mission and seed to replay the run.
    pub fn command_log(&self) -> &[ScheduledCommand] {
        &self.command_log
    }

    /// Number of commands not yet executed.
    pub fn pending_commands(&self) -> usize {
        self.pending.len()
    }

    /// Number of reports on their way to Control.
    pub fn reports_in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Simulates one tick: commands first, then movement, sightings and the
    /// position report. These are sent now and arrive after the radio delay.
    /// Returns the reports that reached Control during this tick.
    pub fn step(&mut self) -> Vec<Report> {
        let now = self.tick;
        let mut reports = Vec::new();
        let squad = &mut self.world.squad;

        while self.pending.front().is_some_and(|c| c.at <= now) {
            let Some(scheduled) = self.pending.pop_front() else {
                break;
            };
            let kind = scheduled.command.kind();
            self.picture.note_order(now, &scheduled.command);
            self.command_log
                .push(ScheduledCommand::new(now, scheduled.command.clone()));
            squad.execute(scheduled.command);
            reports.push(ReportKind::Acknowledged(kind));
        }

        for event in squad.advance(&mut self.rng) {
            reports.push(match event {
                MoveEvent::WaypointReached(waypoint) => ReportKind::WaypointReached {
                    waypoint,
                    pos: squad.pos,
                },
                MoveEvent::RouteComplete => ReportKind::RouteComplete,
            });
        }

        let squad_pos = squad.pos;
        self.world.advance_enemies();
        for event in self
            .world
            .spot(now, self.report_interval, &mut self.spot_rng)
        {
            reports.push(match event {
                SpotEvent::Seen {
                    label,
                    pos,
                    strength,
                    reliability,
                } => ReportKind::Contact {
                    contact: label,
                    pos,
                    strength,
                    reliability,
                },
                SpotEvent::Lost { label } => ReportKind::ContactLost { contact: label },
            });
        }

        let interval = self.report_interval.0;
        if interval > 0 && now.0 > 0 && now.0 % interval == 0 {
            reports.push(ReportKind::Position(squad_pos));
        }

        for kind in reports {
            self.send(now, kind);
        }
        let mut received = Vec::new();
        while self.in_flight.front().is_some_and(|r| r.received <= now) {
            let Some(report) = self.in_flight.pop_front() else {
                break;
            };
            self.picture.apply(&report);
            received.push(report);
        }
        self.tick = now.next();
        received
    }

    /// Puts a report on the radio. Reports arrive in the order they were sent:
    /// none overtakes the one before it.
    fn send(&mut self, now: Tick, kind: ReportKind) {
        let (min, max) = self.radio_delay;
        let delay = if max > min {
            min.0 + self.radio_rng.next_u64() % (max.0 - min.0 + 1)
        } else {
            min.0
        };
        let earliest = self.in_flight.back().map_or(Tick(0), |r| r.received);
        self.in_flight.push_back(Report {
            tick: now,
            received: Tick(now.0 + delay).max(earliest),
            kind,
        });
    }

    /// The truth next to the player's picture, for checking mistakes after a run.
    /// Only built with the cargo feature `truth-dump`. The app never enables it
    /// (architecture rule 1).
    #[cfg(feature = "truth-dump")]
    pub fn truth_dump(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let squad = &self.world.squad;
        let _ = writeln!(out, "TRUTH at {}", self.tick);
        let _ = writeln!(out, "  squad at {}", squad.pos);
        for (enemy, sighting) in self.world.enemies.iter().zip(&squad.sightings) {
            let seen =
                sighting.map_or("never seen".to_owned(), |s| format!("seen as C{}", s.label));
            let _ = writeln!(
                out,
                "  enemy {} x{} at {} ({seen})",
                enemy.id, enemy.strength, enemy.pos
            );
        }
        let _ = writeln!(out, "PICTURE");
        match self.picture.last_position() {
            Some((tick, pos)) => {
                let _ = writeln!(out, "  squad reported at {pos} at {tick}");
            }
            None => {
                let _ = writeln!(out, "  squad position unknown");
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
        let _ = write!(out, "{} reports still in flight", self.in_flight.len());
        out
    }

    /// Steps until (and including) tick `last`. Returns all reports of those ticks.
    pub fn run_until(&mut self, last: Tick) -> Vec<Report> {
        let mut reports = Vec::new();
        while self.tick <= last {
            reports.extend(self.step());
        }
        reports
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, CommandKind};
    use crate::geom::{Pos, Waypoint};
    use crate::intel::Reliability;
    use crate::mission::{DelaySpec, EnemySpec, Point, SquadSpec, WaypointSpec};

    /// 1 m/s = 100 mm per tick, no jitter, position report every 5 s.
    fn mission(route: &[(&str, i64, i64)], jitter_mm_per_s: i64) -> Mission {
        Mission {
            name: "test".into(),
            squad: SquadSpec {
                callsign: "Eagle".into(),
                start: Point { x_m: 0, y_m: 0 },
                speed_mm_per_s: 1000,
                speed_jitter_mm_per_s: jitter_mm_per_s,
                spot_range_m: 0,
            },
            route: route
                .iter()
                .map(|&(name, x_m, y_m)| WaypointSpec {
                    name: name.into(),
                    x_m,
                    y_m,
                })
                .collect(),
            position_report_interval_s: 5,
            enemies: Vec::new(),
            intel: Vec::new(),
            radio_delay_s: DelaySpec::default(),
        }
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
        m.squad.spot_range_m = 30;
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
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(9));
        assert_eq!(sim.world.squad.pos, Pos::new(1000, 0));
    }

    #[test]
    fn waypoint_and_route_complete_are_reported_with_tick() {
        let mut sim = Simulation::new(&mission(&[("Blue", 1, 0), ("Red", 1, 1)], 0), 1, vec![]);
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
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        let reports = sim.run_until(Tick(100));
        let ticks: Vec<u64> = reports.iter().map(|r| r.tick.0).collect();
        assert_eq!(ticks, vec![50, 100]);
        assert_eq!(reports[0].kind, ReportKind::Position(Pos::new(5100, 0)));
    }

    #[test]
    fn interval_zero_disables_position_reports() {
        let mut m = mission(&[("Blue", 100, 0)], 0);
        m.position_report_interval_s = 0;
        let mut sim = Simulation::new(&m, 1, vec![]);
        assert!(sim.run_until(Tick(200)).is_empty());
    }

    #[test]
    fn halt_stops_and_resume_continues() {
        let commands = vec![at(5, Command::Halt), at(15, Command::Resume)];
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(4));
        assert!(reports.is_empty());
        assert_eq!(sim.world.squad.pos, Pos::new(500, 0));

        let reports = sim.run_until(Tick(14));
        assert_eq!(
            kinds(&reports),
            vec![(5, ReportKind::Acknowledged(CommandKind::Halt))]
        );
        assert_eq!(sim.world.squad.pos, Pos::new(500, 0));

        let reports = sim.run_until(Tick(15));
        assert_eq!(
            kinds(&reports),
            vec![(15, ReportKind::Acknowledged(CommandKind::Resume))]
        );
        assert_eq!(sim.world.squad.pos, Pos::new(600, 0));
    }

    #[test]
    fn resume_without_halt_is_acknowledged_and_changes_nothing() {
        let m = mission(&[("Blue", 10, 0)], 300);
        let mut plain = Simulation::new(&m, 7, vec![]);
        let mut resumed = Simulation::new(&m, 7, vec![at(3, Command::Resume)]);
        let plain_reports = plain.run_until(Tick(200));
        let mut resumed_reports = resumed.run_until(Tick(200));
        assert_eq!(
            resumed_reports.remove(0).kind,
            ReportKind::Acknowledged(CommandKind::Resume)
        );
        assert_eq!(plain_reports, resumed_reports);
        assert_eq!(plain.world, resumed.world);
    }

    #[test]
    fn empty_route_means_no_movement_and_no_route_reports() {
        let mut sim = Simulation::new(&mission(&[], 0), 1, vec![]);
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
        let commands = vec![at(5, Command::SetRoute(vec![]))];
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(30));
        assert_eq!(
            kinds(&reports),
            vec![(5, ReportKind::Acknowledged(CommandKind::SetRoute))]
        );
        assert_eq!(sim.world.squad.pos, Pos::new(500, 0));
    }

    #[test]
    fn halt_after_route_end_is_acknowledged_and_nothing_moves() {
        let commands = vec![at(20, Command::Halt)];
        let mut sim = Simulation::new(&mission(&[("Blue", 1, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(30));
        assert_eq!(
            kinds(&reports),
            vec![
                (9, reached("Blue", 1000, 0)),
                (9, ReportKind::RouteComplete),
                (20, ReportKind::Acknowledged(CommandKind::Halt)),
            ]
        );
        assert_eq!(sim.world.squad.pos, Pos::new(1000, 0));
    }

    #[test]
    fn new_route_after_route_end_starts_moving_again() {
        let route = vec![Waypoint {
            name: "Green".into(),
            pos: Pos::new(1000, 1000),
        }];
        let commands = vec![at(20, Command::SetRoute(route))];
        let mut sim = Simulation::new(&mission(&[("Blue", 1, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(40));
        assert_eq!(
            kinds(&reports)[2..],
            [
                (20, ReportKind::Acknowledged(CommandKind::SetRoute)),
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
        let commands = vec![at(0, Command::Halt), at(1, Command::SetRoute(route))];
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        sim.run_until(Tick(30));
        assert_eq!(sim.world.squad.pos, Pos::new(0, 0));
        assert_eq!(
            sim.world.squad.target().map(|w| w.name.as_str()),
            Some("Green")
        );
    }

    #[test]
    fn commands_run_in_tick_order_and_keep_order_within_a_tick() {
        // Given out of order; Halt then Resume in the same tick leaves the squad moving.
        let commands = vec![
            at(5, Command::Resume),
            at(2, Command::Halt),
            at(5, Command::Halt),
            at(5, Command::Resume),
        ];
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, commands);
        let reports = sim.run_until(Tick(5));
        assert_eq!(
            kinds(&reports),
            vec![
                (2, ReportKind::Acknowledged(CommandKind::Halt)),
                (5, ReportKind::Acknowledged(CommandKind::Resume)),
                (5, ReportKind::Acknowledged(CommandKind::Halt)),
                (5, ReportKind::Acknowledged(CommandKind::Resume)),
            ]
        );
        assert_eq!(sim.world.squad.pos, Pos::new(300, 0));
        assert_eq!(sim.pending_commands(), 0);
    }

    #[test]
    fn jitter_stays_within_bounds_and_varies() {
        // 1000 mm/s ± 300 mm/s -> 70..=130 mm per tick.
        let mut sim = Simulation::new(&mission(&[("Blue", 1000, 0)], 300), 99, vec![]);
        let mut steps = Vec::new();
        for _ in 0..500 {
            let before = sim.world.squad.pos.x;
            sim.step();
            steps.push(sim.world.squad.pos.x - before);
        }
        assert!(steps.iter().all(|s| (70..=130).contains(s)));
        assert!(steps.iter().any(|&s| s != steps[0]));
    }

    #[test]
    fn picture_knows_only_what_was_reported() {
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(40));
        assert_eq!(sim.picture().last_position(), None);

        sim.run_until(Tick(53));
        assert_eq!(
            sim.picture().last_position(),
            Some((Tick(50), Pos::new(5100, 0)))
        );
        assert_ne!(sim.world.squad.pos, Pos::new(5100, 0));
        assert_eq!(sim.picture().radio_log().len(), 1);
    }

    #[test]
    fn picture_tracks_waypoints_and_route_state() {
        let route = vec![Waypoint {
            name: "Green".into(),
            pos: Pos::new(0, 0),
        }];
        let commands = vec![at(25, Command::SetRoute(route))];
        let mut sim = Simulation::new(&mission(&[("Blue", 1, 0), ("Red", 2, 0)], 0), 1, commands);
        sim.run_until(Tick(20));
        assert_eq!(sim.picture().reached(), ["Blue", "Red"]);
        assert!(sim.picture().route_complete());

        sim.run_until(Tick(25));
        assert!(
            !sim.picture().route_complete(),
            "a new route resets the flag"
        );
    }

    #[test]
    fn issued_command_runs_at_the_next_step_and_is_logged() {
        let mut sim = Simulation::new(&mission(&[("Blue", 100, 0)], 0), 1, vec![]);
        sim.run_until(Tick(9));
        sim.issue(Command::Halt);
        assert_eq!(sim.pending_commands(), 1);
        let reports = sim.step();
        assert_eq!(
            kinds(&reports),
            [(10, ReportKind::Acknowledged(CommandKind::Halt))]
        );
        assert_eq!(sim.command_log(), [at(10, Command::Halt)]);
        assert_eq!(sim.picture().ordered_route()[0].name, "Blue");
    }

    #[test]
    fn issued_command_runs_after_commands_scheduled_for_the_same_tick() {
        let mut sim = Simulation::new(
            &mission(&[("Blue", 100, 0)], 0),
            1,
            vec![at(5, Command::Halt), at(8, Command::Halt)],
        );
        sim.run_until(Tick(4));
        sim.issue(Command::Resume);
        sim.step();
        assert_eq!(
            sim.command_log(),
            [at(5, Command::Halt), at(5, Command::Resume)]
        );
        assert_eq!(sim.pending_commands(), 1);
    }

    #[test]
    fn enemy_is_reported_when_it_comes_into_sight_and_gets_clearer() {
        // Enemy at 100 m. Squad starts at 0 and moves 0.1 m per tick, range 30 m:
        // in sight from 70 m (tick 699), probable from 80 m, confirmed from 90 m.
        let mut sim = Simulation::new(&scouting_mission(vec![enemy("E", 100, 0, &[])]), 1, vec![]);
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
        let mut sim = Simulation::new(&scouting_mission(vec![enemy("E", 100, 0, &[])]), 9, vec![]);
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
        m.route.clear();
        let mut sim = Simulation::new(&m, 1, vec![]);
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
        let mut sim = Simulation::new(&m, 1, vec![]);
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
        let mut sim = Simulation::new(&delayed(3, 3), 1, vec![]);
        assert!(
            sim.run_until(Tick(79)).is_empty(),
            "position of tick 50 still on its way"
        );
        assert_eq!(sim.picture().last_position(), None);
        assert_eq!(sim.reports_in_flight(), 1);
        let reports = sim.run_until(Tick(80));
        assert_eq!(reports.len(), 1);
        assert_eq!((reports[0].tick, reports[0].received), (Tick(50), Tick(80)));
        assert_eq!(
            sim.picture().last_position(),
            Some((Tick(50), Pos::new(5100, 0))),
            "the picture shows when it was seen, not when it arrived"
        );
    }

    #[test]
    fn delayed_reports_keep_their_order_and_stay_in_range() {
        let commands = (0..40).map(|i| at(i * 3, Command::Resume)).collect();
        let mut sim = Simulation::new(&delayed(2, 8), 5, commands);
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
        let mut sim = Simulation::new(&delayed(5, 5), 1, vec![at(2, Command::Halt)]);
        sim.run_until(Tick(10));
        assert_eq!(sim.world.squad.pos, Pos::new(200, 0), "halted at tick 2");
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
        busy.route = plain.route.clone();
        busy.squad.speed_jitter_mm_per_s = 300;
        busy.radio_delay_s = DelaySpec { min: 2, max: 8 };
        let mut a = Simulation::new(&plain, 42, vec![]);
        let mut b = Simulation::new(&busy, 42, vec![]);
        for _ in 0..2500 {
            a.step();
            b.step();
            assert_eq!(a.world.squad.pos, b.world.squad.pos);
        }
    }
}
