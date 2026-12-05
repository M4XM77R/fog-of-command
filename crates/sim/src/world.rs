//! The truth. Never leaves this crate (`pub(crate)`), see architecture rule 1.
//!
//! Each method returns the reports it causes as `(unit index, report)`.
//! Sending them over the radio is up to the caller.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::RngCore;

use crate::command::{Action, Codeword, CodewordOrder};
use crate::geom::{Pos, Tick, Waypoint, segments_cross};
use crate::intel::Reliability;
use crate::mission::{BuildingSpec, EnemySpec, Mission};
use crate::picture::UnitKind;
use crate::plan::{ContactRule, Pace, Plan, SquadPlan};
use crate::report::{ReportKind, SecureFailure};

/// Reports caused by one step, by unit index.
pub(crate) type Outbox = Vec<(usize, ReportKind)>;

/// A drone heads home when its flight time drops to the time it needs plus this.
const DRONE_RESERVE: Tick = Tick::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorldState {
    pub units: Vec<Unit>,
    pub enemies: Vec<Enemy>,
    pub buildings: Vec<BuildingSpec>,
    phase_lines: Vec<(String, Pos, Pos)>,
    no_go: Vec<(Pos, i64)>,
    /// Pickup point: where it is, how big, and the waypoint to get there.
    pub exfil: Option<(Pos, i64, Waypoint)>,
    detect_range: i64,
    secure_range: i64,
    secure_time: Tick,
    pub evacuate_after: Tick,
    /// Contact number for the next newly seen group. Shared by all units.
    next_label: u32,
    pub alarm: Option<Tick>,
    pub objective: Objective,
    pub aborting: bool,
    pub rule_violations: u32,
    pub civilians_endangered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Objective {
    /// Still held (or there is none in this mission).
    Held,
    /// Freed and escorted by this unit.
    Secured { by: usize },
    /// Taken away after an alarm.
    Moved,
}

/// An enemy group. Does not move off its patrol, but notices squads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Enemy {
    pub id: String,
    pub strength: u32,
    pub pos: Pos,
    pub start: Pos,
    /// Start point followed by the patrol points. Walked in a loop.
    circuit: Vec<Pos>,
    /// Index in `circuit` the group is heading for.
    next: usize,
    /// Speed in mm per tick.
    speed: i64,
}

/// What a unit remembers about one enemy group it has seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sighting {
    /// Contact number this group got (C1, C2, ...).
    pub label: u32,
    pub visible: bool,
    pub last_report: Tick,
    pub last_reliability: Reliability,
}

/// A squad, the drone or the observation post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unit {
    pub callsign: String,
    pub kind: UnitKind,
    pub pos: Pos,
    pub route: Vec<Waypoint>,
    /// Index of the waypoint the unit is heading for.
    pub next: usize,
    pub halted: bool,
    /// Base speed in mm per tick.
    speed: i64,
    /// Maximum speed deviation in mm per tick.
    jitter: i64,
    /// Sight range in mm. 0: sees nothing.
    spot_range: i64,
    /// Best reliability this unit can report (a drone at night: `Probable`).
    best: Reliability,
    /// Whether its reports take the radio delay. The drone's data link does not.
    pub delayed: bool,
    /// One entry per enemy group (same index as `WorldState::enemies`).
    pub sightings: Vec<Option<Sighting>>,
    /// Best reliability reported so far, per building.
    buildings_seen: Vec<Option<Reliability>>,
    pub pace: Pace,
    on_contact: ContactRule,
    fallback: Vec<Waypoint>,
    /// Orders waiting for a code word.
    pub waiting: Vec<CodewordOrder>,
    /// Last waypoint reached (or the start): where `Evade` leads.
    anchor: Waypoint,
    /// Building being secured and when it is done.
    securing: Option<(usize, Tick)>,
    pub escorting: bool,
    pub compromised: bool,
    inside_no_go: Vec<bool>,
    /// Drone only: flight time left, in ticks.
    pub flight_left: Tick,
    pub airborne: bool,
    returning: bool,
    base: Pos,
}

impl WorldState {
    /// Squads first (mission order), then the drone and the post if bought.
    pub fn new(mission: &Mission, plan: &Plan) -> Self {
        let per_tick = Tick::PER_SECOND as i64;
        let no_go: Vec<(Pos, i64)> = mission
            .no_go_zones
            .iter()
            .map(|z| (z.centre(), z.radius()))
            .collect();
        let template = |callsign: &str, kind, pos: Pos| Unit {
            callsign: callsign.to_owned(),
            kind,
            pos,
            route: Vec::new(),
            next: 0,
            halted: false,
            speed: 0,
            jitter: 0,
            spot_range: 0,
            best: Reliability::Confirmed,
            delayed: true,
            sightings: vec![None; mission.enemies.len()],
            buildings_seen: vec![None; mission.buildings.len()],
            pace: Pace::Fast,
            on_contact: ContactRule::Continue,
            fallback: Vec::new(),
            waiting: Vec::new(),
            anchor: Waypoint {
                name: callsign.to_owned(),
                pos,
            },
            securing: None,
            escorting: false,
            compromised: false,
            inside_no_go: no_go
                .iter()
                .map(|&(c, r)| c.distance_to(pos) <= r)
                .collect(),
            flight_left: Tick(0),
            airborne: false,
            returning: false,
            base: pos,
        };

        let mut units = Vec::new();
        for (i, spec) in mission.squads.iter().enumerate() {
            let default = SquadPlan {
                route: spec.route(),
                ..SquadPlan::default()
            };
            let p = plan.squads.get(i).unwrap_or(&default);
            let start = spec.start.to_pos();
            let mut unit = template(&spec.callsign, UnitKind::Squad, start);
            unit.route = p.route.clone();
            unit.speed = spec.speed_mm_per_s / per_tick;
            unit.jitter = (spec.speed_jitter_mm_per_s / per_tick).max(0);
            unit.spot_range = spec.spot_range_m.max(0) * 1000;
            unit.pace = p.pace;
            unit.on_contact = p.on_contact;
            unit.fallback = p.fallback.clone();
            unit.waiting = p.on_codeword.clone();
            unit.anchor.name = "Start".into();
            units.push(unit);
        }
        if let Some(d) = mission
            .drone
            .as_ref()
            .filter(|_| plan.recon.drone_points > 0)
        {
            let mut unit = template(&d.callsign, UnitKind::Drone, d.base.to_pos());
            unit.speed = d.speed_mm_per_s / per_tick;
            unit.spot_range = d.spot_range_m.max(0) * 1000;
            unit.best = Reliability::Probable;
            unit.delayed = false;
            unit.flight_left = plan.drone_time(mission);
            units.push(unit);
        }
        if let Some((post, site)) = mission
            .observation_post
            .as_ref()
            .and_then(|p| Some((p, p.sites.get(plan.recon.post?)?)))
        {
            let mut unit = template(&post.callsign, UnitKind::Post, site.to_waypoint().pos);
            unit.spot_range = post.spot_range_m.max(0) * 1000;
            units.push(unit);
        }

        Self {
            units,
            enemies: mission.enemies.iter().map(Enemy::from_spec).collect(),
            buildings: mission.buildings.clone(),
            phase_lines: mission
                .phase_lines
                .iter()
                .map(|l| (l.name.clone(), l.from.to_pos(), l.to.to_pos()))
                .collect(),
            no_go,
            exfil: mission.exfil.as_ref().map(|e| {
                let wp = Waypoint {
                    name: e.name.clone(),
                    pos: e.centre(),
                };
                (e.centre(), e.radius(), wp)
            }),
            detect_range: mission.enemy_detect_range_m.max(0) * 1000,
            secure_range: mission.secure_range_m.max(0) * 1000,
            secure_time: Tick::from_secs(mission.secure_s),
            evacuate_after: Tick::from_secs(mission.alarm_evacuate_s),
            next_label: 1,
            alarm: None,
            objective: Objective::Held,
            aborting: false,
            rule_violations: 0,
            civilians_endangered: false,
        }
    }

    pub fn unit_index(&self, callsign: &str) -> Option<usize> {
        self.units.iter().position(|u| u.callsign == callsign)
    }

    /// An order for one unit: acknowledged, then stored (with a code word) or carried out.
    pub fn order(
        &mut self,
        now: Tick,
        unit: usize,
        action: Action,
        on: Option<Codeword>,
    ) -> Vec<ReportKind> {
        let mut out = vec![ReportKind::Acknowledged {
            action: action.kind(),
            on,
        }];
        match on {
            Some(codeword) => {
                let waiting = &mut self.units[unit].waiting;
                waiting.retain(|o| o.codeword != codeword);
                waiting.push(CodewordOrder { codeword, action });
            }
            None => out.extend(self.execute(now, unit, action)),
        }
        out
    }

    /// A code word for everyone. Squads always confirm it, the drone only when it
    /// has an order for it. The post does not take orders.
    pub fn codeword(&mut self, now: Tick, word: Codeword) -> Outbox {
        let mut out = Outbox::new();
        if word == Codeword::Abort {
            self.aborting = true;
        }
        for i in 0..self.units.len() {
            let unit = &mut self.units[i];
            let order = unit
                .waiting
                .iter()
                .position(|o| o.codeword == word)
                .map(|p| unit.waiting.remove(p));
            let squad = unit.kind == UnitKind::Squad;
            if squad || order.is_some() {
                out.push((i, ReportKind::CodewordReceived(word)));
            }
            if word == Codeword::Abort && squad {
                let route = if unit.fallback.is_empty() {
                    self.exfil.iter().map(|(_, _, wp)| wp.clone()).collect()
                } else {
                    unit.fallback.clone()
                };
                unit.waiting.clear();
                unit.securing = None;
                unit.halted = false;
                unit.route = route;
                unit.next = 0;
            } else if let Some(order) = order {
                for r in self.execute(now, i, order.action) {
                    out.push((i, r));
                }
            }
        }
        out
    }

    /// Carries out an action now. Returns follow-up reports (after the acknowledgement).
    fn execute(&mut self, now: Tick, i: usize, action: Action) -> Vec<ReportKind> {
        let secure_range = self.secure_range;
        let secure_time = self.secure_time;
        let building = match &action {
            Action::Secure(name) => self.buildings.iter().position(|b| &b.name == name),
            _ => None,
        };
        let building_pos = building.map(|b| self.buildings[b].pos());
        let unit = &mut self.units[i];
        match (unit.kind, action) {
            (UnitKind::Post, Action::Secure(name)) | (UnitKind::Drone, Action::Secure(name)) => {
                vec![ReportKind::SecureFailed {
                    building: name,
                    reason: SecureFailure::NotInPosition,
                }]
            }
            (UnitKind::Post, _) => Vec::new(),
            (_, Action::Halt) => {
                unit.halted = true;
                unit.securing = None;
                Vec::new()
            }
            (_, Action::Resume) => {
                unit.halted = false;
                Vec::new()
            }
            (UnitKind::Drone, Action::SetRoute(route)) => {
                if unit.returning || (!unit.airborne && unit.flight_left.0 == 0) {
                    return vec![ReportKind::DroneUnavailable];
                }
                unit.route = route;
                unit.next = 0;
                if unit.airborne {
                    Vec::new()
                } else {
                    unit.airborne = true;
                    vec![ReportKind::DroneLaunched]
                }
            }
            (UnitKind::Squad, Action::SetRoute(route)) => {
                unit.route = route;
                unit.next = 0;
                unit.securing = None;
                Vec::new()
            }
            (UnitKind::Squad, Action::Secure(name)) => match building.zip(building_pos) {
                Some((b, pos)) if unit.pos.distance_to(pos) <= secure_range => {
                    unit.securing = Some((b, Tick(now.0 + secure_time.0)));
                    Vec::new()
                }
                _ => vec![ReportKind::SecureFailed {
                    building: name,
                    reason: SecureFailure::NotInPosition,
                }],
            },
        }
    }

    /// Moves every unit one tick: squads march, the drone flies and burns flight time.
    pub fn advance_units(&mut self, rng: &mut ChaCha8Rng) -> Outbox {
        let mut out = Outbox::new();
        for i in 0..self.units.len() {
            let unit = &mut self.units[i];
            match unit.kind {
                UnitKind::Post => {}
                UnitKind::Squad => {
                    if unit.securing.is_some() || !unit.is_moving() {
                        continue;
                    }
                    let before = unit.pos;
                    let step = unit.speed_this_tick(rng);
                    for r in unit.step(step) {
                        out.push((i, r));
                    }
                    for (name, a, b) in &self.phase_lines {
                        if segments_cross(before, unit.pos, *a, *b) {
                            out.push((i, ReportKind::PhaseLine { line: name.clone() }));
                        }
                    }
                    for (inside, &(centre, radius)) in unit.inside_no_go.iter_mut().zip(&self.no_go)
                    {
                        let now_inside = centre.distance_to(unit.pos) <= radius;
                        if now_inside && !*inside {
                            self.rule_violations += 1;
                        }
                        *inside = now_inside;
                    }
                }
                UnitKind::Drone => {
                    if !unit.airborne {
                        continue;
                    }
                    unit.flight_left = Tick(unit.flight_left.0.saturating_sub(1));
                    let home = unit.pos.distance_to(unit.base);
                    let ticks_home = if unit.speed > 0 {
                        (home + unit.speed - 1) / unit.speed
                    } else {
                        0
                    } as u64;
                    if !unit.returning && unit.flight_left.0 <= ticks_home + DRONE_RESERVE.0 {
                        unit.returning = true;
                        unit.halted = false;
                        unit.route = vec![Waypoint {
                            name: "Base".into(),
                            pos: unit.base,
                        }];
                        unit.next = 0;
                        out.push((i, ReportKind::DroneReturning));
                    }
                    if unit.is_moving() {
                        let speed = unit.speed;
                        let events = unit.step(speed);
                        if !unit.returning {
                            out.extend(events.into_iter().map(|r| (i, r)));
                        }
                    }
                    let home = unit.returning && unit.pos == unit.base;
                    if home || unit.flight_left.0 == 0 {
                        unit.airborne = false;
                        unit.returning = false;
                        unit.flight_left = Tick(0);
                        unit.route.clear();
                        out.push((i, ReportKind::DroneLanded));
                    }
                }
            }
        }
        out
    }

    /// Moves every enemy group one tick along its patrol.
    pub fn advance_enemies(&mut self) {
        for enemy in &mut self.enemies {
            enemy.advance();
        }
    }

    /// Every unit looks around. A group is reported when it comes into sight, when
    /// the reliability changes, and every `repeat` ticks while it stays in sight
    /// (`Tick(0)`: no repeats); `ContactLost` when it leaves the range. A building
    /// is reported when it can first be made out and whenever the view gets better.
    /// Squads act on their contact rule for each group they see for the first time.
    pub fn spot(&mut self, now: Tick, repeat: Tick, rng: &mut ChaCha8Rng) -> Outbox {
        let mut out = Outbox::new();
        let aborting = self.aborting;
        let WorldState {
            units,
            enemies,
            buildings,
            next_label,
            ..
        } = self;
        for (i, unit) in units.iter_mut().enumerate() {
            let active = unit.kind != UnitKind::Drone || unit.airborne;
            if unit.spot_range <= 0 || !active {
                // A landed drone loses sight of everything.
                for s in unit.sightings.iter_mut().flatten() {
                    if s.visible {
                        s.visible = false;
                        out.push((i, ReportKind::ContactLost { contact: s.label }));
                    }
                }
                continue;
            }
            let mut new_contacts = Vec::new();
            for (enemy, slot) in enemies.iter().zip(unit.sightings.iter_mut()) {
                let distance = unit.pos.distance_to(enemy.pos);
                let in_sight = distance <= unit.spot_range;
                let reliability =
                    Reliability::of_sighting(distance, unit.spot_range).at_most(unit.best);
                let due = match slot {
                    None => in_sight,
                    Some(s) if !in_sight => {
                        if s.visible {
                            s.visible = false;
                            out.push((i, ReportKind::ContactLost { contact: s.label }));
                        }
                        false
                    }
                    Some(s) => {
                        !s.visible
                            || s.last_reliability != reliability
                            || (repeat.0 > 0 && now.0 >= s.last_report.0 + repeat.0)
                    }
                };
                if !due {
                    continue;
                }
                let new = slot.is_none();
                let label = match slot {
                    Some(s) => s.label,
                    None => {
                        *next_label += 1;
                        *next_label - 1
                    }
                };
                *slot = Some(Sighting {
                    label,
                    visible: true,
                    last_report: now,
                    last_reliability: reliability,
                });
                out.push((
                    i,
                    ReportKind::Contact {
                        contact: label,
                        pos: blur(enemy.pos, reliability.max_position_error(), rng),
                        strength: estimate_strength(enemy.strength, reliability, rng),
                        reliability,
                    },
                ));
                if new {
                    new_contacts.push(label);
                }
            }
            let busy = aborting || unit.escorting || unit.securing.is_some();
            if unit.kind == UnitKind::Squad && !busy {
                for label in new_contacts {
                    if let Some(r) = unit.act_on_contact(label) {
                        out.push((i, r));
                    }
                }
            }
            for (building, seen) in buildings.iter().zip(unit.buildings_seen.iter_mut()) {
                let distance = unit.pos.distance_to(building.pos());
                if distance > unit.spot_range {
                    continue;
                }
                let reliability =
                    Reliability::of_sighting(distance, unit.spot_range).at_most(unit.best);
                let better = seen.is_none_or(|s| reliability < s);
                if reliability == Reliability::Unclear || !better {
                    continue;
                }
                *seen = Some(reliability);
                let persons = building.persons();
                let (persons, armed) = match reliability {
                    Reliability::Confirmed => (Some(persons), Some(building.guards > 0)),
                    _ => (Some(estimate_count(persons, rng)), None),
                };
                out.push((
                    i,
                    ReportKind::Building {
                        building: building.name.clone(),
                        persons,
                        armed,
                        reliability,
                    },
                ));
            }
        }
        out
    }

    /// Enemies notice squads close by. The first time a squad is noticed it reports
    /// it, and the first notice raises the alarm.
    pub fn detect(&mut self, now: Tick) -> Outbox {
        let mut out = Outbox::new();
        if self.detect_range <= 0 {
            return out;
        }
        for (i, unit) in self.units.iter_mut().enumerate() {
            if unit.kind != UnitKind::Squad {
                continue;
            }
            let range = match unit.pace {
                Pace::Quiet => self.detect_range / 2,
                Pace::Fast => self.detect_range,
            };
            let seen = self
                .enemies
                .iter()
                .any(|e| e.pos.distance_to(unit.pos) <= range);
            if seen {
                self.alarm.get_or_insert(now);
                if !unit.compromised {
                    unit.compromised = true;
                    out.push((i, ReportKind::Compromised));
                }
            }
        }
        out
    }

    /// Finishes securing where the time is up.
    pub fn resolve_securing(&mut self, now: Tick) -> Outbox {
        let mut out = Outbox::new();
        for i in 0..self.units.len() {
            let Some((b, until)) = self.units[i].securing else {
                continue;
            };
            if now < until {
                continue;
            }
            self.units[i].securing = None;
            let building = &self.buildings[b];
            let name = building.name.clone();
            if building.civilians > 0 {
                self.civilians_endangered = true;
                self.rule_violations += 1;
            }
            let report = if building.objective && self.objective == Objective::Held {
                let pos = building.pos();
                let squads_there = self
                    .units
                    .iter()
                    .filter(|u| {
                        u.kind == UnitKind::Squad && u.pos.distance_to(pos) <= self.secure_range
                    })
                    .count();
                if self.alarm.is_some() && squads_there < 2 {
                    ReportKind::SecureFailed {
                        building: name,
                        reason: SecureFailure::Outnumbered,
                    }
                } else {
                    self.objective = Objective::Secured { by: i };
                    self.units[i].escorting = true;
                    ReportKind::ObjectiveSecured { building: name }
                }
            } else {
                if !building.objective {
                    self.alarm.get_or_insert(now);
                }
                ReportKind::ObjectiveNotFound { building: name }
            };
            out.push((i, report));
        }
        out
    }

    pub fn in_exfil(&self, pos: Pos) -> bool {
        self.exfil
            .as_ref()
            .is_some_and(|(centre, radius, _)| centre.distance_to(pos) <= *radius)
    }

    pub fn squads(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| u.kind == UnitKind::Squad)
    }
}

/// A random point at most `radius` mm away from `pos` (uniform in the disc).
fn blur(pos: Pos, radius: i64, rng: &mut ChaCha8Rng) -> Pos {
    if radius <= 0 {
        return pos;
    }
    let span = (2 * radius + 1) as u64;
    loop {
        let dx = (rng.next_u64() % span) as i64 - radius;
        let dy = (rng.next_u64() % span) as i64 - radius;
        if dx * dx + dy * dy <= radius * radius {
            return Pos::new(pos.x + dx, pos.y + dy);
        }
    }
}

/// A count off by at most one, never below zero.
fn estimate_count(count: u32, rng: &mut ChaCha8Rng) -> u32 {
    match rng.next_u32() % 3 {
        0 => count.saturating_sub(1),
        1 => count,
        _ => count + 1,
    }
}

/// Exact when confirmed, off by up to one when probable, unknown when unclear.
fn estimate_strength(strength: u32, reliability: Reliability, rng: &mut ChaCha8Rng) -> Option<u32> {
    match reliability {
        Reliability::Confirmed => Some(strength),
        Reliability::Probable => Some(estimate_count(strength, rng).max(1)),
        Reliability::Unclear => None,
    }
}

impl Enemy {
    fn from_spec(spec: &EnemySpec) -> Self {
        let start = spec.start.to_pos();
        let mut circuit = vec![start];
        circuit.extend(spec.patrol.iter().map(|p| p.to_pos()));
        Self {
            id: spec.id.clone(),
            strength: spec.strength,
            pos: start,
            start,
            circuit,
            next: 1,
            speed: spec.speed_mm_per_s.max(0) / Tick::PER_SECOND as i64,
        }
    }

    fn advance(&mut self) {
        if self.circuit.len() < 2 || self.speed == 0 {
            return;
        }
        let (pos, reached) = self.pos.step_towards(self.circuit[self.next], self.speed);
        self.pos = pos;
        if reached {
            self.next = (self.next + 1) % self.circuit.len();
        }
    }
}

impl Unit {
    pub fn target(&self) -> Option<&Waypoint> {
        self.route.get(self.next)
    }

    pub fn is_moving(&self) -> bool {
        !self.halted && self.target().is_some()
    }

    /// Speed for this tick: base speed plus a random deviation in `-jitter..=jitter`.
    /// A quiet squad moves at 70 %.
    fn speed_this_tick(&self, rng: &mut ChaCha8Rng) -> i64 {
        let span = 2 * self.jitter + 1;
        let offset = i64::from(rng.next_u32()) % span - self.jitter;
        let speed = (self.speed + offset).max(0);
        match self.pace {
            Pace::Quiet => speed * 7 / 10,
            Pace::Fast => speed,
        }
    }

    /// Moves up to `step` mm along the route. Returns what happened, in order.
    fn step(&mut self, step: i64) -> Vec<ReportKind> {
        let mut events = Vec::new();
        let Some(target) = self.target().cloned() else {
            return events;
        };
        let (pos, reached) = self.pos.step_towards(target.pos, step);
        self.pos = pos;
        if reached {
            events.push(ReportKind::WaypointReached {
                waypoint: target.name.clone(),
                pos,
            });
            self.anchor = target;
            self.next += 1;
            if self.next == self.route.len() {
                events.push(ReportKind::RouteComplete);
            }
        }
        events
    }

    /// Follows the briefed contact rule for a newly seen group.
    fn act_on_contact(&mut self, contact: u32) -> Option<ReportKind> {
        let retreat_to = match self.on_contact {
            ContactRule::Continue => return None,
            ContactRule::Hold => {
                self.halted = true;
                None
            }
            ContactRule::Evade => {
                self.route = vec![self.anchor.clone()];
                self.next = 0;
                self.halted = false;
                Some(self.anchor.clone())
            }
        };
        Some(ReportKind::OnContact {
            rule: self.on_contact,
            contact,
            retreat_to,
        })
    }
}

#[cfg(test)]
mod tests {
    use rand_chacha::rand_core::SeedableRng;

    use super::*;
    use crate::mission::Point;

    fn enemy(start: (i64, i64), patrol: &[(i64, i64)], speed_mm_per_s: i64) -> Enemy {
        Enemy::from_spec(&EnemySpec {
            id: "E".into(),
            strength: 4,
            start: Point {
                x_m: start.0,
                y_m: start.1,
            },
            patrol: patrol
                .iter()
                .map(|&(x_m, y_m)| Point { x_m, y_m })
                .collect(),
            speed_mm_per_s,
        })
    }

    #[test]
    fn enemy_without_patrol_stands_still() {
        let mut e = enemy((5, 5), &[], 1000);
        e.advance();
        assert_eq!(e.pos, Pos::from_metres(5, 5));
    }

    #[test]
    fn patrol_loops_back_to_the_start() {
        // 1 m/s = 100 mm per tick. Out 1 m, back 1 m.
        let mut e = enemy((0, 0), &[(1, 0)], 1000);
        let mut path = Vec::new();
        for _ in 0..25 {
            e.advance();
            path.push(e.pos.x);
        }
        assert_eq!(path[9], 1000, "reaches the patrol point after 10 ticks");
        assert_eq!(path[19], 0, "back at the start after 20 ticks");
        assert_eq!(path[24], 500, "and out again");
    }

    #[test]
    fn blur_stays_within_radius_and_varies() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let origin = Pos::new(0, 0);
        let points: Vec<Pos> = (0..300).map(|_| blur(origin, 10_000, &mut rng)).collect();
        assert!(points.iter().all(|p| origin.distance_to(*p) <= 10_000));
        assert!(points.iter().any(|p| *p != points[0]));
        assert_eq!(blur(origin, 0, &mut rng), origin);
    }

    #[test]
    fn strength_estimate_follows_reliability() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        assert_eq!(
            estimate_strength(4, Reliability::Confirmed, &mut rng),
            Some(4)
        );
        assert_eq!(estimate_strength(4, Reliability::Unclear, &mut rng), None);
        let guesses: Vec<u32> = (0..100)
            .filter_map(|_| estimate_strength(4, Reliability::Probable, &mut rng))
            .collect();
        assert!(guesses.iter().all(|g| (3..=5).contains(g)));
        assert!(guesses.contains(&3) && guesses.contains(&5));
        let lone: Vec<u32> = (0..50)
            .filter_map(|_| estimate_strength(1, Reliability::Probable, &mut rng))
            .collect();
        assert!(lone.iter().all(|&g| g >= 1), "never reports zero");
    }

    #[test]
    fn count_estimate_never_goes_below_zero() {
        let mut rng = ChaCha8Rng::seed_from_u64(9);
        let counts: Vec<u32> = (0..60).map(|_| estimate_count(0, &mut rng)).collect();
        assert!(counts.iter().all(|&c| c <= 1));
        assert!(counts.contains(&0) && counts.contains(&1));
    }
}
