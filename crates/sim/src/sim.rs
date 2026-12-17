//! The fixed-tick simulation loop.

use std::collections::{HashSet, VecDeque};

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};

use crate::command::{Command, ScheduledCommand};
use crate::debrief::{Debrief, FailReason, Outcome};
use crate::geom::{Pos, Tick};
use crate::history::{History, MarkerKind, StressCurve, Unscrambled};
use crate::mission::{Mission, RadioSpec};
use crate::picture::{Briefing, ChannelView, PlayerPicture, UnitKind};
use crate::plan::Plan;
use crate::radio::{Call, Channel, Reception, Speaker, UnitCall};
use crate::replay::Replay;
use crate::report::{Gap, Report, ReportKind, SubdueFailure};
use crate::world::{Objective, Outbox, STRESS_MAX, WorldState};

/// One random stream per purpose, all from the same seed. Adding a new kind of
/// randomness never shifts the numbers an existing one draws.
const STREAM_MARCH: u64 = 0;
const STREAM_RADIO: u64 = 1;
const STREAM_SPOTTING: u64 = 2;
const STREAM_GARBLE: u64 = 3;
const STREAM_COMBAT: u64 = 4;
const STREAM_SWAY: u64 = 5;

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
    seed: u64,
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
    /// Interference on the channel.
    garble_rng: ChaCha8Rng,
    /// How each combat round goes (M10).
    combat_rng: ChaCha8Rng,
    /// How squads weave off the straight line.
    sway_rng: ChaCha8Rng,
    pending: VecDeque<ScheduledCommand>,
    /// Per unit: reports sent but not yet on the channel (or, without a
    /// channel, not yet received), in order. `received` holds the tick they are ready.
    in_flight: Vec<VecDeque<Report>>,
    /// Shortest and longest radio delay.
    radio_delay: (Tick, Tick),
    /// The shared channel. `None`: the mission has no radio model.
    channel: Option<Channel>,
    radio: Option<RadioSpec>,
    /// Number of Control's next call.
    next_call: u32,
    /// Every executed command with the tick it ran at. Replaying it gives the same run.
    command_log: Vec<ScheduledCommand>,
    report_interval: Tick,
    outcome: Option<Outcome>,
    debrief: Option<Debrief>,
    history: History,
    contacts_marked: HashSet<u32>,
}

impl Simulation {
    /// The plan is used as given. Check it with `Plan::validate` first. A mission
    /// with variants is first set up for the seed (`Mission::for_seed`).
    pub fn new(
        mission: &Mission,
        seed: u64,
        plan: &Plan,
        mut commands: Vec<ScheduledCommand>,
    ) -> Self {
        let mission = mission.for_seed(seed);
        // Stable sort: commands for the same tick keep their order.
        commands.sort_by_key(|c| c.at);
        let world = WorldState::new(&mission, plan);
        let history = History {
            stress: world
                .squads()
                .map(|u| StressCurve {
                    callsign: u.callsign.clone(),
                    samples: Vec::new(),
                })
                .collect(),
            ..History::default()
        };
        Self {
            tick: Tick(0),
            seed,
            plan: plan.clone(),
            in_flight: vec![VecDeque::new(); world.units.len()],
            world,
            picture: PlayerPicture::new(Briefing::new(&mission, plan), plan),
            rng: rng(seed, STREAM_MARCH),
            radio_rng: rng(seed, STREAM_RADIO),
            spot_rng: rng(seed, STREAM_SPOTTING),
            garble_rng: rng(seed, STREAM_GARBLE),
            combat_rng: rng(seed, STREAM_COMBAT),
            sway_rng: rng(seed, STREAM_SWAY),
            pending: commands.into(),
            radio_delay: mission.radio_delay(),
            channel: mission.radio.as_ref().map(|_| Channel::default()),
            radio: mission.radio.clone(),
            next_call: 0,
            command_log: Vec::new(),
            report_interval: mission.position_report_interval(),
            outcome: None,
            debrief: None,
            history,
            contacts_marked: HashSet::new(),
            mission,
        }
    }

    /// The tick that the next call to `step` will simulate.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The mission as played (with the variant the seed picked).
    pub fn mission(&self) -> &Mission {
        &self.mission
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

    /// The run again, to look at any moment of it with the truth. Only once the
    /// mission is over (rule 1).
    pub fn replay(&self) -> Option<Replay> {
        self.outcome?;
        Some(Replay::record(
            &self.mission,
            self.seed,
            &self.plan,
            self.command_log.clone(),
        ))
    }

    pub(crate) fn world(&self) -> &WorldState {
        &self.world
    }

    /// Simulates one tick: commands first, then movement, sightings, the enemy's
    /// reaction, securing, stress and position reports. Reports wait for the radio
    /// delay, then for the channel (if the mission has one). Returns the reports
    /// that reached Control during this tick. Does nothing once the mission is over.
    pub fn step(&mut self) -> Vec<Report> {
        if self.outcome.is_some() {
            return Vec::new();
        }
        let now = self.tick;
        let mut out = Outbox::new();
        let mut received = Vec::new();

        while self.pending.front().is_some_and(|c| c.at <= now) {
            let Some(scheduled) = self.pending.pop_front() else {
                break;
            };
            self.command_log
                .push(ScheduledCommand::new(now, scheduled.command.clone()));
            out.extend(self.give(now, scheduled.command));
        }

        out.extend(self.world.advance_units(&mut self.rng, &mut self.sway_rng));
        self.world.advance_enemies(now);
        out.extend(
            self.world
                .spot(now, self.report_interval, &mut self.spot_rng),
        );
        let alarm_before = self.world.alarm.is_some();
        out.extend(self.world.detect(now));
        out.extend(self.world.resolve_securing(now));
        out.extend(self.world.resolve_subdue(now, &mut self.rng));
        out.extend(self.world.resolve_combat(now, &mut self.combat_rng));
        if !alarm_before && self.world.alarm.is_some() {
            self.history.mark(now, MarkerKind::Alarm, None);
        }
        out.extend(self.world.update_stress(now));

        let interval = self.report_interval.0;
        if interval > 0 && now.0 > 0 && now.0.is_multiple_of(interval) {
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
        for unit in 0..self.in_flight.len() {
            while self.in_flight[unit]
                .front()
                .is_some_and(|r| r.received <= now)
            {
                let Some(report) = self.in_flight[unit].pop_front() else {
                    break;
                };
                let direct = self.channel.is_none() || !self.world.units[unit].delayed;
                if direct {
                    self.deliver(now, report, Vec::new(), &mut received);
                } else if let Some(channel) = &mut self.channel {
                    channel.push(Call::Unit(UnitCall {
                        unit,
                        tick: report.tick,
                        kind: report.kind,
                        tone: report.tone,
                    }));
                }
            }
        }
        self.run_channel(now, &mut received);

        if now.0.is_multiple_of(StressCurve::EVERY.0) {
            for (curve, unit) in self.history.stress.iter_mut().zip(self.world.squads()) {
                let points = u64::from(unit.stress) * 100 / u64::from(STRESS_MAX);
                curve.samples.push(points as u8);
            }
        }
        self.tick = now.next();
        self.picture.update_estimates(self.tick);
        self.check_end();
        received
    }

    /// Control gives a command: it goes on the channel, or (without one, or to
    /// the drone's data link) straight to the units.
    fn give(&mut self, now: Tick, command: Command) -> Outbox {
        let mut out = Outbox::new();
        if let Command::Withdraw { call } = command {
            if self.channel.as_mut().is_some_and(|c| c.withdraw(call)) {
                self.picture.note_withdrawn(now, call);
            }
            return out;
        }
        let call = self.next_call;
        self.next_call += 1;
        self.picture.note_order(now, call, &command);
        if let Command::Codeword { word } = command {
            self.history
                .mark(now, MarkerKind::Codeword, Some(&format!("{word:?}")));
        }
        let to_drone = match &command {
            Command::Order { to, .. } => self
                .world
                .unit_index(to)
                .is_some_and(|i| !self.world.units[i].delayed),
            _ => false,
        };
        match &mut self.channel {
            Some(channel) if !to_drone => channel.push(Call::Control { call, command }),
            _ => {
                self.picture.note_sent(now, call);
                let reception = vec![Reception::Clear; self.world.units.len()];
                let reception = match &command {
                    Command::Order { to, .. } => {
                        let lost = self.channel.is_some()
                            && self
                                .world
                                .unit_index(to)
                                .is_some_and(|i| self.world.in_dead_zone(self.world.units[i].pos));
                        if lost {
                            vec![Reception::Lost; self.world.units.len()]
                        } else {
                            reception
                        }
                    }
                    _ => reception,
                };
                out.extend(self.hear(now, &command, &reception));
            }
        }
        out
    }

    /// The units act on a call from Control, each as far as they understood it.
    fn hear(&mut self, now: Tick, command: &Command, reception: &[Reception]) -> Outbox {
        let mut out = Outbox::new();
        match command {
            Command::Order { to, action, on } => {
                // An order to nobody is logged but goes unanswered.
                if let Some(i) = self.world.unit_index(to) {
                    match &reception[i] {
                        Reception::Clear => {
                            let reports = self.world.order(now, i, action.clone(), *on);
                            out.extend(reports.into_iter().map(|r| (i, r)));
                        }
                        Reception::Garbled(_) => {
                            if self.world.units[i].kind != UnitKind::Post {
                                out.push((i, self.world.say_again(i)));
                            }
                        }
                        Reception::Lost => {}
                    }
                }
            }
            Command::Codeword { word } => {
                for (i, rec) in reception.iter().enumerate() {
                    match rec {
                        Reception::Clear => {
                            let reports = self.world.codeword_for(now, i, *word);
                            out.extend(reports.into_iter().map(|r| (i, r)));
                        }
                        Reception::Garbled(_) => {
                            if self.world.units[i].kind == UnitKind::Squad {
                                out.push((i, self.world.say_again(i)));
                            }
                        }
                        Reception::Lost => {}
                    }
                }
            }
            Command::Withdraw { .. } => {}
        }
        out
    }

    /// One tick of the channel: the call that ends reaches its listeners, the
    /// next one goes on air.
    fn run_channel(&mut self, now: Tick, received: &mut Vec<Report>) {
        let (Some(channel), Some(radio)) = (&mut self.channel, &self.radio) else {
            return;
        };
        let world = &self.world;
        let rng = &mut self.garble_rng;
        let ended = channel.tick(now, |call| listen(world, radio, rng, call));
        let view = ChannelView {
            on_air: channel.on_air().map(|air| match &air.call {
                Call::Control { .. } => (Speaker::Control, air.ends),
                Call::Unit(u) => match air.reception.first() {
                    Some(Reception::Lost) | None => (Speaker::Static, air.ends),
                    _ => (
                        Speaker::Unit(world.units[u.unit].callsign.clone()),
                        air.ends,
                    ),
                },
            }),
            outbox: channel.waiting_control_calls().collect(),
        };
        self.picture.set_channel(view);
        let Some(air) = ended else {
            return;
        };
        match air.call {
            Call::Control { call, command } => {
                self.picture.note_sent(now, call);
                let reports = self.hear(now, &command, &air.reception);
                for (unit, kind) in reports {
                    self.send(now, unit, kind);
                }
            }
            Call::Unit(u) => {
                let callsign = self.world.units[u.unit].callsign.clone();
                let report = Report {
                    from: callsign.clone(),
                    tick: u.tick,
                    received: now,
                    kind: u.kind,
                    tone: u.tone,
                    gaps: Vec::new(),
                };
                match air.reception.into_iter().next() {
                    Some(Reception::Lost) | None => {
                        self.history.lost_calls += 1;
                        self.history.mark(now, MarkerKind::Lost, Some(&callsign));
                    }
                    Some(Reception::Clear) => self.deliver(now, report, Vec::new(), received),
                    Some(Reception::Garbled(gaps)) => {
                        self.history.garbled_calls += 1;
                        self.history.mark(now, MarkerKind::Garbled, Some(&callsign));
                        self.history.unscrambled.push(Unscrambled {
                            entry: self.picture.radio_log().len(),
                            kind: report.kind.clone(),
                        });
                        self.deliver(now, report, gaps, received);
                    }
                }
            }
        }
    }

    /// A report reaches Control, minus what interference took out of it.
    fn deliver(&mut self, now: Tick, mut report: Report, gaps: Vec<Gap>, out: &mut Vec<Report>) {
        for &gap in &gaps {
            report.kind.blank(gap);
        }
        report.gaps = gaps;
        report.received = report.received.max(now);
        if self.channel.is_some() {
            report.received = now;
        }
        self.picture.apply(&report);
        out.push(report);
    }

    /// Puts a report on its way. A unit's reports keep their order: none overtakes
    /// the one before it. The drone's data link has no delay, and in a dead zone
    /// nothing gets out of it.
    fn send(&mut self, now: Tick, unit: usize, kind: ReportKind) {
        let callsign = self.world.units[unit].callsign.clone();
        let marker = match &kind {
            ReportKind::Contact { contact, .. } if self.contacts_marked.insert(*contact) => {
                Some(MarkerKind::Contact)
            }
            ReportKind::Compromised => Some(MarkerKind::Compromised),
            ReportKind::TakingCover { .. } => Some(MarkerKind::TakingCover),
            ReportKind::ObjectiveSecured { .. } => Some(MarkerKind::Secured),
            ReportKind::ObjectiveNotFound { .. } => Some(MarkerKind::NotFound),
            ReportKind::Subdued { .. } => Some(MarkerKind::Subdued),
            ReportKind::SubdueFailed {
                reason: SubdueFailure::Loud,
                ..
            } => Some(MarkerKind::SubdueLoud),
            _ => None,
        };
        if let Some(marker) = marker {
            self.history.mark(now, marker, Some(&callsign));
        }
        let delayed = self.world.units[unit].delayed;
        if !delayed && self.channel.is_some() && self.world.in_dead_zone(self.world.units[unit].pos)
        {
            self.history.lost_calls += 1;
            self.history.mark(now, MarkerKind::Lost, Some(&callsign));
            return;
        }
        let (min, max) = if delayed {
            self.radio_delay
        } else {
            (Tick(0), Tick(0))
        };
        let delay = if max > min {
            min.0 + self.radio_rng.next_u64() % (max.0 - min.0 + 1)
        } else {
            min.0
        };
        let tone = self.world.tone(unit);
        let queue = &mut self.in_flight[unit];
        let earliest = queue.back().map_or(Tick(0), |r| r.received);
        queue.push_back(Report {
            from: callsign,
            tick: now,
            received: Tick(now.0 + delay).max(earliest),
            kind,
            tone,
            gaps: Vec::new(),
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
        } else if let Some(outcome) = world.battle_outcome(elapsed, limit) {
            outcome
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
            self.history.clone(),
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

/// What the listeners make of a call, decided as it goes on air. A unit's call:
/// one entry, for Control. Control's call: one entry per unit.
fn listen(
    world: &WorldState,
    radio: &RadioSpec,
    rng: &mut ChaCha8Rng,
    call: &Call,
) -> Vec<Reception> {
    match call {
        Call::Unit(u) => {
            let unit = &world.units[u.unit];
            let stress = u64::from(unit.stress) * u64::from(radio.stress_garble_pct) * 10
                / u64::from(STRESS_MAX);
            vec![receive(
                world,
                radio,
                rng,
                unit.pos,
                stress,
                u.kind.gap_candidates(),
            )]
        }
        Call::Control { .. } => world
            .units
            .iter()
            .map(|unit| receive(world, radio, rng, unit.pos, 0, &[]))
            .collect(),
    }
}

/// Interference for one listener: a quarter of the garbled calls are lost
/// entirely. Chances in permille: base, plus distance to Control's antenna up to
/// the radio's range, plus the sender's stress (`stress_permille`).
fn receive(
    world: &WorldState,
    radio: &RadioSpec,
    rng: &mut ChaCha8Rng,
    pos: Pos,
    stress_permille: u64,
    candidates: &[Gap],
) -> Reception {
    if world.in_dead_zone(pos) {
        return Reception::Lost;
    }
    let range = radio.range_m.max(1) * 1000;
    let distance = radio.control.to_pos().distance_to(pos).min(range);
    let chance = u64::from(radio.base_garble_pct) * 10
        + u64::from(radio.range_garble_pct) * 10 * distance as u64 / range as u64
        + stress_permille;
    let roll = rng.next_u64() % 1000;
    if roll < chance / 4 {
        Reception::Lost
    } else if roll < chance {
        if candidates.is_empty() {
            return Reception::Garbled(vec![Gap::All]);
        }
        let n = (1 + rng.next_u64() % 2).min(candidates.len() as u64) as usize;
        let start = (rng.next_u64() % candidates.len() as u64) as usize;
        let gaps = (0..n)
            .map(|k| candidates[(start + k) % candidates.len()])
            .collect();
        Reception::Garbled(gaps)
    } else {
        Reception::Clear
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

    /// A 300 m straight march east with weaving squads.
    fn weaving(seed: u64) -> (Vec<Pos>, Vec<Pos>, Tick) {
        let mut m = mission(&[("A", 300, 0)], 0);
        m.squad_sway_pct = 70;
        let mut sim = sim_of(&m, seed, Vec::new());
        let (mut truth, mut guess) = (Vec::new(), Vec::new());
        while sim.world.units[0].next == 0 && sim.tick() < Tick(6000) {
            sim.step();
            truth.push(sim.world.units[0].pos);
            guess.push(sim.picture().units()[0].estimate.pos);
        }
        (truth, guess, sim.tick())
    }

    #[test]
    fn the_estimate_circle_covers_a_weaving_squad() {
        for seed in 0..10 {
            let mut m = mission(&[("A", 300, 0)], 0);
            m.squad_sway_pct = 70;
            let mut sim = sim_of(&m, seed, Vec::new());
            let mut misses = 0;
            for _ in 0..3000 {
                sim.step();
                let truth = sim.world.units[0].pos;
                let est = sim.picture().units()[0].estimate;
                // A step of slack: the estimate moves at whole ticks.
                if truth.distance_to(est.pos) > est.radius + 1_000 {
                    misses += 1;
                }
            }
            assert!(
                misses * 10 <= 3000,
                "seed {seed}: outside the circle {misses} of 3000 ticks"
            );
        }
    }

    #[test]
    fn weaving_squads_leave_the_line_but_still_arrive() {
        let straight = {
            let mut sim = sim_of(&mission(&[("A", 300, 0)], 0), 1, Vec::new());
            while sim.world.units[0].next == 0 {
                sim.step();
            }
            sim.tick()
        };
        let mut widest = 0;
        for seed in 0..10 {
            let (truth, _, arrived) = weaving(seed);
            assert_eq!(truth.last(), Some(&Pos::from_metres(300, 0)), "seed {seed}");
            let off = truth.iter().map(|p| p.y.abs()).max().unwrap();
            assert!(off > 2_000, "seed {seed}: only {off} mm off the line");
            // Never more than 35° off the line to the waypoint (tan 35° = 0.7).
            let goal = Pos::from_metres(300, 0);
            for w in truth.windows(2) {
                let (mx, my) = (w[1].x - w[0].x, w[1].y - w[0].y);
                let (gx, gy) = (goal.x - w[0].x, goal.y - w[0].y);
                let along = mx * gx + my * gy;
                let across = (mx * gy - my * gx).abs();
                assert!(along > 0, "seed {seed}: walks away {w:?}");
                assert!(across * 100 <= along * 71, "seed {seed}: too steep {w:?}");
            }
            // Progress along the route stays close to a straight march (+15 %).
            assert!(
                arrived.0 <= straight.0 * 115 / 100,
                "seed {seed}: {arrived:?} vs {straight:?}"
            );
            widest = widest.max(off);
        }
        assert!(
            widest < 40_000,
            "drift stays in sight of the line: {widest}"
        );
        // Same seed, same path (rule 2); another seed, another path.
        assert_eq!(weaving(3).0, weaving(3).0);
        assert_ne!(weaving(3).0, weaving(4).0);
    }

    #[test]
    fn weaving_is_off_by_default() {
        let mut sim = sim_of(&mission(&[("A", 300, 0)], 0), 1, Vec::new());
        sim.run_until(Tick(200));
        assert_eq!(sim.world.units[0].pos.y, 0);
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
            delay_s: 0,
            assault: false,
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
    fn a_squad_is_noticed_at_its_signature_share_of_the_range() {
        let mut m = op_mission();
        m.enemies = vec![enemy("E", 20, 0, &[])];
        m.squads[0].signature_pct = 50;
        let plan = plan_with_routes(&m, vec![wp("A", 30, 0)], vec![]);
        let mut sim = Simulation::new(&m, 1, &plan, vec![]);
        let reports = sim.run_until(Tick(1000));
        let first = reports.iter().find(|r| r.kind == ReportKind::Compromised);
        // Half of 10 m: noticed 5 m away, 15 m after 150 ticks of 100 mm.
        assert_eq!(first.map(|r| r.tick.0), Some(149));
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
    fn securing_again_with_her_in_hand_reports_her_secured_again() {
        let m = op_mission();
        let plan = plan_with_routes(&m, vec![wp("Barn", 50, 40)], vec![]);
        let secure = || order("Eagle", Action::Secure("Barn".into()));
        let mut sim = Simulation::new(&m, 1, &plan, vec![at(700, secure()), at(800, secure())]);
        let reports = sim.run_until(Tick(900));
        let secured = ReportKind::ObjectiveSecured {
            building: "Barn".into(),
        };
        assert_eq!(reports.iter().filter(|r| r.kind == secured).count(), 2);
        assert!(
            !reports
                .iter()
                .any(|r| matches!(r.kind, ReportKind::ObjectiveNotFound { .. }))
        );
        assert_eq!(sim.world.alarm, None);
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

/// M5: channel, interference, stress, trust, search.
#[cfg(test)]
mod m5_tests {
    use super::*;
    use crate::command::{Action, ActionKind, Codeword, CodewordOrder};
    use crate::geom::Waypoint;
    use crate::history::MarkerKind;
    use crate::picture::{OrderState, RadioEntry};
    use crate::report::Tone;
    use crate::world::Search;

    /// Eagle and Viper walk east at 1 m/s, side by side (Viper 50 m north). One
    /// radio channel without interference unless `garble_pct` is set. Optional
    /// dead zone, enemies and stress model as JSON snippets.
    fn mission(garble_pct: u32, dead_zone: &str, enemies: &str, stress: bool) -> Mission {
        let stress = if stress {
            r#""stress": { "new_contact": 15, "near_per_s": 1, "near_m": 40, "alarm": 25,
                "cut_off_per_10s": 5, "cut_off_after_s": 60, "say_again": 5,
                "spotted_again": 15, "calm_per_10s": 1 },"#
        } else {
            ""
        };
        Mission::from_json(&format!(
            r#"{{ "name": "m5", "position_report_interval_s": 0, {stress}
                 "squads": [
                   {{ "callsign": "Eagle", "start": {{ "x_m": 0, "y_m": 0 }},
                      "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0, "spot_range_m": 50,
                      "stress_factor_pct": 70,
                      "route": [ {{ "name": "East", "x_m": 1000, "y_m": 0 }} ] }},
                   {{ "callsign": "Viper", "start": {{ "x_m": 0, "y_m": 50 }},
                      "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0, "spot_range_m": 50,
                      "stress_factor_pct": 130,
                      "route": [ {{ "name": "East2", "x_m": 1000, "y_m": 50 }} ] }} ],
                 "enemies": [ {enemies} ],
                 "radio": {{ "control": {{ "x_m": 0, "y_m": 0 }}, "base_garble_pct": {garble_pct},
                    "range_garble_pct": 0, "range_m": 1000, "stress_garble_pct": 0,
                    "dead_zones": [ {dead_zone} ] }} }}"#
        ))
        .unwrap()
    }

    fn plain() -> Mission {
        mission(0, "", "", false)
    }

    fn sim_with(m: &Mission, commands: Vec<ScheduledCommand>) -> Simulation {
        Simulation::new(m, 1, &Plan::suggested(m), commands)
    }

    fn run(sim: &mut Simulation, ticks: u64) -> Vec<Report> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            out.extend(sim.step());
        }
        out
    }

    fn halt(to: &str) -> Command {
        Command::order(to, Action::Halt)
    }

    #[test]
    fn an_order_acts_only_once_it_is_on_air_for_its_airtime() {
        let m = plain();
        let mut sim = sim_with(&m, vec![ScheduledCommand::new(Tick(0), halt("Eagle"))]);
        run(&mut sim, 40); // 4 s of airtime from tick 0
        assert!(!sim.world.units[0].halted, "still on air");
        run(&mut sim, 1);
        assert!(sim.world.units[0].halted);
    }

    #[test]
    fn an_order_is_acknowledged_exactly_once() {
        let m = plain();
        let mut sim = sim_with(&m, vec![ScheduledCommand::new(Tick(0), halt("Eagle"))]);
        let acks = run(&mut sim, 600)
            .into_iter()
            .filter(|r| matches!(r.kind, ReportKind::Acknowledged { .. }))
            .count();
        assert_eq!(acks, 1);
        let order = sim
            .picture()
            .unit("Eagle")
            .unwrap()
            .last_order
            .clone()
            .unwrap();
        assert_eq!(order.state, OrderState::Acknowledged);
    }

    #[test]
    fn control_waits_for_a_busy_channel_and_can_withdraw() {
        let m = plain();
        let commands = vec![
            ScheduledCommand::new(Tick(0), halt("Eagle")),
            ScheduledCommand::new(Tick(0), halt("Viper")),
            ScheduledCommand::new(Tick(5), Command::Withdraw { call: 1 }),
        ];
        let mut sim = sim_with(&m, commands);
        run(&mut sim, 3);
        assert_eq!(
            sim.picture().channel().outbox,
            vec![1],
            "Viper's call waits"
        );
        assert_eq!(
            sim.picture()
                .channel()
                .on_air
                .as_ref()
                .map(|(s, _)| s.clone()),
            Some(Speaker::Control)
        );
        run(&mut sim, 300);
        assert!(sim.world.units[0].halted);
        assert!(!sim.world.units[1].halted, "withdrawn before it went out");
        let viper = sim.picture().unit("Viper").unwrap();
        assert_eq!(
            viper.last_order.as_ref().unwrap().state,
            OrderState::Withdrawn
        );
    }

    #[test]
    fn a_dead_zone_swallows_everything_both_ways() {
        // Eagle starts inside the dead zone.
        let m = mission(
            0,
            r#"{ "name": "Hollow", "x_m": 0, "y_m": 0, "radius_m": 20 }"#,
            "",
            false,
        );
        let mut sim = sim_with(&m, vec![ScheduledCommand::new(Tick(0), halt("Eagle"))]);
        let reports = run(&mut sim, 150);
        assert!(!sim.world.units[0].halted, "the order never arrived");
        assert!(reports.iter().all(|r| r.from != "Eagle"));
        // No answer: after 20 s Control counts it as not received.
        let order = sim
            .picture()
            .unit("Eagle")
            .unwrap()
            .last_order
            .clone()
            .unwrap();
        assert_eq!(order.state, OrderState::Sent);
        run(&mut sim, 200);
        let order = sim
            .picture()
            .unit("Eagle")
            .unwrap()
            .last_order
            .clone()
            .unwrap();
        assert_eq!(order.state, OrderState::NoAck);
    }

    #[test]
    fn a_code_word_reaches_each_unit_on_its_own() {
        // Viper sits in the dead zone; Eagle hears the code word, Viper does not.
        let m = mission(
            0,
            r#"{ "name": "Hollow", "x_m": 0, "y_m": 50, "radius_m": 20 }"#,
            "",
            false,
        );
        let mut plan = Plan::suggested(&m);
        for squad in &mut plan.squads {
            squad.on_codeword = vec![CodewordOrder {
                codeword: Codeword::Anchor,
                action: Action::Halt,
            }];
        }
        let anchor = Command::Codeword {
            word: Codeword::Anchor,
        };
        let mut sim = Simulation::new(&m, 1, &plan, vec![ScheduledCommand::new(Tick(0), anchor)]);
        run(&mut sim, 100);
        assert!(sim.world.units[0].halted);
        assert!(!sim.world.units[1].halted);
        assert_eq!(sim.world.units[1].waiting.len(), 1, "still waiting for it");
    }

    #[test]
    fn a_garbled_order_gets_say_again_and_changes_nothing() {
        // 100 % interference: a quarter of the calls are lost, the rest garbled.
        let m = mission(100, "", "", false);
        let commands = (0..20)
            .map(|k| ScheduledCommand::new(Tick(k * 50), halt("Eagle")))
            .collect();
        let mut sim = sim_with(&m, commands);
        run(&mut sim, 1200);
        assert!(!sim.world.units[0].halted);
        let log = sim.picture().radio_log();
        assert!(log.iter().all(|e| !matches!(
            e,
            RadioEntry::Report(Report {
                kind: ReportKind::Acknowledged { .. },
                ..
            })
        )));
        // Say-agains are calls too: they get through garbled or not at all.
        let history = &sim.history;
        assert!(history.garbled_calls + history.lost_calls > 0);
    }

    #[test]
    fn garbled_reports_lose_parts_but_never_carry_wrong_values() {
        // Enemies in sight of both squads, lots of interference.
        let enemies = r#"{ "id": "a", "strength": 3, "start": { "x_m": 30, "y_m": 20 } },
                         { "id": "b", "strength": 2, "start": { "x_m": 60, "y_m": 30 },
                           "patrol": [ { "x_m": 90, "y_m": 30 } ], "speed_mm_per_s": 1000 }"#;
        let mut m = mission(60, "", enemies, false);
        m.position_report_interval_s = 5;
        let mut sim = sim_with(&m, Vec::new());
        run(&mut sim, 2000);
        let log = sim.picture().radio_log();
        let history = &sim.history;
        assert!(!history.unscrambled.is_empty());
        for u in &history.unscrambled {
            let RadioEntry::Report(garbled) = &log[u.entry] else {
                panic!("entry {} is no report", u.entry);
            };
            assert!(!garbled.gaps.is_empty());
            // Fill the gaps of the clear copy the same way: then they must be equal.
            let mut clear = u.kind.clone();
            for &gap in &garbled.gaps {
                clear.blank(gap);
            }
            assert_eq!(clear, garbled.kind);
        }
    }

    #[test]
    fn the_drone_link_skips_the_channel() {
        let mut m = plain();
        m.drone = Some(crate::mission::DroneSpec {
            callsign: "Hawk".into(),
            base: crate::mission::Point { x_m: 0, y_m: 0 },
            speed_mm_per_s: 10_000,
            spot_range_m: 80,
        });
        m.recon.drone_s_per_point = 240;
        let mut plan = Plan::suggested(&m);
        plan.recon.drone_points = 1;
        let fly = Command::order(
            "Hawk",
            Action::SetRoute(vec![Waypoint {
                name: "Over".into(),
                pos: Pos::from_metres(100, 0),
            }]),
        );
        let commands = vec![
            ScheduledCommand::new(Tick(0), halt("Eagle")),
            ScheduledCommand::new(Tick(0), fly),
        ];
        let mut sim = Simulation::new(&m, 1, &plan, commands);
        let reports = run(&mut sim, 2);
        assert!(
            reports
                .iter()
                .any(|r| r.from == "Hawk" && r.kind == ReportKind::DroneLaunched),
            "launched at once although Control is on air for Eagle"
        );
    }

    #[test]
    fn a_report_request_is_answered_with_a_sitrep() {
        let m = plain();
        let ask = Command::order("Eagle", Action::Report);
        let mut sim = sim_with(&m, vec![ScheduledCommand::new(Tick(0), ask)]);
        let reports = run(&mut sim, 200);
        let sitrep = reports
            .iter()
            .find(|r| matches!(r.kind, ReportKind::Sitrep { .. }))
            .expect("a sitrep");
        // Order 4 s + radio delay + answer 5 s: well after it was asked.
        assert!(sitrep.received >= Tick(90));
        let fix = sim.picture().unit("Eagle").unwrap().last_position.unwrap();
        assert_eq!(fix.tick, sitrep.tick);
        let order = sim
            .picture()
            .unit("Eagle")
            .unwrap()
            .last_order
            .clone()
            .unwrap();
        assert_eq!(order.state, OrderState::Acknowledged);
    }

    fn enemy_at(x: i64, y: i64) -> String {
        format!(r#"{{ "id": "e{x}", "strength": 2, "start": {{ "x_m": {x}, "y_m": {y} }} }}"#)
    }

    fn stress_points(sim: &Simulation, unit: usize) -> u32 {
        sim.world.units[unit].stress / 1000
    }

    #[test]
    fn a_new_contact_stresses_by_experience() {
        // One group 47 m from both squads: seen at once, but not "near" (40 m).
        let m = mission(0, "", &enemy_at(40, 25), true);
        let mut plan = Plan::suggested(&m);
        for s in &mut plan.squads {
            s.route.clear();
        }
        let mut sim = Simulation::new(&m, 1, &plan, Vec::new());
        sim.step();
        assert_eq!(stress_points(&sim, 0), 10, "15 x 70 %");
        assert_eq!(stress_points(&sim, 1), 19, "15 x 130 %");
    }

    #[test]
    fn stress_rises_near_the_enemy_and_falls_in_quiet() {
        let m = mission(0, "", &enemy_at(10, 0), true);
        let mut plan = Plan::suggested(&m);
        for s in &mut plan.squads {
            s.route.clear();
        }
        let mut sim = Simulation::new(&m, 1, &plan, Vec::new());
        run(&mut sim, 600);
        // 60 s within 40 m at 1 point/s x 70 %, plus the contact.
        assert!(stress_points(&sim, 0) >= 50, "{}", stress_points(&sim, 0));
        run(&mut sim, 6000);
        assert_eq!(
            sim.world.units[0].stress,
            crate::world::STRESS_MAX,
            "capped at 100"
        );
        assert_eq!(sim.world.tone(0), Tone::Shaken);
        // Away from the enemy (far east) it calms down, 1 point per 10 s.
        sim.world.units[0].pos = Pos::from_metres(900, 0);
        run(&mut sim, 100);
        assert_eq!(stress_points(&sim, 0), 99);
    }

    #[test]
    fn without_a_stress_model_nobody_gets_stressed() {
        let m = mission(0, "", &enemy_at(10, 0), false);
        let mut sim = sim_with(&m, Vec::new());
        run(&mut sim, 600);
        assert!(sim.world.units.iter().all(|u| u.stress == 0));
    }

    #[test]
    fn a_shaken_squad_takes_cover_reports_vaguely_and_moves_on_when_calm() {
        // A group comes into sight at 50 m while Eagle walks east.
        let m = mission(0, "", &enemy_at(100, 0), true);
        let mut sim = sim_with(&m, Vec::new());
        sim.world.units[0].stress = 80_000;
        let mut cover = None;
        for _ in 0..1000 {
            for r in sim.step() {
                if let ReportKind::TakingCover { .. } = r.kind {
                    cover = Some(r);
                }
            }
            if cover.is_some() {
                break;
            }
        }
        let cover = cover.expect("takes cover");
        assert_eq!(cover.tone, Tone::Shaken);
        assert!(sim.world.units[0].halted && sim.world.units[0].pinned);
        let contacts: Vec<&Report> = sim
            .picture()
            .radio_log()
            .iter()
            .filter_map(|e| match e {
                RadioEntry::Report(r) if matches!(r.kind, ReportKind::Contact { .. }) => Some(r),
                _ => None,
            })
            .collect();
        assert!(
            contacts
                .iter()
                .all(|r| matches!(r.kind, ReportKind::Contact { strength: None, .. }))
        );
        // Move the enemy away: Eagle calms down and walks on by itself.
        sim.world.enemies[0].pos = Pos::from_metres(5000, 5000);
        sim.world.units[0].stress = 40_500;
        let reports = run(&mut sim, 100);
        assert!(reports.iter().any(|r| r.kind == ReportKind::MovingOn));
        assert!(!sim.world.units[0].halted && !sim.world.units[0].pinned);
    }

    #[test]
    fn hasty_countermands_cost_trust_until_orders_need_confirming() {
        let m = mission(0, "", "", true);
        let order =
            |k: u64, a: Action| ScheduledCommand::new(Tick(k * 100), Command::order("Eagle", a));
        let commands = vec![
            order(0, Action::Halt),
            order(1, Action::Resume), // countermand: 70
            order(2, Action::Halt),   // countermand: 40
            order(3, Action::Resume), // doubted
            order(4, Action::Resume), // same again: confirmed
        ];
        let mut sim = sim_with(&m, commands);
        let reports = run(&mut sim, 600);
        let kinds: Vec<&ReportKind> = reports.iter().map(|r| &r.kind).collect();
        let confirm = ReportKind::ConfirmOrder {
            action: ActionKind::Resume,
        };
        assert!(kinds.contains(&&confirm), "{kinds:?}");
        assert!(!sim.world.units[0].halted, "confirmed resume carried out");
        assert_eq!(
            sim.world.units[0].trust, 10,
            "third countermand on confirming"
        );
    }

    #[test]
    fn after_an_alarm_the_nearest_patrol_searches_the_spot() {
        // A static group 15 m ahead raises the alarm; a patrol far away comes to search.
        let enemies = r#"{ "id": "post", "strength": 2, "start": { "x_m": 25, "y_m": 0 } },
            { "id": "walker", "strength": 2, "start": { "x_m": 100, "y_m": 100 },
              "patrol": [ { "x_m": 200, "y_m": 100 } ], "speed_mm_per_s": 2000 }"#;
        let mut m = mission(0, "", enemies, true);
        m.enemy_detect_range_m = 20;
        m.alarm_search_s = 120;
        m.alarm_detect_bonus_pct = 50;
        let mut sim = sim_with(&m, Vec::new());
        run(&mut sim, 60);
        assert!(sim.world.alarm.is_some());
        let spot = sim.world.alarm_pos.unwrap();
        assert!(sim.world.enemies[0].search.is_none(), "static groups stay");
        let Some(Search { centre, .. }) = sim.world.enemies[1].search else {
            panic!("the patrol searches");
        };
        assert_eq!(centre, spot);
        // Alarm: +25 x 70 % on top of the contact.
        assert!(stress_points(&sim, 0) >= 27);
        run(&mut sim, 1000);
        let walker = sim.world.enemies[1].pos;
        assert!(
            walker.distance_to(spot) <= 26_000,
            "circles the spot: {walker:?}"
        );
        run(&mut sim, 600);
        assert!(
            sim.world.enemies[1].search.is_none(),
            "gives up after 2 min"
        );
    }

    #[test]
    fn the_history_records_stress_and_markers() {
        let m = mission(0, "", &enemy_at(45, 25), true);
        let mut sim = sim_with(
            &m,
            vec![ScheduledCommand::new(
                Tick(0),
                Command::Codeword {
                    word: Codeword::Anchor,
                },
            )],
        );
        run(&mut sim, 301);
        let h = &sim.history;
        assert_eq!(h.stress.len(), 2);
        assert_eq!(h.stress[0].samples.len(), 4, "one sample every 10 s");
        assert!(h.markers.iter().any(|m| m.kind == MarkerKind::Codeword));
        assert!(h.markers.iter().any(|m| m.kind == MarkerKind::Contact));
    }
}

/// M7: subduing enemy groups.
#[cfg(test)]
mod m7_tests {
    use super::*;
    use crate::command::{Action, ActionKind};
    use crate::debrief::TakedownResult;
    use crate::history::MarkerKind;
    use crate::picture::ReportedStatus;
    use crate::report::SubdueFailure;

    /// Eagle stands at the origin with a route west, a guard group 30 m east.
    /// `subdue` is the mission's JSON entry (empty: no takedowns allowed).
    fn mission(subdue: &str, guard_strength: u32, extra_enemies: &str) -> Mission {
        let subdue = if subdue.is_empty() {
            String::new()
        } else {
            format!(r#""subdue": {subdue},"#)
        };
        Mission::from_json(&format!(
            r#"{{ "name": "m7", "position_report_interval_s": 0, {subdue}
                 "enemy_detect_range_m": 20,
                 "squads": [
                   {{ "callsign": "Eagle", "start": {{ "x_m": 0, "y_m": 0 }},
                      "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0, "spot_range_m": 50,
                      "route": [ {{ "name": "West", "x_m": -300, "y_m": 0 }} ] }} ],
                 "enemies": [
                   {{ "id": "guard", "strength": {guard_strength},
                      "start": {{ "x_m": 30, "y_m": 0 }} }} {extra_enemies} ] }}"#
        ))
        .unwrap()
    }

    /// Takedowns always silent (`chance_pct` 100) or always loud (0).
    fn rules(chance_pct: i64, extra: &str) -> String {
        format!(
            r#"{{ "chance_pct": {chance_pct}, "per_extra_enemy_pct": 0, "quiet_bonus_pct": 0,
                 "approach_s": 5, "detain_s": 10 {extra} }}"#
        )
    }

    fn subdue(contact: u32) -> Vec<ScheduledCommand> {
        vec![ScheduledCommand::new(
            Tick(1),
            Command::order("Eagle", Action::Subdue(contact)),
        )]
    }

    fn sim(m: &Mission, commands: Vec<ScheduledCommand>) -> Simulation {
        Simulation::new(m, 1, &Plan::suggested(m), commands)
    }

    fn run(sim: &mut Simulation, ticks: u64) -> Vec<ReportKind> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            out.extend(sim.step().into_iter().map(|r| r.kind));
        }
        out
    }

    fn failed(contact: u32, reason: SubdueFailure) -> ReportKind {
        ReportKind::SubdueFailed { contact, reason }
    }

    #[test]
    fn without_rules_for_it_a_squad_cannot_subdue() {
        let m = mission("", 1, "");
        let mut s = sim(&m, subdue(1));
        let log = run(&mut s, 10);
        assert!(log.contains(&failed(1, SubdueFailure::NotAllowed)));
        assert!(!s.world.enemies[0].detained);
    }

    #[test]
    fn a_contact_too_far_or_unknown_is_refused_with_its_reason() {
        let m = mission(&rules(100, r#", "range_m": 20"#), 1, "");
        let mut s = sim(&m, subdue(1));
        let log = run(&mut s, 10);
        assert!(
            log.contains(&failed(1, SubdueFailure::TooFar)),
            "30 m > 20 m"
        );
        let mut s = sim(&mission(&rules(100, ""), 1, ""), subdue(7));
        let log = run(&mut s, 10);
        assert!(log.contains(&failed(7, SubdueFailure::NoContact)), "no C7");
        assert!(s.world.takedowns.is_empty());
    }

    #[test]
    fn a_squad_closing_in_follows_a_group_that_walks_away() {
        let mut m = mission(&rules(100, ""), 1, "");
        m.subdue.as_mut().unwrap().approach_s = 15;
        m.enemies[0].patrol = vec![crate::mission::Point { x_m: 300, y_m: 0 }];
        m.enemies[0].speed_mm_per_s = 700;
        let mut s = sim(&m, subdue(1));
        let log = run(&mut s, 400);
        // Standing still, the squad would end up 40 m and more behind it.
        assert!(
            log.iter().any(|k| matches!(k, ReportKind::Subdued { .. })),
            "{log:?}"
        );
    }

    #[test]
    fn a_silent_takedown_detains_the_group_and_binds_the_squad() {
        let m = mission(&rules(100, ""), 1, "");
        let mut s = sim(&m, subdue(1));
        let log = run(&mut s, 50);
        assert!(log.contains(&ReportKind::Acknowledged {
            action: ActionKind::Subdue,
            on: None
        }));
        assert!(!log.iter().any(|k| matches!(k, ReportKind::Subdued { .. })));
        let x = s.world.units[0].pos.x;
        assert!(
            x > 0 && x < 30_000,
            "closes in on the group (now at {x} mm)"
        );
        let log = run(&mut s, 50);
        assert!(log.contains(&ReportKind::Subdued {
            contact: 1,
            detained: 1
        }));
        assert!(s.world.enemies[0].detained);
        assert_eq!(s.world.units[0].pos, Pos::from_metres(30, 0));
        assert_eq!(s.picture().units()[0].status, ReportedStatus::Subduing);
        assert!(s.picture().contacts()[0].detained.is_some());
        let log = run(&mut s, 100);
        assert!(log.contains(&ReportKind::DetaineesSecured { contact: 1 }));
        assert!(
            !log.iter().any(|k| matches!(k, ReportKind::Contact { .. })),
            "a detained group is no contact any more"
        );
        run(&mut s, 20);
        assert!(s.world.units[0].pos.x < 30_000, "moves on west");
        assert_eq!(s.world.alarm, None);
        assert_eq!(s.world.rule_violations, 0);
        assert!(
            s.history
                .markers
                .iter()
                .any(|m| m.kind == MarkerKind::Subdued)
        );
    }

    #[test]
    fn a_new_order_before_the_attempt_calls_it_off() {
        let m = mission(&rules(100, ""), 1, "");
        let mut commands = subdue(1);
        commands.push(ScheduledCommand::new(
            Tick(20),
            Command::order("Eagle", Action::Halt),
        ));
        let mut s = sim(&m, commands);
        let log = run(&mut s, 200);
        assert!(!log.iter().any(|k| matches!(k, ReportKind::Subdued { .. })));
        assert!(!s.world.enemies[0].detained);
    }

    #[test]
    fn a_loud_takedown_raises_the_alarm_and_breaks_silent_only_rules() {
        let m = mission(&rules(0, ""), 2, "");
        let mut s = sim(&m, subdue(1));
        let log = run(&mut s, 100);
        assert!(log.contains(&failed(1, SubdueFailure::Loud)));
        assert!(log.contains(&ReportKind::Compromised));
        assert!(s.world.alarm.is_some());
        assert!(!s.world.enemies[0].detained);
        assert_eq!(s.world.rule_violations, 1);
        assert_eq!(s.world.takedowns[0].result, TakedownResult::Loud);
        assert!(s.world.takedowns[0].violation);
        assert!(
            s.history
                .markers
                .iter()
                .any(|m| m.kind == MarkerKind::SubdueLoud)
        );

        // Loud allowed: no violation.
        let m = mission(&rules(0, r#", "rules": "any""#), 2, "");
        let mut s = sim(&m, subdue(1));
        run(&mut s, 100);
        assert!(s.world.alarm.is_some());
        assert_eq!(s.world.rule_violations, 0);
    }

    #[test]
    fn a_squad_already_spotted_acts_in_self_defence() {
        let m = mission(&rules(0, ""), 2, "");
        let mut s = sim(&m, subdue(1));
        s.world.units[0].compromised = true;
        run(&mut s, 100);
        assert!(s.world.alarm.is_some());
        assert_eq!(s.world.rule_violations, 0);
        assert!(!s.world.takedowns[0].violation);
    }

    #[test]
    fn the_chance_follows_numbers_pace_stress_and_experience() {
        let m = mission(
            r#"{ "chance_pct": 65, "per_extra_enemy_pct": 20, "quiet_bonus_pct": 10,
                 "support_pct": 15, "tense_malus_pct": 15, "shaken_malus_pct": 30 }"#,
            2,
            "",
        );
        let mut s = sim(&m, Vec::new());
        run(&mut s, 1);
        let spec = m.subdue.clone().unwrap();
        let w = &mut s.world;
        assert_eq!(w.subdue_chance(&spec, 0, 0), 45, "two enemies: -20");
        w.units[0].pace = crate::plan::Pace::Quiet;
        assert_eq!(w.subdue_chance(&spec, 0, 0), 55);
        w.units[0].stress_factor = 70;
        assert_eq!(w.subdue_chance(&spec, 0, 0), 70, "experienced: +15");
        w.units[0].stress = 50_000;
        assert_eq!(w.subdue_chance(&spec, 0, 0), 55, "tense: -15");
        w.units[0].stress = 90_000;
        w.enemies[0].strength = 9;
        assert_eq!(w.subdue_chance(&spec, 0, 0), 0, "never below 0");
    }

    #[test]
    fn a_heavy_unit_adds_its_takedown_bonus() {
        let mut m = mission(r#"{ "chance_pct": 50, "per_extra_enemy_pct": 0 }"#, 1, "");
        m.squads[0].subdue_bonus_pct = 30;
        let mut s = sim(&m, Vec::new());
        run(&mut s, 1);
        let spec = m.subdue.clone().unwrap();
        assert_eq!(s.world.subdue_chance(&spec, 0, 0), 80);
    }

    #[test]
    fn under_stress_one_may_slip_away_and_raise_the_alarm_later() {
        let m = mission(
            &rules(
                100,
                r#", "slip_tense_pct": 100, "escape_alarm_min_s": 30, "escape_alarm_max_s": 30"#,
            ),
            2,
            "",
        );
        let mut s = sim(&m, subdue(1));
        s.world.units[0].stress = 50_000;
        let log = run(&mut s, 60);
        assert!(
            log.contains(&ReportKind::Subdued {
                contact: 1,
                detained: 2
            }),
            "the squad believes it has both"
        );
        assert_eq!(s.world.enemies[0].escaped, 1);
        assert_eq!(
            s.world.takedowns[0].result,
            TakedownResult::Silent {
                detained: 1,
                escaped: 1,
                reported: 2
            }
        );
        assert_eq!(s.world.alarm, None);
        run(&mut s, 300);
        assert!(s.world.alarm.is_some(), "30 s after the takedown");
        assert_eq!(s.world.alarm_pos, Some(Pos::from_metres(30, 0)));
    }

    #[test]
    fn a_calm_squad_lets_nobody_slip_away() {
        let m = mission(&rules(100, r#", "slip_tense_pct": 100"#), 2, "");
        let mut s = sim(&m, subdue(1));
        run(&mut s, 2000);
        assert_eq!(s.world.enemies[0].escaped, 0);
        assert_eq!(s.world.alarm, None);
    }

    #[test]
    fn a_patrol_that_finds_the_empty_post_raises_the_alarm() {
        let patrol = r#", { "id": "walker", "strength": 2, "start": { "x_m": 200, "y_m": 0 },
            "patrol": [ { "x_m": 40, "y_m": 0 } ], "speed_mm_per_s": 2000 }"#;
        let m = mission(&rules(100, ""), 1, patrol);
        let mut s = sim(&m, subdue(1));
        run(&mut s, 700);
        assert!(s.world.enemies[0].detained);
        assert_eq!(s.world.alarm, None, "not yet");
        run(&mut s, 100);
        assert!(s.world.units[0].pos.x < -10_000, "squad long gone west");
        assert!(s.world.enemies[0].found);
        assert_eq!(s.world.alarm_pos, Some(Pos::from_metres(30, 0)));
    }

    #[test]
    fn takedowns_are_deterministic() {
        let m = mission(&rules(50, ""), 2, "");
        let outcome = |seed| {
            let mut s = Simulation::new(&m, seed, &Plan::suggested(&m), subdue(1));
            run(&mut s, 200);
            s.world.takedowns.clone()
        };
        for seed in 0..5 {
            assert_eq!(outcome(seed), outcome(seed));
        }
    }
}
