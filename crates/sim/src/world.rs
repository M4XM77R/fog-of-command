//! The truth. Never leaves this crate (`pub(crate)`), see architecture rule 1.
//!
//! Each method returns the reports it causes as `(unit index, report)`.
//! Sending them over the radio is up to the caller.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::RngCore;

use crate::command::{Action, Codeword, CodewordOrder};
use crate::debrief::{Takedown, TakedownResult};
use crate::geom::{Pos, Tick, Waypoint, segments_cross};
use crate::intel::Reliability;
use crate::mission::{BuildingSpec, EnemySpec, Mission, StressSpec, SubdueRules, SubdueSpec};
use crate::picture::UnitKind;
use crate::plan::{ContactRule, Pace, Plan, SquadPlan};
use crate::report::{ReportKind, SecureFailure, SubdueFailure, Tone};

/// Reports caused by one step, by unit index.
pub(crate) type Outbox = Vec<(usize, ReportKind)>;

/// A drone heads home when its flight time drops to the time it needs plus this.
const DRONE_RESERVE: Tick = Tick::from_secs(10);
/// A squad closing in for a takedown stops this close to the group (mm).
const CLOSE_IN: i64 = 5_000;

/// Stress is kept in thousandths of a point: 0 to 100 points.
pub(crate) const STRESS_MAX: u32 = 100_000;
const POINT: u32 = 1000;
/// From here a squad sounds tense, from `SHAKEN` shaken (in points).
const TENSE: u32 = 40;
const SHAKEN: u32 = 70;

/// Trust in Control, 0 to 100. Below `DOUBT` a squad wants orders confirmed.
const TRUST_START: u32 = 100;
const DOUBT: u32 = 50;
/// Trust lost by an order that takes back one given less than `COUNTERMAND` ago.
const COUNTERMAND_COST: u32 = 30;
const COUNTERMAND: Tick = Tick::from_secs(60);
/// Trust regained per minute without a countermand.
const TRUST_PER_MIN: u32 = 5;
/// A doubted order counts as confirmed when sent again within this time.
const CONFIRM_WINDOW: Tick = Tick::from_secs(60);

/// A searching enemy walks a circle of this radius (mm) around the alarm spot.
const SEARCH_RADIUS: i64 = 25_000;
const SEARCH_POINTS: usize = 8;
/// A compromised squad spotted again costs stress at most this often.
const SPOTTED_AGAIN: Tick = Tick::from_secs(60);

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
    /// Where the alarm was raised.
    pub alarm_pos: Option<Pos>,
    /// Places without radio contact.
    dead_zones: Vec<(Pos, i64)>,
    stress: Option<StressSpec>,
    search_time: Tick,
    alarm_detect_bonus_pct: i64,
    /// How takedowns work here. `None`: squads cannot subdue.
    subdue: Option<SubdueSpec>,
    /// Enemies who slipped away from a takedown: when and where they raise the alarm.
    escapes: Vec<(Tick, Pos)>,
    /// Every takedown attempt, for the debrief.
    pub takedowns: Vec<Takedown>,
    /// The fight for a sector (M10), if this is a battle mission.
    pub battle: Option<crate::combat::Battle>,
}

/// A squad busy with a takedown (M7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subduing {
    /// Closing in on the group. Decided at `until`.
    Approach {
        enemy: usize,
        contact: u32,
        until: Tick,
    },
    /// Tying up the detained group until `until`.
    Detain { contact: u32, until: Tick },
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
    /// After an alarm: searching around a spot until a tick.
    pub search: Option<Search>,
    /// Subdued by a squad: out of the game, left tied up where it was taken.
    pub detained: bool,
    /// How many of the group slipped away during the takedown.
    pub escaped: u32,
    /// Another enemy group came by and found it detained (alarm raised).
    pub(crate) found: bool,
    /// Strength at the start (M10: `strength` drops with casualties).
    pub(crate) start_strength: u32,
    /// Damage taken towards the next casualty, in thousandths of a fighter.
    pub(crate) wounds: u32,
    /// Broke under fire: falls back to `retreat_to` and fights no more.
    pub(crate) routed: bool,
    pub(crate) retreat_to: Option<Pos>,
    /// In a firefight this round: holds its ground.
    pub(crate) engaged: bool,
    /// Breaks at this share of its fighters (percent).
    pub(crate) break_pct: u32,
    /// Stands still until this tick (attack waves).
    wait_until: Tick,
    /// Walks its patrol once (an attack) instead of looping.
    assault: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Search {
    pub centre: Pos,
    pub until: Tick,
    /// Next point on the search circle. `None`: still on the way to the centre.
    point: Option<usize>,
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

/// Squads weave (see `Unit::sway_step`): at most `Mission::squad_sway_pct`
/// of the step sideways, changing by up to step / this each tick,
const SWAY_NOISE_DIV: i64 = 5;
/// and losing 1 / this of it each tick (pull back to the line).
const SWAY_PULL: i64 = 16;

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
    /// Sideways drift in mm per tick, squads only: they never march a ruler
    /// line, they weave. Changes a little every tick (see `sway_step`).
    sway: i64,
    /// Most sideways drift, in percent of the step (`Mission::squad_sway_pct`).
    sway_max_pct: i64,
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
    pub(crate) anchor: Waypoint,
    /// Building being secured and when it is done.
    securing: Option<(usize, Tick)>,
    pub subduing: Option<Subduing>,
    pub escorting: bool,
    pub compromised: bool,
    inside_no_go: Vec<bool>,
    /// Drone only: flight time left, in ticks.
    pub flight_left: Tick,
    pub airborne: bool,
    returning: bool,
    pub(crate) base: Pos,
    /// In thousandths of a point (see `STRESS_MAX`). Squads only.
    pub stress: u32,
    /// Percent of every stress gain the squad takes (experience).
    pub(crate) stress_factor: u32,
    /// Percent of the enemy's detection range at which this squad is noticed.
    signature: i64,
    /// Extra chance for a silent takedown, in percent.
    subdue_bonus: i64,
    pub trust: u32,
    /// Last immediate order carried out, for spotting countermands.
    last_order: Option<(Tick, Action)>,
    /// Order the squad wants confirmed (low trust), and when it came.
    doubt: Option<(Tick, Action)>,
    /// Went to ground on its own (shaken), until calm or ordered.
    pub pinned: bool,
    /// Since when the unit is in a dead zone.
    cut_off_since: Option<Tick>,
    last_spotted: Option<Tick>,
    /// Fighting strength in thousandths of a percent (M10): 100 % at the start.
    pub strength: u32,
    /// Firepower at full strength.
    pub(crate) power: u32,
    /// Took fire in the last combat round.
    pub(crate) under_fire: bool,
    /// Fell back on its own after heavy losses.
    pub falling_back: bool,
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
            sway: 0,
            sway_max_pct: 0,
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
            subduing: None,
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
            stress: 0,
            stress_factor: 100,
            signature: 100,
            subdue_bonus: 0,
            trust: TRUST_START,
            last_order: None,
            doubt: None,
            pinned: false,
            cut_off_since: None,
            last_spotted: None,
            strength: crate::combat::FULL,
            power: 0,
            under_fire: false,
            falling_back: false,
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
            unit.sway_max_pct = mission.squad_sway_pct.clamp(0, 90);
            unit.spot_range = spec.spot_range_m.max(0) * 1000;
            unit.pace = p.pace;
            unit.on_contact = p.on_contact;
            unit.fallback = p.fallback.clone();
            unit.waiting = p.on_codeword.clone();
            unit.anchor.name = "Start".into();
            unit.stress_factor = spec.stress_factor_pct;
            unit.signature = i64::from(spec.signature_pct);
            unit.subdue_bonus = spec.subdue_bonus_pct;
            unit.power = spec.power;
            unit.strength = spec.strength_pct.clamp(1, 100) * (crate::combat::FULL / 100);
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
            alarm_pos: None,
            dead_zones: mission
                .radio
                .iter()
                .flat_map(|r| r.dead_zones.iter().map(|z| (z.centre(), z.radius())))
                .collect(),
            stress: mission.stress.clone(),
            search_time: Tick::from_secs(mission.alarm_search_s),
            alarm_detect_bonus_pct: mission.alarm_detect_bonus_pct.max(0),
            subdue: mission.subdue.clone(),
            escapes: Vec::new(),
            takedowns: Vec::new(),
            battle: mission.battle.as_ref().map(crate::combat::Battle::new),
        }
    }

    pub fn in_dead_zone(&self, pos: Pos) -> bool {
        self.dead_zones
            .iter()
            .any(|&(c, r)| c.distance_to(pos) <= r)
    }

    /// How the unit sounds on the radio.
    pub fn tone(&self, unit: usize) -> Tone {
        tone_of(self.units[unit].stress)
    }

    /// Adds stress to a squad, scaled by its experience. No stress model: nothing.
    pub(crate) fn stress(&mut self, unit: usize, points: u32) {
        stress_unit(&mut self.units[unit], self.stress.is_some(), points);
    }

    /// Raises the alarm (once): every squad is told, and the nearest moving enemy
    /// group goes to search the spot.
    fn raise_alarm(&mut self, now: Tick, pos: Pos) {
        if self.alarm.is_some() {
            return;
        }
        self.alarm = Some(now);
        self.alarm_pos = Some(pos);
        let gain = self.stress.as_ref().map_or(0, |s| s.alarm);
        for i in 0..self.units.len() {
            if self.units[i].kind == UnitKind::Squad {
                self.stress(i, gain);
            }
        }
        if self.search_time.0 == 0 {
            return;
        }
        let searcher = self
            .enemies
            .iter_mut()
            .filter(|e| e.speed > 0 && e.fighting())
            .min_by_key(|e| e.pos.distance_to(pos));
        if let Some(enemy) = searcher {
            enemy.search = Some(Search {
                centre: pos,
                until: Tick(now.0 + self.search_time.0),
                point: None,
            });
        }
    }

    /// The unit could not make out Control's call.
    pub fn say_again(&mut self, unit: usize) -> ReportKind {
        let gain = self.stress.as_ref().map_or(0, |s| s.say_again);
        self.stress(unit, gain);
        ReportKind::SayAgain
    }

    /// Once per tick: stress from enemies close by and from being cut off, calm
    /// otherwise; trust comes back slowly. A pinned squad that calms down moves on.
    pub fn update_stress(&mut self, now: Tick) -> Outbox {
        let mut out = Outbox::new();
        let Some(spec) = self.stress.clone() else {
            return out;
        };
        let near = spec.near_m.max(0) * 1000;
        for i in 0..self.units.len() {
            if self.units[i].kind != UnitKind::Squad {
                continue;
            }
            let pos = self.units[i].pos;
            let cut_off = self.in_dead_zone(pos);
            let unit = &mut self.units[i];
            if cut_off {
                unit.cut_off_since.get_or_insert(now);
            } else {
                unit.cut_off_since = None;
            }
            let long_cut_off = unit
                .cut_off_since
                .is_some_and(|since| now.0 >= since.0 + Tick::from_secs(spec.cut_off_after_s).0);
            let threatened = self
                .enemies
                .iter()
                .any(|e| e.fighting() && e.pos.distance_to(pos) <= near);
            let mut gain = 0;
            if threatened {
                gain += spec.near_per_s * POINT / Tick::PER_SECOND as u32;
            }
            if long_cut_off {
                gain += spec.cut_off_per_10s * POINT / (10 * Tick::PER_SECOND as u32);
            }
            if gain > 0 {
                unit.stress = (unit.stress + gain * unit.stress_factor / 100).min(STRESS_MAX);
            } else {
                let calm = spec.calm_per_10s * POINT / (10 * Tick::PER_SECOND as u32);
                unit.stress = unit.stress.saturating_sub(calm);
            }
            if now.0 > 0 && now.0.is_multiple_of(Tick::from_secs(60).0) {
                unit.trust = (unit.trust + TRUST_PER_MIN).min(TRUST_START);
            }
            if unit.pinned && unit.stress < TENSE * POINT {
                unit.pinned = false;
                unit.halted = false;
                out.push((i, ReportKind::MovingOn));
            }
        }
        out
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
        if action == Action::Report {
            let unit = &self.units[unit];
            return vec![ReportKind::Sitrep {
                pos: unit.pos,
                moving: unit.is_moving() && unit.is_free(),
                escorting: unit.escorting,
            }];
        }
        // Trust belongs to the human side of the squads: only with a stress model.
        let human = self.stress.is_some() && self.units[unit].kind == UnitKind::Squad;
        if on.is_none()
            && human
            && let Some(doubt) = self.doubts(now, unit, &action)
        {
            return vec![doubt];
        }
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
            None => {
                let u = &mut self.units[unit];
                if human {
                    let countermand = u
                        .last_order
                        .as_ref()
                        .is_some_and(|(at, last)| now.0 < at.0 + COUNTERMAND.0 && *last != action);
                    if countermand {
                        u.trust = u.trust.saturating_sub(COUNTERMAND_COST);
                    }
                    u.last_order = Some((now, action.clone()));
                }
                u.pinned = false;
                out.extend(self.execute(now, unit, action));
            }
        }
        out
    }

    /// With low trust, a squad asks Control to confirm an order before acting on it.
    /// Sending the same order again within a minute confirms it.
    fn doubts(&mut self, now: Tick, unit: usize, action: &Action) -> Option<ReportKind> {
        let u = &mut self.units[unit];
        if u.trust >= DOUBT {
            u.doubt = None;
            return None;
        }
        let confirmed = u
            .doubt
            .as_ref()
            .is_some_and(|(at, a)| a == action && now.0 <= at.0 + CONFIRM_WINDOW.0);
        if confirmed {
            u.doubt = None;
            return None;
        }
        u.doubt = Some((now, action.clone()));
        Some(ReportKind::ConfirmOrder {
            action: action.kind(),
        })
    }

    /// A code word reaches one unit. Squads always confirm it, the drone only when
    /// it has an order for it. The post does not take orders.
    pub fn codeword_for(&mut self, now: Tick, i: usize, word: Codeword) -> Vec<ReportKind> {
        let mut out = Vec::new();
        if word == Codeword::Abort {
            self.aborting = true;
        }
        {
            let unit = &mut self.units[i];
            let order = unit
                .waiting
                .iter()
                .position(|o| o.codeword == word)
                .map(|p| unit.waiting.remove(p));
            let squad = unit.kind == UnitKind::Squad;
            if squad || order.is_some() {
                out.push(ReportKind::CodewordReceived(word));
            }
            if squad {
                unit.pinned = false;
            }
            if word == Codeword::Abort && squad {
                let route = if unit.fallback.is_empty() {
                    self.exfil.iter().map(|(_, _, wp)| wp.clone()).collect()
                } else {
                    unit.fallback.clone()
                };
                unit.waiting.clear();
                unit.securing = None;
                unit.subduing = None;
                unit.halted = false;
                unit.route = route;
                unit.next = 0;
            } else if let Some(order) = order {
                out.extend(self.execute(now, i, order.action));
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
        let target = match &action {
            Action::Subdue(contact) => self.subdue_target(i, *contact),
            _ => Err(SubdueFailure::NotAllowed),
        };
        let approach = self
            .subdue
            .as_ref()
            .map_or(Tick(0), |s| Tick::from_secs(s.approach_s));
        let unit = &mut self.units[i];
        match (unit.kind, action) {
            (UnitKind::Squad, Action::Subdue(contact)) => match target {
                _ if matches!(unit.subduing, Some(Subduing::Detain { .. })) => {
                    vec![ReportKind::SubdueFailed {
                        contact,
                        reason: SubdueFailure::Busy,
                    }]
                }
                Ok(enemy) => {
                    unit.securing = None;
                    unit.subduing = Some(Subduing::Approach {
                        enemy,
                        contact,
                        until: Tick(now.0 + approach.0),
                    });
                    Vec::new()
                }
                Err(reason) => vec![ReportKind::SubdueFailed { contact, reason }],
            },
            (_, Action::Subdue(contact)) => vec![ReportKind::SubdueFailed {
                contact,
                reason: SubdueFailure::NotAllowed,
            }],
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
                unit.call_off_approach();
                Vec::new()
            }
            (_, Action::Resume) => {
                unit.halted = false;
                Vec::new()
            }
            (_, Action::Report) => Vec::new(),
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
                unit.call_off_approach();
                Vec::new()
            }
            (UnitKind::Squad, Action::Secure(name)) => match building.zip(building_pos) {
                Some((b, pos)) if unit.pos.distance_to(pos) <= secure_range => {
                    unit.call_off_approach();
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
    /// `sway` drives the squads' weaving, on its own stream so it never shifts
    /// the marching speeds.
    pub fn advance_units(&mut self, rng: &mut ChaCha8Rng, sway: &mut ChaCha8Rng) -> Outbox {
        let mut out = Outbox::new();
        for i in 0..self.units.len() {
            let unit = &mut self.units[i];
            match unit.kind {
                UnitKind::Post => {}
                UnitKind::Squad => {
                    if unit.strength == 0 {
                        // Out of action: goes nowhere.
                        continue;
                    }
                    let before = unit.pos;
                    if let Some(Subduing::Approach { enemy, .. }) = unit.subduing {
                        // Closing in: straight at the group, which the squad can see.
                        let target = self.enemies[enemy].pos;
                        let gap = unit.pos.distance_to(target) - CLOSE_IN;
                        if gap <= 0 {
                            continue;
                        }
                        let step = unit.speed_this_tick(rng).min(gap);
                        unit.pos = unit.pos.step_towards(target, step).0;
                    } else {
                        if !unit.is_free() || !unit.is_moving() {
                            continue;
                        }
                        let step = unit.speed_this_tick(rng);
                        for r in unit.sway_step(step, sway) {
                            out.push((i, r));
                        }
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

    /// Moves every enemy group one tick along its patrol, or its search.
    pub fn advance_enemies(&mut self, now: Tick) {
        for enemy in &mut self.enemies {
            enemy.advance(now);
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
        let stress_model = self.stress.is_some();
        let contact_stress = self.stress.as_ref().map_or(0, |s| s.new_contact);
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
                if enemy.gone() {
                    // Out of the game: no more reports, and no "lost" either.
                    if let Some(s) = slot {
                        s.visible = false;
                    }
                    continue;
                }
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
                // Stress makes reports vague: a tense squad is further off and
                // often cannot say how many, a shaken one never can.
                let tone = tone_of(unit.stress);
                let error = match tone {
                    Tone::Calm => reliability.max_position_error(),
                    _ => reliability.max_position_error() * 3 / 2,
                };
                let pos = blur(enemy.pos, error, rng);
                let mut strength = estimate_strength(enemy.strength, reliability, rng);
                match tone {
                    Tone::Calm => {}
                    Tone::Tense => {
                        if reliability != Reliability::Confirmed && rng.next_u32().is_multiple_of(2)
                        {
                            strength = None;
                        }
                    }
                    Tone::Shaken => strength = None,
                }
                out.push((
                    i,
                    ReportKind::Contact {
                        contact: label,
                        pos,
                        strength,
                        reliability,
                    },
                ));
                if new {
                    new_contacts.push(label);
                }
            }
            let busy = aborting || unit.escorting || !unit.is_free();
            if unit.kind == UnitKind::Squad {
                for label in new_contacts {
                    stress_unit(unit, stress_model, contact_stress);
                    if busy {
                        continue;
                    }
                    if unit.stress >= SHAKEN * POINT && !unit.pinned {
                        unit.pinned = true;
                        unit.halted = true;
                        out.push((i, ReportKind::TakingCover { contact: label }));
                    } else if let Some(r) = unit.act_on_contact(label) {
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
    /// After an alarm the enemy is alert and notices squads further away. A squad
    /// spotted again while compromised takes stress.
    pub fn detect(&mut self, now: Tick) -> Outbox {
        let mut out = Outbox::new();
        if self.detect_range <= 0 {
            return out;
        }
        let base = if self.alarm.is_some() {
            self.detect_range * (100 + self.alarm_detect_bonus_pct) / 100
        } else {
            self.detect_range
        };
        let again = self.stress.as_ref().map_or(0, |s| s.spotted_again);
        for i in 0..self.units.len() {
            let unit = &self.units[i];
            if unit.kind != UnitKind::Squad {
                continue;
            }
            let range = match unit.pace {
                Pace::Quiet => base / 2,
                Pace::Fast => base,
            } * unit.signature
                / 100;
            let pos = unit.pos;
            // The group a squad is closing in on: the takedown roll decides.
            let target = match unit.subduing {
                Some(Subduing::Approach { enemy, .. }) => Some(enemy),
                _ => None,
            };
            let seen = self.enemies.iter().enumerate().any(|(e, enemy)| {
                enemy.fighting() && target != Some(e) && enemy.pos.distance_to(pos) <= range
            });
            if !seen {
                continue;
            }
            self.raise_alarm(now, pos);
            let unit = &mut self.units[i];
            if !unit.compromised {
                unit.compromised = true;
                unit.last_spotted = Some(now);
                out.push((i, ReportKind::Compromised));
            } else if unit
                .last_spotted
                .is_none_or(|t| now.0 >= t.0 + SPOTTED_AGAIN.0)
            {
                unit.last_spotted = Some(now);
                self.stress(i, again);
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
            let report = if building.objective && self.objective == (Objective::Secured { by: i }) {
                // The squad already has her: it says so again (the first report
                // may have been lost on the radio), instead of "not found".
                ReportKind::ObjectiveSecured { building: name }
            } else if building.objective && self.objective == Objective::Held {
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
                let (objective, pos) = (building.objective, building.pos());
                if !objective {
                    self.raise_alarm(now, pos);
                }
                ReportKind::ObjectiveNotFound { building: name }
            };
            out.push((i, report));
        }
        out
    }

    /// The enemy group behind a contact number, if the squad can take it on:
    /// the mission allows takedowns and the group is within range.
    fn subdue_target(&self, unit: usize, contact: u32) -> Result<usize, SubdueFailure> {
        let Some(spec) = &self.subdue else {
            return Err(SubdueFailure::NotAllowed);
        };
        let pos = self.units[unit].pos;
        self.units
            .iter()
            .find_map(|u| {
                u.sightings
                    .iter()
                    .position(|s| s.is_some_and(|s| s.label == contact))
            })
            .filter(|&e| self.enemies[e].fighting())
            .ok_or(SubdueFailure::NoContact)
            .and_then(|e| {
                if self.enemies[e].pos.distance_to(pos) <= spec.range_m * 1000 {
                    Ok(e)
                } else {
                    Err(SubdueFailure::TooFar)
                }
            })
    }

    /// Chance in percent that a takedown by this squad on this group stays silent.
    pub(crate) fn subdue_chance(&self, spec: &SubdueSpec, unit: usize, enemy: usize) -> i64 {
        let u = &self.units[unit];
        let target = &self.enemies[enemy];
        let support = self
            .units
            .iter()
            .enumerate()
            .filter(|&(j, other)| {
                j != unit
                    && other.kind == UnitKind::Squad
                    && other.pos.distance_to(target.pos) <= spec.range_m * 1000
            })
            .count() as i64;
        let mut chance = spec.chance_pct
            - spec.per_extra_enemy_pct * (i64::from(target.strength) - 1)
            + spec.support_pct * support
            // Experience: a squad that takes 70 % of the stress gets +15.
            + (100 - i64::from(u.stress_factor)) / 2
            + u.subdue_bonus;
        if u.pace == Pace::Quiet {
            chance += spec.quiet_bonus_pct;
        }
        chance -= match tone_of(u.stress) {
            Tone::Calm => 0,
            Tone::Tense => spec.tense_malus_pct,
            Tone::Shaken => spec.shaken_malus_pct,
        };
        chance.clamp(0, 100)
    }

    /// Decides takedowns whose approach is over, ends detaining, and raises the
    /// alarm for escaped enemies and for detained groups another group comes across.
    pub fn resolve_subdue(&mut self, now: Tick, rng: &mut ChaCha8Rng) -> Outbox {
        let mut out = Outbox::new();
        let Some(spec) = self.subdue.clone() else {
            return out;
        };
        for i in 0..self.units.len() {
            match self.units[i].subduing {
                Some(Subduing::Detain { contact, until }) if now >= until => {
                    self.units[i].subduing = None;
                    out.push((i, ReportKind::DetaineesSecured { contact }));
                }
                Some(Subduing::Approach {
                    enemy,
                    contact,
                    until,
                }) if now >= until => {
                    self.units[i].subduing = None;
                    let target = &self.enemies[enemy];
                    let in_range = target.pos.distance_to(self.units[i].pos) <= spec.range_m * 1000;
                    if target.detained || !in_range {
                        out.push((
                            i,
                            ReportKind::SubdueFailed {
                                contact,
                                reason: SubdueFailure::NoContact,
                            },
                        ));
                        continue;
                    }
                    let chance = self.subdue_chance(&spec, i, enemy);
                    let silent = i64::from(rng.next_u32() % 100) < chance;
                    out.extend(self.take_down(now, i, enemy, contact, silent, &spec, rng));
                }
                _ => {}
            }
        }
        let due: Vec<Pos> = self
            .escapes
            .iter()
            .filter(|(at, _)| *at <= now)
            .map(|&(_, pos)| pos)
            .collect();
        self.escapes.retain(|(at, _)| *at > now);
        for pos in due {
            self.raise_alarm(now, pos);
        }
        let range = self.detect_range;
        let found: Vec<usize> = (0..self.enemies.len())
            .filter(|&e| {
                let d = &self.enemies[e];
                d.detained
                    && !d.found
                    && range > 0
                    && self
                        .enemies
                        .iter()
                        .any(|o| !o.detained && o.pos.distance_to(d.pos) <= range)
            })
            .collect();
        for e in found {
            self.enemies[e].found = true;
            let pos = self.enemies[e].pos;
            self.raise_alarm(now, pos);
        }
        out
    }

    /// The outcome of one takedown attempt.
    #[allow(clippy::too_many_arguments)]
    fn take_down(
        &mut self,
        now: Tick,
        i: usize,
        enemy: usize,
        contact: u32,
        silent: bool,
        spec: &SubdueSpec,
        rng: &mut ChaCha8Rng,
    ) -> Vec<(usize, ReportKind)> {
        let mut out = Vec::new();
        let pos = self.enemies[enemy].pos;
        let strength = self.enemies[enemy].strength;
        let squad = self.units[i].callsign.clone();
        if silent {
            // Under stress the squad may miss one of the group: it reports them all.
            let slip_pct = match tone_of(self.units[i].stress) {
                Tone::Calm => 0,
                Tone::Tense => spec.slip_tense_pct,
                Tone::Shaken => spec.slip_shaken_pct,
            };
            let escaped = u32::from(strength >= 2 && rng.next_u32() % 100 < slip_pct);
            if escaped > 0 {
                let min = spec.escape_alarm_min_s;
                let span = spec.escape_alarm_max_s.max(min) - min + 1;
                let delay = Tick::from_secs(min + rng.next_u64() % span);
                self.escapes.push((Tick(now.0 + delay.0), pos));
            }
            let target = &mut self.enemies[enemy];
            target.detained = true;
            target.escaped = escaped;
            let unit = &mut self.units[i];
            unit.pos = pos;
            unit.subduing = Some(Subduing::Detain {
                contact,
                until: Tick(now.0 + Tick::from_secs(spec.detain_s).0),
            });
            self.takedowns.push(Takedown {
                squad,
                contact: format!("C{contact}"),
                at: now,
                result: TakedownResult::Silent {
                    detained: strength - escaped,
                    escaped,
                    reported: strength,
                },
                violation: false,
            });
            out.push((
                i,
                ReportKind::Subdued {
                    contact,
                    detained: strength,
                },
            ));
        } else {
            let was_compromised = self.units[i].compromised;
            let violation = spec.rules == SubdueRules::SilentOnly && !was_compromised;
            if violation {
                self.rule_violations += 1;
            }
            self.raise_alarm(now, pos);
            self.stress(i, spec.failed_stress);
            let unit = &mut self.units[i];
            unit.halted = true;
            out.push((
                i,
                ReportKind::SubdueFailed {
                    contact,
                    reason: SubdueFailure::Loud,
                },
            ));
            if !was_compromised {
                unit.compromised = true;
                unit.last_spotted = Some(now);
                out.push((i, ReportKind::Compromised));
            }
            self.takedowns.push(Takedown {
                squad,
                contact: format!("C{contact}"),
                at: now,
                result: TakedownResult::Loud,
                violation,
            });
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

/// The tone that goes with a stress level.
fn tone_of(stress: u32) -> Tone {
    if stress >= SHAKEN * POINT {
        Tone::Shaken
    } else if stress >= TENSE * POINT {
        Tone::Tense
    } else {
        Tone::Calm
    }
}

/// Adds `points` of stress, scaled by the unit's experience, if the mission has stress.
fn stress_unit(unit: &mut Unit, enabled: bool, points: u32) {
    if enabled && unit.kind == UnitKind::Squad {
        let gain = points * POINT * unit.stress_factor / 100;
        unit.stress = (unit.stress + gain).min(STRESS_MAX);
    }
}

/// Point `k` of the search circle, starting east, counter-clockwise.
fn search_point(centre: Pos, k: usize) -> Pos {
    // cos/sin of k * 45 degrees, in thousandths.
    const UNIT: [(i64, i64); SEARCH_POINTS] = [
        (1000, 0),
        (707, 707),
        (0, 1000),
        (-707, 707),
        (-1000, 0),
        (-707, -707),
        (0, -1000),
        (707, -707),
    ];
    let (c, s) = UNIT[k % SEARCH_POINTS];
    Pos::new(
        centre.x + SEARCH_RADIUS * c / 1000,
        centre.y + SEARCH_RADIUS * s / 1000,
    )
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
            search: None,
            detained: false,
            escaped: 0,
            found: false,
            start_strength: spec.strength,
            wounds: 0,
            routed: false,
            retreat_to: None,
            engaged: false,
            break_pct: 40,
            wait_until: Tick::from_secs(spec.delay_s),
            assault: spec.assault,
        }
    }

    /// Out of the game: detained, wiped out, or broken and gone.
    pub(crate) fn gone(&self) -> bool {
        self.detained
            || self.strength == 0
            || (self.routed && self.retreat_to.is_none_or(|p| p == self.pos))
    }

    /// Can still notice, fight and be taken down.
    pub(crate) fn fighting(&self) -> bool {
        !self.detained && !self.routed && self.strength > 0
    }

    fn advance(&mut self, now: Tick) {
        if self.gone() {
            return;
        }
        if self.routed {
            if let Some(to) = self.retreat_to {
                // Broken groups run: at least walking pace.
                let speed = self.speed.max(150);
                self.pos = self.pos.step_towards(to, speed).0;
            }
            return;
        }
        if self.engaged || now < self.wait_until {
            return;
        }
        if let Some(search) = &mut self.search {
            if now >= search.until {
                self.search = None;
            } else {
                let target = match search.point {
                    None => search.centre,
                    Some(k) => search_point(search.centre, k),
                };
                let (pos, reached) = self.pos.step_towards(target, self.speed);
                self.pos = pos;
                if reached {
                    search.point = Some(search.point.map_or(0, |k| (k + 1) % SEARCH_POINTS));
                }
                return;
            }
        }
        if self.circuit.len() < 2 || self.speed == 0 {
            return;
        }
        if self.assault && self.next >= self.circuit.len() {
            return;
        }
        let (pos, reached) = self.pos.step_towards(self.circuit[self.next], self.speed);
        self.pos = pos;
        if reached {
            self.next += 1;
            if !self.assault {
                self.next %= self.circuit.len();
            }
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

    /// Not tied up securing a building or with a takedown.
    pub fn is_free(&self) -> bool {
        self.securing.is_none() && self.subduing.is_none()
    }

    /// A new order before the squad closes in calls the takedown off.
    /// Detaining cannot be called off.
    fn call_off_approach(&mut self) {
        if matches!(self.subduing, Some(Subduing::Approach { .. })) {
            self.subduing = None;
        }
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

    /// Like `step`, but weaving: `step` mm towards the waypoint plus a sideways
    /// drift of up to `sway_max_pct` of that (70 %: about 35°), which wanders from tick to tick
    /// and is pulled back to the line. Close to the waypoint the drift shrinks,
    /// so the squad still gets there. Progress along the route is the same as
    /// a straight march: the player's dead reckoning stays unbiased.
    fn sway_step(&mut self, step: i64, rng: &mut ChaCha8Rng) -> Vec<ReportKind> {
        if self.sway_max_pct == 0 {
            return self.step(step);
        }
        let limit = step * self.sway_max_pct / 100;
        let noise = (step / SWAY_NOISE_DIV).max(1);
        let draw = i64::from(rng.next_u32()) % (2 * noise + 1) - noise;
        self.sway = (self.sway - self.sway / SWAY_PULL + draw).clamp(-limit, limit);
        let Some(target) = self.target().map(|w| w.pos) else {
            return Vec::new();
        };
        let dist = self.pos.distance_to(target);
        if dist <= step || dist == 0 {
            return self.step(step);
        }
        let side = self.sway.clamp(-dist / 3, dist / 3);
        let (dx, dy) = (target.x - self.pos.x, target.y - self.pos.y);
        self.pos = Pos::new(
            self.pos.x + (dx * step - dy * side) / dist,
            self.pos.y + (dy * step + dx * side) / dist,
        );
        Vec::new()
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
            delay_s: 0,
            assault: false,
        })
    }

    #[test]
    fn enemy_without_patrol_stands_still() {
        let mut e = enemy((5, 5), &[], 1000);
        e.advance(Tick(0));
        assert_eq!(e.pos, Pos::from_metres(5, 5));
    }

    #[test]
    fn patrol_loops_back_to_the_start() {
        // 1 m/s = 100 mm per tick. Out 1 m, back 1 m.
        let mut e = enemy((0, 0), &[(1, 0)], 1000);
        let mut path = Vec::new();
        for _ in 0..25 {
            e.advance(Tick(0));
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
