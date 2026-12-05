//! The fixed-tick simulation loop.

use std::collections::VecDeque;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::SeedableRng;

use crate::command::{Command, ScheduledCommand};
use crate::geom::Tick;
use crate::mission::Mission;
use crate::picture::{Briefing, PlayerPicture};
use crate::report::{Report, ReportKind};
use crate::world::{MoveEvent, WorldState};

/// One running mission. Same mission, seed and commands always give the same reports.
#[derive(Debug, Clone)]
pub struct Simulation {
    tick: Tick,
    world: WorldState,
    picture: PlayerPicture,
    rng: ChaCha8Rng,
    pending: VecDeque<ScheduledCommand>,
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
            rng: ChaCha8Rng::seed_from_u64(seed),
            pending: commands.into(),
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

    /// Simulates one tick: commands first, then movement, then the position report.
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

        let interval = self.report_interval.0;
        if interval > 0 && now.0 > 0 && now.0 % interval == 0 {
            reports.push(ReportKind::Position(squad.pos));
        }

        let reports: Vec<Report> = reports
            .into_iter()
            .map(|kind| Report { tick: now, kind })
            .collect();
        for report in &reports {
            self.picture.apply(report);
        }
        self.tick = now.next();
        reports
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
    use crate::mission::{Point, SquadSpec, WaypointSpec};

    /// 1 m/s = 100 mm per tick, no jitter, position report every 5 s.
    fn mission(route: &[(&str, i64, i64)], jitter_mm_per_s: i64) -> Mission {
        Mission {
            name: "test".into(),
            squad: SquadSpec {
                callsign: "Eagle".into(),
                start: Point { x_m: 0, y_m: 0 },
                speed_mm_per_s: 1000,
                speed_jitter_mm_per_s: jitter_mm_per_s,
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
        }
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
}
