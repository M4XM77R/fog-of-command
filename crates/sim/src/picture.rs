//! What the player knows. Built from the mission's public data, the plan, the
//! player's own orders and the units' reports, never from the truth.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::catalog::UnitClass;
use crate::command::{Action, ActionKind, Codeword, CodewordOrder, Command};
use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::{Reliability, Source};
use crate::mission::{AreaSpec, IntelClaim, Mission, ReconSpec, SubdueRules};
use crate::plan::{ContactRule, Pace, Plan};
use crate::radio::Speaker;
use crate::report::{Gap, Report, ReportKind, SubdueFailure};

/// Without an acknowledgement this long after an order went out, Control
/// counts it as not received.
pub const ACK_TIMEOUT: Tick = Tick::from_secs(20);

/// What kind of unit a callsign belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Squad,
    Drone,
    Post,
}

/// A named circle on the map (pickup point, no-go zone).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Area {
    pub name: String,
    pub centre: Pos,
    pub radius: i64,
}

impl Area {
    fn from_spec(spec: &AreaSpec) -> Self {
        Self {
            name: spec.name.clone(),
            centre: spec.centre(),
            radius: spec.radius(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseLine {
    pub name: String,
    pub from: Pos,
    pub to: Pos,
}

/// How a squad copes with stress (from the mission's `stress_factor_pct`).
/// The player knows their own people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Experience {
    Veteran,
    Regular,
    Green,
}

impl Experience {
    fn of(stress_factor_pct: u32) -> Self {
        match stress_factor_pct {
            0..=99 => Experience::Veteran,
            100 => Experience::Regular,
            _ => Experience::Green,
        }
    }
}

/// A unit the player commands, as briefed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitBrief {
    pub callsign: String,
    pub kind: UnitKind,
    pub start: Pos,
    /// Squads only.
    pub experience: Option<Experience>,
    /// What the squad is (M8 operations). `None` in the story missions.
    pub class: Option<UnitClass>,
    /// Briefed marching speed in mm per tick (the player knows how fast their units go).
    #[serde(skip)]
    pub speed: i64,
    /// How much the speed may vary, in mm per tick.
    #[serde(skip)]
    pub jitter: i64,
    /// How much the squad weaves off the line, percent of its step
    /// (`Mission::squad_sway_pct`). The player knows their people march unevenly.
    #[serde(skip)]
    pub sway_pct: i64,
    /// How far the unit can see, in mm (briefed).
    #[serde(skip)]
    pub spot_range: i64,
}

/// An informant tip about where the objective is held. May be wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjectiveTip {
    pub id: String,
    pub building: String,
    pub reliability: Reliability,
    /// Ticks from mission start, negative: before.
    pub observed: i64,
}

/// What the player was told before the mission: the map, the units and the
/// intel the plan paid for. Contains no truth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Briefing {
    pub mission: String,
    /// Key of the mission texts in the language file, if any.
    pub text_key: Option<String>,
    /// Values for the placeholders in those texts (generated operations).
    pub text_params: BTreeMap<String, String>,
    /// `Tick(0)`: no time limit.
    pub time_limit: Tick,
    /// Expected time between two position reports. `Tick(0)`: none.
    pub position_report_interval: Tick,
    /// Squads first, then the drone and the post if bought.
    pub units: Vec<UnitBrief>,
    pub buildings: Vec<Waypoint>,
    pub phase_lines: Vec<PhaseLine>,
    pub no_go_zones: Vec<Area>,
    pub exfil: Option<Area>,
    /// Enemy positions from the informant. May be wrong.
    pub intel: Vec<ContactEntry>,
    pub objective_tips: Vec<ObjectiveTip>,
    /// Bought drone flight time.
    pub drone_time: Tick,
    /// One shared channel: calls take airtime and wait their turn.
    pub radio_net: bool,
    /// Known places without radio contact.
    pub dead_zones: Vec<Area>,
    /// Takedowns allowed (M7): the rules and how close a squad must be.
    pub subdue: Option<SubdueBrief>,
    /// The sector to take or hold (M10).
    pub battle: Option<BattleBrief>,
}

/// What the player is told about a battle (M10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BattleBrief {
    pub goal: crate::mission::BattleGoal,
    pub sector: Area,
    pub hold: Tick,
    pub fire_range: i64,
}

/// What the player knows about takedowns: part of the rules of engagement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SubdueBrief {
    pub rules: SubdueRules,
    /// In mm.
    pub range: i64,
}

impl Briefing {
    pub fn new(mission: &Mission, plan: &Plan) -> Self {
        let mut units: Vec<UnitBrief> = mission
            .squads
            .iter()
            .map(|s| UnitBrief {
                callsign: s.callsign.clone(),
                kind: UnitKind::Squad,
                start: s.start.to_pos(),
                experience: Some(Experience::of(s.stress_factor_pct)),
                class: s.class,
                speed: per_tick(s.speed_mm_per_s),
                jitter: per_tick(s.speed_jitter_mm_per_s),
                sway_pct: mission.squad_sway_pct.clamp(0, 90),
                spot_range: s.spot_range_m.max(0) * 1000,
            })
            .collect();
        if let Some(d) = mission
            .drone
            .as_ref()
            .filter(|_| plan.recon.drone_points > 0)
        {
            units.push(UnitBrief {
                callsign: d.callsign.clone(),
                kind: UnitKind::Drone,
                start: d.base.to_pos(),
                experience: None,
                class: None,
                speed: per_tick(d.speed_mm_per_s),
                jitter: 0,
                sway_pct: 0,
                spot_range: d.spot_range_m.max(0) * 1000,
            });
        }
        if let Some((post, site)) = mission
            .observation_post
            .as_ref()
            .and_then(|p| Some((p, p.sites.get(plan.recon.post?)?)))
        {
            units.push(UnitBrief {
                callsign: post.callsign.clone(),
                kind: UnitKind::Post,
                start: site.to_waypoint().pos,
                experience: None,
                class: None,
                speed: 0,
                jitter: 0,
                sway_pct: 0,
                spot_range: post.spot_range_m.max(0) * 1000,
            });
        }
        let mut intel = Vec::new();
        let mut objective_tips = Vec::new();
        for (i, tip) in mission.intel.iter().enumerate() {
            if !plan.knows_tip(mission, i) {
                continue;
            }
            let id = format!("INF{}", i + 1);
            let observed = tip.observed_s * Tick::PER_SECOND as i64;
            match &tip.says {
                IntelClaim::Enemy { pos, strength } => intel.push(ContactEntry {
                    id,
                    source: Source::Informant,
                    pos: pos.to_pos(),
                    strength: *strength,
                    reliability: tip.reliability,
                    uncertainty: tip.reliability.max_position_error(),
                    observed,
                    received: Tick(0),
                    lost: None,
                    detained: None,
                    broken: None,
                    destroyed: None,
                }),
                IntelClaim::ObjectiveIn { building } => objective_tips.push(ObjectiveTip {
                    id,
                    building: building.clone(),
                    reliability: tip.reliability,
                    observed,
                }),
            }
        }
        Self {
            mission: mission.name.clone(),
            text_key: mission.text_key.clone(),
            text_params: mission.text_params.clone(),
            time_limit: mission.time_limit(),
            position_report_interval: mission.position_report_interval(),
            units,
            buildings: mission
                .buildings
                .iter()
                .map(|b| Waypoint {
                    name: b.name.clone(),
                    pos: b.pos(),
                })
                .collect(),
            phase_lines: mission
                .phase_lines
                .iter()
                .map(|l| PhaseLine {
                    name: l.name.clone(),
                    from: l.from.to_pos(),
                    to: l.to.to_pos(),
                })
                .collect(),
            no_go_zones: mission.no_go_zones.iter().map(Area::from_spec).collect(),
            exfil: mission.exfil.as_ref().map(Area::from_spec),
            intel,
            objective_tips,
            drone_time: plan.drone_time(mission),
            radio_net: mission.radio.is_some(),
            dead_zones: mission
                .radio
                .iter()
                .flat_map(|r| r.dead_zones.iter().map(Area::from_spec))
                .collect(),
            subdue: mission.subdue.as_ref().map(|s| SubdueBrief {
                rules: s.rules,
                range: s.range_m * 1000,
            }),
            battle: mission.battle.as_ref().map(|b| BattleBrief {
                goal: b.goal,
                sector: Area::from_spec(&b.sector),
                hold: Tick::from_secs(b.hold_s),
                fire_range: b.fire_range_m * 1000,
            }),
        }
    }
}

/// A tip the player can buy. Its content stays hidden until bought.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TipOffer {
    pub index: usize,
    pub id: String,
    pub cost: u32,
}

/// What recon is on offer (DESIGN.md phase 2). Contains no truth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReconMenu {
    pub budget: ReconSpec,
    /// Paid tips only. Free tips are in the briefing.
    pub tips: Vec<TipOffer>,
    pub post_callsign: Option<String>,
    pub post_sites: Vec<Waypoint>,
    pub post_range: i64,
    pub drone_callsign: Option<String>,
    pub drone_range: i64,
}

impl ReconMenu {
    pub fn new(mission: &Mission) -> Self {
        Self {
            budget: mission.recon,
            tips: mission
                .intel
                .iter()
                .enumerate()
                .filter(|(_, t)| t.cost > 0)
                .map(|(index, t)| TipOffer {
                    index,
                    id: format!("INF{}", index + 1),
                    cost: t.cost,
                })
                .collect(),
            post_callsign: mission
                .observation_post
                .as_ref()
                .map(|p| p.callsign.clone()),
            post_sites: mission
                .observation_post
                .iter()
                .flat_map(|p| p.sites.iter().map(|s| s.to_waypoint()))
                .collect(),
            post_range: mission
                .observation_post
                .as_ref()
                .map_or(0, |p| p.spot_range_m * 1000),
            drone_callsign: mission.drone.as_ref().map(|d| d.callsign.clone()),
            drone_range: mission.drone.as_ref().map_or(0, |d| d.spot_range_m * 1000),
        }
    }
}

/// One enemy contact on the player's map, with where it came from and how old it is.
///
/// Entries are never merged: whether the informant's `INF1` and a unit's `C1`
/// are the same group is for the player to decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContactEntry {
    /// Label on the map: `INF1`, `INF2`, ... for intel, `C1`, `C2`, ... for sightings.
    pub id: String,
    pub source: Source,
    pub pos: Pos,
    /// `None`: strength unknown.
    pub strength: Option<u32>,
    pub reliability: Reliability,
    /// How far off `pos` may be, in mm (follows from `reliability`).
    pub uncertainty: i64,
    /// When it was seen, in ticks from mission start. Negative: before the mission.
    pub observed: i64,
    /// When Control learned about it. `Tick(0)` for briefing intel.
    pub received: Tick,
    /// Set when the unit reported the group out of sight: the tick it was lost.
    pub lost: Option<Tick>,
    /// Set when a squad reported it subdued (M7): the tick of that report.
    /// Whether that is true, only the debrief tells.
    pub detained: Option<Tick>,
    /// Reported broken and running (M10).
    pub broken: Option<Tick>,
    /// Reported destroyed (M10).
    pub destroyed: Option<Tick>,
}

/// The latest report about a building.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildingReport {
    pub source: Source,
    pub persons: Option<u32>,
    pub armed: Option<bool>,
    pub reliability: Reliability,
    pub observed: Tick,
    pub received: Tick,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildingEntry {
    pub name: String,
    pub pos: Pos,
    pub report: Option<BuildingReport>,
}

/// A position as reported by a unit, with the tick of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PositionFix {
    pub tick: Tick,
    pub pos: Pos,
}

/// Where Control believes a unit is now: dead reckoning from the last fix along the
/// route still to go, at the briefed speed. Built only from what the player knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Estimate {
    pub pos: Pos,
    /// How far off the unit may be, in mm. Grows with the time since the last fix.
    pub radius: i64,
}

/// Most extra uncertainty for a weaving squad, in mm.
const SWAY_SPREAD_MAX: i64 = 15_000;

/// Speed in mm/s to mm per tick, as the world uses it.
fn per_tick(mm_per_s: i64) -> i64 {
    mm_per_s.max(0) / Tick::PER_SECOND as i64
}

/// A unit's state as far as the player can tell from acknowledgements and reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportedStatus {
    Moving,
    Halted,
    RouteComplete,
    Securing,
    /// Busy with a takedown: closing in or detaining (M7).
    Subduing,
    /// Drone flies home on its own.
    Returning,
    /// Drone on the ground.
    Grounded,
    /// Observation post.
    Observing,
}

/// What became of Control's last call to a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderState {
    /// Waiting for the channel.
    Waiting,
    /// Sent, no answer yet.
    Sent,
    Acknowledged,
    /// The unit could not make it out.
    SayAgain,
    /// The unit wants it sent again before acting (low trust).
    Confirm,
    /// No answer within `ACK_TIMEOUT`.
    NoAck,
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderStatus {
    pub call: u32,
    pub command: Command,
    pub queued: Tick,
    pub sent: Option<Tick>,
    pub state: OrderState,
}

/// The channel as Control hears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ChannelView {
    /// Who is talking, and until when.
    pub on_air: Option<(Speaker, Tick)>,
    /// Control's own calls waiting for the channel, in order.
    pub outbox: Vec<u32>,
}

/// One unit as the player sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitPicture {
    pub callsign: String,
    pub kind: UnitKind,
    /// The route the player ordered last. Starts as the planned route.
    pub ordered_route: Vec<Waypoint>,
    /// Waypoints of `ordered_route` not yet reported as reached.
    pub remaining_route: Vec<Waypoint>,
    pub last_position: Option<PositionFix>,
    pub reached: Vec<String>,
    pub status: ReportedStatus,
    /// Orders waiting for a code word, as far as Control knows.
    pub waiting: Vec<CodewordOrder>,
    pub fallback: Vec<Waypoint>,
    pub pace: Pace,
    pub on_contact: ContactRule,
    pub compromised: bool,
    /// The squad has the objective with it.
    pub escorting: bool,
    /// Drone: when it reported its launch.
    pub launched: Option<Tick>,
    /// Dead-reckoned position, updated every tick.
    pub estimate: Estimate,
    /// Control's last call to this unit and what became of it.
    pub last_order: Option<OrderStatus>,
    /// Fighting strength in percent as last reported (M10).
    pub strength: u32,
    #[serde(skip)]
    start: Pos,
    #[serde(skip)]
    halted: bool,
    #[serde(skip)]
    route_complete: bool,
    #[serde(skip)]
    securing: bool,
    #[serde(skip)]
    subduing: bool,
    #[serde(skip)]
    airborne: bool,
    #[serde(skip)]
    returning: bool,
}

/// One line of the radio log: an order sent by the player or a report received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RadioEntry {
    /// Control gave a call (it goes on air when the channel is free).
    Order {
        tick: Tick,
        call: u32,
        command: Command,
    },
    /// Control took a waiting call back.
    Withdrawn {
        tick: Tick,
        call: u32,
    },
    Report(Report),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerPicture {
    briefing: Briefing,
    units: Vec<UnitPicture>,
    /// Briefing intel first, then the units' contacts in the order first reported.
    contacts: Vec<ContactEntry>,
    buildings: Vec<BuildingEntry>,
    /// A squad reported the objective secured.
    objective_secured: bool,
    channel: ChannelView,
    /// Sent separately to the UI, it grows during the whole mission.
    #[serde(skip)]
    radio_log: Vec<RadioEntry>,
}

impl PlayerPicture {
    pub fn new(briefing: Briefing, plan: &Plan) -> Self {
        let units = briefing
            .units
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let squad = plan.squads.get(i).filter(|_| u.kind == UnitKind::Squad);
                let route = squad.map_or(Vec::new(), |s| s.route.clone());
                UnitPicture {
                    callsign: u.callsign.clone(),
                    kind: u.kind,
                    route_complete: route.is_empty(),
                    ordered_route: route.clone(),
                    remaining_route: route,
                    // The post's place is known: the player chose it.
                    last_position: (u.kind == UnitKind::Post).then_some(PositionFix {
                        tick: Tick(0),
                        pos: u.start,
                    }),
                    reached: Vec::new(),
                    status: ReportedStatus::Moving,
                    waiting: squad.map_or(Vec::new(), |s| s.on_codeword.clone()),
                    fallback: squad.map_or(Vec::new(), |s| s.fallback.clone()),
                    pace: squad.map_or(Pace::Fast, |s| s.pace),
                    on_contact: squad.map_or(ContactRule::Continue, |s| s.on_contact),
                    compromised: false,
                    escorting: false,
                    launched: None,
                    estimate: Estimate {
                        pos: u.start,
                        radius: 0,
                    },
                    last_order: None,
                    strength: 100,
                    start: u.start,
                    halted: false,
                    securing: false,
                    subduing: false,
                    airborne: false,
                    returning: false,
                }
            })
            .collect();
        let mut picture = Self {
            contacts: briefing.intel.clone(),
            buildings: briefing
                .buildings
                .iter()
                .map(|b| BuildingEntry {
                    name: b.name.clone(),
                    pos: b.pos,
                    report: None,
                })
                .collect(),
            briefing,
            units,
            objective_secured: false,
            channel: ChannelView::default(),
            radio_log: Vec::new(),
        };
        for u in &mut picture.units {
            u.update_status();
        }
        picture
    }

    fn unit_mut(&mut self, callsign: &str) -> Option<&mut UnitPicture> {
        self.units.iter_mut().find(|u| u.callsign == callsign)
    }

    /// Records a call the player gave. The player knows their own orders.
    pub fn note_order(&mut self, tick: Tick, call: u32, command: &Command) {
        let status = OrderStatus {
            call,
            command: command.clone(),
            queued: tick,
            sent: None,
            state: OrderState::Waiting,
        };
        match command {
            Command::Order { to, .. } => {
                if let Some(unit) = self.unit_mut(to) {
                    unit.last_order = Some(status);
                }
            }
            Command::Codeword { word } => {
                // Control expects an answer from every unit with an order for the
                // word, and from all squads for Abort.
                let concerned = |u: &UnitPicture| {
                    (*word == Codeword::Abort && u.kind == UnitKind::Squad)
                        || u.waiting.iter().any(|o| o.codeword == *word)
                };
                for unit in self.units.iter_mut().filter(|u| concerned(u)) {
                    unit.last_order = Some(status.clone());
                }
            }
            Command::Withdraw { .. } => {}
        }
        if let Command::Order { to, action, on } = command
            && let Some(unit) = self.unit_mut(to)
        {
            match (on, action) {
                (Some(codeword), _) => {
                    unit.waiting.retain(|o| o.codeword != *codeword);
                    unit.waiting.push(CodewordOrder {
                        codeword: *codeword,
                        action: action.clone(),
                    });
                }
                (None, Action::SetRoute(route)) if unit.kind != UnitKind::Post => {
                    unit.set_route(route.clone());
                }
                _ => {}
            }
        }
        self.radio_log.push(RadioEntry::Order {
            tick,
            call,
            command: command.clone(),
        });
    }

    /// Control's call went out over the air.
    pub fn note_sent(&mut self, tick: Tick, call: u32) {
        for unit in &mut self.units {
            if let Some(o) = unit.last_order.as_mut().filter(|o| o.call == call) {
                o.sent = Some(tick);
                o.state = OrderState::Sent;
            }
        }
    }

    /// Control took a waiting call back.
    pub fn note_withdrawn(&mut self, tick: Tick, call: u32) {
        for unit in &mut self.units {
            if let Some(o) = unit.last_order.as_mut().filter(|o| o.call == call) {
                o.state = OrderState::Withdrawn;
            }
        }
        self.radio_log.push(RadioEntry::Withdrawn { tick, call });
    }

    pub(crate) fn set_channel(&mut self, channel: ChannelView) {
        self.channel = channel;
    }

    pub fn channel(&self) -> &ChannelView {
        &self.channel
    }

    /// Takes in a report. Parts lost to interference (`Report::gaps`) are left out:
    /// a contact without position is put near the sender, as far as it can see.
    pub fn apply(&mut self, report: &Report) {
        let exfil = self.briefing.exfil.as_ref().map(|e| Waypoint {
            name: e.name.clone(),
            pos: e.centre,
        });
        let source = Source::Unit {
            callsign: report.from.clone(),
        };
        let sender = self
            .units
            .iter()
            .zip(&self.briefing.units)
            .find(|(u, _)| u.callsign == report.from)
            .map(|(u, b)| (u.estimate, b.spot_range));
        match &report.kind {
            ReportKind::Contact {
                contact,
                pos,
                strength,
                reliability,
            } => {
                let id = format!("C{contact}");
                let existing = self.contacts.iter().position(|c| c.id == id);
                let (pos, uncertainty) = match (report.missing(Gap::Position), existing, sender) {
                    (false, _, _) => (*pos, reliability.max_position_error()),
                    (true, Some(i), _) => (self.contacts[i].pos, self.contacts[i].uncertainty),
                    (true, None, Some((estimate, range))) => {
                        (estimate.pos, estimate.radius + range)
                    }
                    (true, None, None) => (*pos, i64::MAX / 4),
                };
                let entry = ContactEntry {
                    id,
                    source,
                    pos,
                    strength: *strength,
                    reliability: *reliability,
                    uncertainty,
                    observed: report.tick.0 as i64,
                    received: report.received,
                    lost: None,
                    detained: None,
                    broken: existing.and_then(|i| self.contacts[i].broken),
                    destroyed: existing.and_then(|i| self.contacts[i].destroyed),
                };
                match existing {
                    Some(i) => self.contacts[i] = entry,
                    None => self.contacts.push(entry),
                }
            }
            ReportKind::ContactLost { contact } => {
                let id = format!("C{contact}");
                if let Some(entry) = self.contacts.iter_mut().find(|c| c.id == id) {
                    entry.lost = Some(report.tick);
                }
            }
            ReportKind::Subdued { contact, .. } => {
                let id = format!("C{contact}");
                if let Some(entry) = self.contacts.iter_mut().find(|c| c.id == id) {
                    entry.detained = Some(report.tick);
                }
            }
            ReportKind::EnemyBroken { contact } | ReportKind::EnemyDestroyed { contact } => {
                let id = format!("C{contact}");
                let destroyed = matches!(report.kind, ReportKind::EnemyDestroyed { .. });
                if let Some(entry) = self.contacts.iter_mut().find(|c| c.id == id) {
                    if destroyed {
                        entry.destroyed = Some(report.tick);
                    } else {
                        entry.broken = Some(report.tick);
                    }
                }
            }
            ReportKind::Building {
                building,
                persons,
                armed,
                reliability,
            } => {
                if let Some(entry) = self.buildings.iter_mut().find(|b| &b.name == building) {
                    entry.report = Some(BuildingReport {
                        source,
                        persons: *persons,
                        armed: *armed,
                        reliability: *reliability,
                        observed: report.tick,
                        received: report.received,
                    });
                }
            }
            ReportKind::ObjectiveSecured { .. }
            | ReportKind::Sitrep {
                escorting: true, ..
            } => self.objective_secured = true,
            _ => {}
        }
        if let Some(unit) = self.unit_mut(&report.from) {
            unit.apply(report, exfil);
            unit.answer(report);
        }
        self.radio_log.push(RadioEntry::Report(report.clone()));
    }

    pub fn briefing(&self) -> &Briefing {
        &self.briefing
    }

    /// Moves every unit's dead-reckoned position on to `now`, and marks orders
    /// without an answer for too long.
    pub fn update_estimates(&mut self, now: Tick) {
        for (unit, brief) in self.units.iter_mut().zip(&self.briefing.units) {
            unit.estimate = unit.estimate_at(now, brief);
            if let Some(o) = &mut unit.last_order {
                let overdue = o.sent.is_some_and(|s| now.0 >= s.0 + ACK_TIMEOUT.0);
                if o.state == OrderState::Sent && overdue {
                    o.state = OrderState::NoAck;
                }
            }
        }
    }

    pub fn units(&self) -> &[UnitPicture] {
        &self.units
    }

    pub fn unit(&self, callsign: &str) -> Option<&UnitPicture> {
        self.units.iter().find(|u| u.callsign == callsign)
    }

    /// Every enemy contact the player knows of: briefing intel, then sightings.
    pub fn contacts(&self) -> &[ContactEntry] {
        &self.contacts
    }

    pub fn buildings(&self) -> &[BuildingEntry] {
        &self.buildings
    }

    pub fn objective_secured(&self) -> bool {
        self.objective_secured
    }

    /// Every order sent and report received so far, in order.
    pub fn radio_log(&self) -> &[RadioEntry] {
        &self.radio_log
    }
}

impl UnitPicture {
    fn set_route(&mut self, route: Vec<Waypoint>) {
        self.ordered_route = route.clone();
        self.remaining_route = route;
    }

    /// Last reported position and when it was reported.
    pub fn last_position(&self) -> Option<(Tick, Pos)> {
        self.last_position.map(|f| (f.tick, f.pos))
    }

    fn fix(&mut self, tick: Tick, pos: Pos) {
        self.last_position = Some(PositionFix { tick, pos });
    }

    /// What the unit now does because of an order it confirmed.
    fn start(&mut self, action: &Action) {
        match action {
            Action::Halt => {
                self.halted = true;
                self.securing = false;
                self.subduing = false;
            }
            Action::Resume => self.halted = false,
            Action::SetRoute(route) => {
                self.set_route(route.clone());
                self.route_complete = route.is_empty();
                self.securing = false;
                self.subduing = false;
            }
            Action::Secure(_) => self.securing = true,
            Action::Subdue(_) => self.subduing = true,
            Action::Report => {}
        }
    }

    /// Matches an answer to Control's last call.
    fn answer(&mut self, report: &Report) {
        let Some(order) = &mut self.last_order else {
            return;
        };
        if !matches!(order.state, OrderState::Sent | OrderState::NoAck) {
            return;
        }
        let answered = match (&order.command, &report.kind) {
            (Command::Order { action, on, .. }, ReportKind::Acknowledged { action: a, on: o }) => {
                action.kind() == *a && on == o
            }
            (Command::Order { action, .. }, ReportKind::Sitrep { .. }) => *action == Action::Report,
            (Command::Codeword { word }, ReportKind::CodewordReceived(w)) => word == w,
            _ => false,
        };
        order.state = match &report.kind {
            _ if answered => OrderState::Acknowledged,
            ReportKind::SayAgain => OrderState::SayAgain,
            ReportKind::ConfirmOrder { .. } => OrderState::Confirm,
            _ => return,
        };
    }

    fn apply(&mut self, report: &Report, exfil: Option<Waypoint>) {
        let no_pos = report.missing(Gap::Position);
        match &report.kind {
            ReportKind::Position(pos) => {
                if !no_pos {
                    self.fix(report.tick, *pos);
                }
            }
            ReportKind::WaypointReached { .. } if report.missing(Gap::Name) => {
                // Which one? Without the name, Control cannot tell how far it got.
            }
            ReportKind::WaypointReached { waypoint, pos } => {
                if !no_pos {
                    self.fix(report.tick, *pos);
                }
                self.reached.push(waypoint.clone());
                // Units report waypoints in route order.
                if self
                    .remaining_route
                    .first()
                    .is_some_and(|w| &w.name == waypoint)
                {
                    self.remaining_route.remove(0);
                }
            }
            ReportKind::RouteComplete => self.route_complete = true,
            ReportKind::Acknowledged { action, on: None } => match action {
                ActionKind::SetRoute => {
                    self.route_complete = self.ordered_route.is_empty();
                    self.securing = false;
                    self.subduing = false;
                }
                ActionKind::Halt => {
                    self.halted = true;
                    self.securing = false;
                    self.subduing = false;
                }
                ActionKind::Resume => self.halted = false,
                ActionKind::Secure => self.securing = true,
                ActionKind::Subdue => self.subduing = true,
                ActionKind::Report => {}
            },
            ReportKind::Acknowledged { on: Some(_), .. } => {}
            ReportKind::CodewordReceived(Codeword::Abort) if self.kind == UnitKind::Squad => {
                let route = if self.fallback.is_empty() {
                    exfil.into_iter().collect()
                } else {
                    self.fallback.clone()
                };
                self.waiting.clear();
                self.halted = false;
                self.start(&Action::SetRoute(route));
            }
            ReportKind::CodewordReceived(word) => {
                if let Some(p) = self.waiting.iter().position(|o| o.codeword == *word) {
                    let order = self.waiting.remove(p);
                    self.start(&order.action);
                }
            }
            ReportKind::OnContact { retreat_to, .. } => match retreat_to {
                Some(wp) => {
                    self.halted = false;
                    self.start(&Action::SetRoute(vec![wp.clone()]));
                }
                None => self.halted = true,
            },
            ReportKind::Compromised => self.compromised = true,
            ReportKind::ObjectiveSecured { .. } => {
                self.securing = false;
                self.escorting = true;
            }
            ReportKind::ObjectiveNotFound { .. } | ReportKind::SecureFailed { .. } => {
                self.securing = false;
            }
            ReportKind::Subdued { .. } => self.subduing = true,
            ReportKind::DetaineesSecured { .. } => self.subduing = false,
            ReportKind::SubdueFailed { reason, .. } => {
                self.subduing = false;
                if *reason == SubdueFailure::Loud {
                    self.halted = true;
                }
            }
            ReportKind::DroneLaunched => {
                self.airborne = true;
                self.launched = Some(report.tick);
                self.route_complete = self.ordered_route.is_empty();
            }
            ReportKind::DroneReturning => {
                self.returning = true;
                self.remaining_route.clear();
            }
            ReportKind::DroneLanded => {
                self.airborne = false;
                self.returning = false;
                self.remaining_route.clear();
            }
            ReportKind::Sitrep {
                pos,
                moving,
                escorting,
            } => {
                if *escorting {
                    self.escorting = true;
                    self.securing = false;
                }
                if !no_pos {
                    self.fix(report.tick, *pos);
                }
                if *moving {
                    self.halted = false;
                } else if !self.securing && !self.subduing && !self.route_complete {
                    self.halted = true;
                }
            }
            ReportKind::TakingCover { .. } => self.halted = true,
            ReportKind::MovingOn => self.halted = false,
            ReportKind::Casualties { strength } => self.strength = *strength,
            ReportKind::FallingBack { strength } => {
                self.strength = *strength;
                self.halted = false;
                let start = Waypoint {
                    name: "Start".into(),
                    pos: self.start,
                };
                self.start(&Action::SetRoute(vec![start]));
            }
            ReportKind::OutOfAction => {
                self.strength = 0;
                self.halted = true;
                self.remaining_route.clear();
            }
            ReportKind::UnderFire { .. }
            | ReportKind::EnemyBroken { .. }
            | ReportKind::EnemyDestroyed { .. }
            | ReportKind::SectorClear
            | ReportKind::Contact { .. }
            | ReportKind::ContactLost { .. }
            | ReportKind::PhaseLine { .. }
            | ReportKind::Building { .. }
            | ReportKind::DroneUnavailable
            | ReportKind::SayAgain
            | ReportKind::ConfirmOrder { .. }
            | ReportKind::Unreadable => {}
        }
        self.update_status();
    }

    /// Dead reckoning: a unit believed to be moving goes on along its remaining
    /// route at the briefed speed (70 % when quiet) since its last fix. The radius is
    /// the worst-case speed deviation over that time, at most the distance assumed.
    fn estimate_at(&self, now: Tick, brief: &UnitBrief) -> Estimate {
        let (since, from) = self
            .last_position
            .map_or((Tick(0), brief.start), |f| (f.tick, f.pos));
        let path: Vec<Pos> = match self.status {
            ReportedStatus::Moving => self.remaining_route.iter().map(|w| w.pos).collect(),
            ReportedStatus::Returning => vec![brief.start],
            ReportedStatus::Grounded => {
                return Estimate {
                    pos: brief.start,
                    radius: 0,
                };
            }
            _ => Vec::new(),
        };
        let quiet = self.kind == UnitKind::Squad && self.pace == Pace::Quiet;
        let scale = |v: i64| if quiet { v * 7 / 10 } else { v };
        let elapsed = now.0.saturating_sub(since.0) as i64;
        let mut pos = from;
        let mut left = scale(brief.speed) * elapsed;
        let mut travelled = 0;
        for target in path {
            if left <= 0 {
                break;
            }
            let (next, arrived) = pos.step_towards(target, left);
            let step = pos.distance_to(next);
            left -= step;
            travelled += step;
            pos = next;
            if !arrived {
                break;
            }
        }
        // Weaving squads drift off the line: about a quarter of their sway
        // share of the way since the fix, at most `SWAY_SPREAD_MAX`.
        let sway = (travelled * brief.sway_pct / 400).min(SWAY_SPREAD_MAX);
        Estimate {
            pos,
            radius: (scale(brief.jitter) * elapsed).min(travelled) + sway,
        }
    }

    fn update_status(&mut self) {
        self.status = match self.kind {
            UnitKind::Post => ReportedStatus::Observing,
            UnitKind::Drone if !self.airborne => ReportedStatus::Grounded,
            UnitKind::Drone if self.returning => ReportedStatus::Returning,
            _ if self.securing => ReportedStatus::Securing,
            _ if self.subduing => ReportedStatus::Subduing,
            _ if self.halted => ReportedStatus::Halted,
            _ if self.route_complete => ReportedStatus::RouteComplete,
            _ => ReportedStatus::Moving,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Mission;

    const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

    fn mission() -> Mission {
        Mission::from_json(
            r#"{ "name": "t", "position_report_interval_s": 5,
                 "squads": [{ "callsign": "Eagle", "start": { "x_m": 0, "y_m": 0 },
                              "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0,
                              "route": [{ "name": "Blue", "x_m": 5, "y_m": 0 }] }],
                 "intel": [{ "reliability": "probable", "observed_s": -60,
                             "says": { "type": "enemy", "pos": { "x_m": 9, "y_m": 9 }, "strength": 3 } }],
                 "buildings": [{ "name": "Barn", "x_m": 9, "y_m": 0, "guards": 2 }] }"#,
        )
        .unwrap()
    }

    fn picture() -> PlayerPicture {
        let m = mission();
        let plan = Plan::suggested(&m);
        PlayerPicture::new(Briefing::new(&m, &plan), &plan)
    }

    fn report(tick: u64, kind: ReportKind) -> Report {
        Report {
            from: "Eagle".into(),
            tick: Tick(tick),
            received: Tick(tick),
            kind,
            tone: crate::report::Tone::Calm,
            gaps: Vec::new(),
        }
    }

    fn contact(n: u32, x: i64, reliability: Reliability) -> ReportKind {
        ReportKind::Contact {
            contact: n,
            pos: Pos::new(x, 0),
            strength: None,
            reliability,
        }
    }

    fn ack(action: ActionKind) -> ReportKind {
        ReportKind::Acknowledged { action, on: None }
    }

    fn estimate(p: &PlayerPicture) -> Estimate {
        p.units()[0].estimate
    }

    #[test]
    fn estimate_follows_the_route_at_the_briefed_speed() {
        let mut p = picture();
        p.update_estimates(Tick(20));
        assert_eq!(
            estimate(&p),
            Estimate {
                pos: Pos::new(2000, 0),
                radius: 0
            }
        );
        // Stops at the end of the route.
        p.update_estimates(Tick(80));
        assert_eq!(estimate(&p).pos, Pos::new(5000, 0));
    }

    #[test]
    fn estimate_starts_again_from_each_fix() {
        let mut p = picture();
        p.apply(&report(10, ReportKind::Position(Pos::new(1500, 0))));
        p.update_estimates(Tick(20));
        assert_eq!(estimate(&p).pos, Pos::new(2500, 0));
    }

    #[test]
    fn halted_unit_stays_at_its_fix() {
        let mut p = picture();
        p.apply(&report(10, ReportKind::Position(Pos::new(1500, 0))));
        p.apply(&report(10, ack(ActionKind::Halt)));
        p.update_estimates(Tick(40));
        assert_eq!(
            estimate(&p),
            Estimate {
                pos: Pos::new(1500, 0),
                radius: 0
            }
        );
    }

    #[test]
    fn quiet_squad_is_slower_and_uncertainty_grows() {
        let mut m = mission();
        m.squads[0].speed_jitter_mm_per_s = 200;
        let mut plan = Plan::suggested(&m);
        plan.squads[0].pace = Pace::Quiet;
        let mut p = PlayerPicture::new(Briefing::new(&m, &plan), &plan);
        p.update_estimates(Tick(20));
        // 70 % of 100 mm per tick; jitter 20 mm per tick, also at 70 %.
        assert_eq!(
            estimate(&p),
            Estimate {
                pos: Pos::new(1400, 0),
                radius: 280
            }
        );
    }

    #[test]
    fn briefing_shows_only_free_and_bought_tips() {
        let m = Mission::from_json(NACHTLICHT).unwrap();
        let mut plan = Plan::suggested(&m);
        let briefing = Briefing::new(&m, &plan);
        assert!(briefing.intel.is_empty());
        assert_eq!(briefing.objective_tips.len(), 1);
        assert_eq!(briefing.objective_tips[0].building, "House");
        plan.recon.tips = vec![1];
        let briefing = Briefing::new(&m, &plan);
        assert_eq!(briefing.intel.len(), 1);
        assert_eq!(briefing.intel[0].id, "INF2", "ids follow the mission order");
        let menu = ReconMenu::new(&m);
        assert_eq!(menu.tips.len(), 2);
        assert_eq!(menu.post_sites.len(), 2);
    }

    #[test]
    fn bought_drone_and_post_become_units() {
        let m = Mission::from_json(NACHTLICHT).unwrap();
        let mut plan = Plan::suggested(&m);
        let kinds = |plan: &Plan| -> Vec<UnitKind> {
            Briefing::new(&m, plan)
                .units
                .iter()
                .map(|u| u.kind)
                .collect()
        };
        assert_eq!(kinds(&plan), [UnitKind::Squad, UnitKind::Squad]);
        plan.recon.drone_points = 1;
        plan.recon.post = Some(1);
        assert_eq!(
            kinds(&plan),
            [
                UnitKind::Squad,
                UnitKind::Squad,
                UnitKind::Drone,
                UnitKind::Post
            ]
        );
        let picture = PlayerPicture::new(Briefing::new(&m, &plan), &plan);
        assert_eq!(picture.units()[2].status, ReportedStatus::Grounded);
        assert_eq!(picture.units()[3].status, ReportedStatus::Observing);
        assert!(
            picture.units()[3].last_position().is_some(),
            "the post's place is known"
        );
    }

    #[test]
    fn briefing_intel_is_known_from_the_start() {
        let p = picture();
        assert_eq!(p.contacts(), p.briefing().intel.as_slice());
        assert_eq!(p.contacts()[0].observed, -600);
        assert_eq!(p.buildings()[0].report, None);
    }

    #[test]
    fn contact_reports_add_and_update_entries_without_touching_intel() {
        let mut p = picture();
        let mut late = report(40, contact(1, 7000, Reliability::Unclear));
        late.received = Tick(95);
        p.apply(&late);
        assert_eq!(p.contacts().len(), 2);
        let c1 = &p.contacts()[1];
        assert_eq!(c1.id, "C1");
        assert_eq!(
            c1.source,
            Source::Unit {
                callsign: "Eagle".into()
            }
        );
        assert_eq!((c1.observed, c1.received), (40, Tick(95)));

        p.apply(&report(100, contact(1, 6000, Reliability::Confirmed)));
        p.apply(&report(101, contact(2, 1000, Reliability::Probable)));
        let ids: Vec<&str> = p.contacts().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["INF1", "C1", "C2"]);
        assert_eq!(p.contacts()[1].pos, Pos::new(6000, 0));
        assert_eq!(
            p.contacts()[0],
            p.briefing().intel[0],
            "intel stays as told"
        );
    }

    #[test]
    fn lost_contacts_keep_their_last_known_position() {
        let mut p = picture();
        p.apply(&report(10, contact(1, 7000, Reliability::Probable)));
        p.apply(&report(30, ReportKind::ContactLost { contact: 1 }));
        let c1 = &p.contacts()[1];
        assert_eq!((c1.pos, c1.lost), (Pos::new(7000, 0), Some(Tick(30))));
        p.apply(&report(50, contact(1, 8000, Reliability::Probable)));
        assert_eq!(p.contacts()[1].lost, None, "seen again");
    }

    #[test]
    fn status_follows_acknowledgements_and_reports() {
        let mut p = picture();
        let status = |p: &PlayerPicture| p.units()[0].status;
        assert_eq!(status(&p), ReportedStatus::Moving);
        p.apply(&report(1, ack(ActionKind::Halt)));
        assert_eq!(status(&p), ReportedStatus::Halted);
        p.apply(&report(2, ack(ActionKind::SetRoute)));
        assert_eq!(status(&p), ReportedStatus::Halted, "new route keeps halt");
        p.apply(&report(3, ack(ActionKind::Resume)));
        assert_eq!(status(&p), ReportedStatus::Moving);
        p.apply(&report(4, ReportKind::RouteComplete));
        assert_eq!(status(&p), ReportedStatus::RouteComplete);
        p.apply(&report(5, ack(ActionKind::Secure)));
        assert_eq!(status(&p), ReportedStatus::Securing);
        p.apply(&report(
            6,
            ReportKind::ObjectiveNotFound {
                building: "Barn".into(),
            },
        ));
        assert_eq!(status(&p), ReportedStatus::RouteComplete);
        p.apply(&report(7, ReportKind::Compromised));
        assert!(p.units()[0].compromised);
    }

    #[test]
    fn orders_update_the_ordered_route_and_the_radio_log() {
        let mut p = picture();
        let route = vec![Waypoint {
            name: "P1".into(),
            pos: Pos::new(1000, 2000),
        }];
        let order = Command::order("Eagle", Action::SetRoute(route.clone()));
        p.note_order(Tick(7), 0, &order);
        assert_eq!(p.units()[0].ordered_route, route);
        assert_eq!(
            p.units()[0].last_position(),
            None,
            "an order is not a report"
        );
        assert_eq!(
            p.radio_log(),
            [RadioEntry::Order {
                tick: Tick(7),
                call: 0,
                command: order
            }]
        );
    }

    #[test]
    fn building_reports_fill_the_building_entry() {
        let mut p = picture();
        p.apply(&report(
            20,
            ReportKind::Building {
                building: "Barn".into(),
                persons: Some(2),
                armed: Some(true),
                reliability: Reliability::Confirmed,
            },
        ));
        let entry = p.buildings()[0].report.as_ref().unwrap();
        assert_eq!((entry.persons, entry.armed), (Some(2), Some(true)));
    }

    /// Pins the JSON shape the UI relies on (`src/lib/types.ts`).
    #[test]
    fn json_shape_matches_the_ui_types() {
        let mut p = picture();
        p.apply(&report(
            50,
            ReportKind::WaypointReached {
                waypoint: "Blue".into(),
                pos: Pos::new(5000, 0),
            },
        ));
        p.apply(&report(60, contact(1, 7000, Reliability::Unclear)));
        p.apply(&report(70, ReportKind::ContactLost { contact: 1 }));
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            concat!(
                r#"{"briefing":{"mission":"t","text_key":null,"text_params":{},"time_limit":0,"position_report_interval":50,"#,
                r#""units":[{"callsign":"Eagle","kind":"squad","start":{"x":0,"y":0},"experience":"regular","class":null}],"#,
                r#""buildings":[{"name":"Barn","pos":{"x":9000,"y":0}}],"phase_lines":[],"no_go_zones":[],"exfil":null,"#,
                r#""intel":[{"id":"INF1","source":{"type":"informant"},"pos":{"x":9000,"y":9000},"#,
                r#""strength":3,"reliability":"probable","uncertainty":10000,"observed":-600,"received":0,"lost":null,"detained":null,"broken":null,"destroyed":null}],"#,
                r#""objective_tips":[],"drone_time":0,"radio_net":false,"dead_zones":[],"subdue":null,"battle":null},"#,
                r#""units":[{"callsign":"Eagle","kind":"squad","ordered_route":[{"name":"Blue","pos":{"x":5000,"y":0}}],"#,
                r#""remaining_route":[],"last_position":{"tick":50,"pos":{"x":5000,"y":0}},"reached":["Blue"],"#,
                r#""status":"moving","waiting":[],"fallback":[],"pace":"fast","on_contact":"continue","#,
                r#""compromised":false,"escorting":false,"launched":null,"#,
                r#""estimate":{"pos":{"x":0,"y":0},"radius":0},"last_order":null,"strength":100}],"#,
                r#""contacts":[{"id":"INF1","source":{"type":"informant"},"pos":{"x":9000,"y":9000},"strength":3,"#,
                r#""reliability":"probable","uncertainty":10000,"observed":-600,"received":0,"lost":null,"detained":null,"broken":null,"destroyed":null},"#,
                r#"{"id":"C1","source":{"type":"unit","callsign":"Eagle"},"pos":{"x":7000,"y":0},"strength":null,"#,
                r#""reliability":"unclear","uncertainty":25000,"observed":60,"received":60,"lost":70,"detained":null,"broken":null,"destroyed":null}],"#,
                r#""buildings":[{"name":"Barn","pos":{"x":9000,"y":0},"report":null}],"objective_secured":false,"channel":{"on_air":null,"outbox":[]}}"#
            )
        );

        let entries = [
            RadioEntry::Order {
                tick: Tick(3),
                call: 0,
                command: Command::Codeword {
                    word: Codeword::Anchor,
                },
            },
            RadioEntry::Report(report(
                4,
                ReportKind::Acknowledged {
                    action: ActionKind::Halt,
                    on: Some(Codeword::Heron),
                },
            )),
            RadioEntry::Report(report(5, ReportKind::Position(Pos::new(1, -2)))),
            RadioEntry::Report(report(6, ReportKind::RouteComplete)),
            RadioEntry::Report(report(
                7,
                ReportKind::OnContact {
                    rule: ContactRule::Evade,
                    contact: 2,
                    retreat_to: None,
                },
            )),
            RadioEntry::Report(report(
                8,
                ReportKind::SecureFailed {
                    building: "Barn".into(),
                    reason: crate::report::SecureFailure::Outnumbered,
                },
            )),
        ];
        assert_eq!(
            serde_json::to_string(&entries).unwrap(),
            concat!(
                r#"[{"type":"order","tick":3,"call":0,"command":{"type":"codeword","word":"anchor"}},"#,
                r#"{"type":"report","from":"Eagle","tick":4,"received":4,"kind":{"type":"acknowledged","data":{"action":"halt","on":"heron"}},"tone":"calm","gaps":[]},"#,
                r#"{"type":"report","from":"Eagle","tick":5,"received":5,"kind":{"type":"position","data":{"x":1,"y":-2}},"tone":"calm","gaps":[]},"#,
                r#"{"type":"report","from":"Eagle","tick":6,"received":6,"kind":{"type":"route_complete"},"tone":"calm","gaps":[]},"#,
                r#"{"type":"report","from":"Eagle","tick":7,"received":7,"kind":{"type":"on_contact","data":{"rule":"evade","contact":2,"retreat_to":null}},"tone":"calm","gaps":[]},"#,
                r#"{"type":"report","from":"Eagle","tick":8,"received":8,"kind":{"type":"secure_failed","data":{"building":"Barn","reason":"outnumbered"}},"tone":"calm","gaps":[]}]"#
            )
        );
    }

    fn garbled(tick: u64, mut kind: ReportKind, gaps: &[Gap]) -> Report {
        for &g in gaps {
            kind.blank(g);
        }
        Report {
            gaps: gaps.to_vec(),
            ..report(tick, kind)
        }
    }

    #[test]
    fn a_contact_without_position_is_put_near_the_sender() {
        let mut p = picture();
        p.update_estimates(Tick(30)); // Eagle believed 3 m along its route
        p.apply(&garbled(
            30,
            contact(4, 40_000, Reliability::Probable),
            &[Gap::Position],
        ));
        let c = p.contacts().iter().find(|c| c.id == "C4").unwrap();
        assert_eq!(c.pos, Pos::new(3000, 0), "Eagle's estimate, not the blank");
        // A later clear report puts it right; a garbled one after that keeps it.
        p.apply(&report(40, contact(4, 40_000, Reliability::Probable)));
        p.apply(&garbled(
            50,
            contact(4, 41_000, Reliability::Probable),
            &[Gap::Position],
        ));
        let c = p.contacts().iter().find(|c| c.id == "C4").unwrap();
        assert_eq!(c.pos, Pos::new(40_000, 0));
        assert_eq!(c.received, Tick(50));
    }

    #[test]
    fn a_waypoint_without_name_or_position_teaches_nothing() {
        let mut p = picture();
        let reached = ReportKind::WaypointReached {
            waypoint: "Blue".into(),
            pos: Pos::new(5000, 0),
        };
        p.apply(&garbled(50, reached.clone(), &[Gap::Name]));
        assert!(p.units()[0].reached.is_empty());
        assert_eq!(p.units()[0].remaining_route.len(), 1);
        p.apply(&garbled(50, reached, &[Gap::Position]));
        assert_eq!(p.units()[0].reached, ["Blue"]);
        assert_eq!(p.units()[0].last_position, None);
        p.apply(&garbled(60, ReportKind::Compromised, &[Gap::All]));
        assert!(!p.units()[0].compromised, "unreadable");
        assert_eq!(p.radio_log().len(), 3, "but logged");
    }

    #[test]
    fn order_states_follow_the_radio() {
        let mut p = picture();
        let halt = Command::order("Eagle", Action::Halt);
        let state = |p: &PlayerPicture| p.units()[0].last_order.as_ref().unwrap().state;
        p.note_order(Tick(0), 0, &halt);
        assert_eq!(state(&p), OrderState::Waiting);
        p.note_sent(Tick(40), 0);
        assert_eq!(state(&p), OrderState::Sent);
        p.apply(&report(45, ReportKind::SayAgain));
        assert_eq!(state(&p), OrderState::SayAgain);
        p.note_order(Tick(50), 1, &halt);
        p.note_sent(Tick(90), 1);
        p.update_estimates(Tick(289));
        assert_eq!(state(&p), OrderState::Sent);
        p.update_estimates(Tick(290));
        assert_eq!(state(&p), OrderState::NoAck, "20 s without answer");
        // A late answer still counts.
        p.apply(&report(
            300,
            ReportKind::Acknowledged {
                action: ActionKind::Halt,
                on: None,
            },
        ));
        assert_eq!(state(&p), OrderState::Acknowledged);
        p.note_order(Tick(310), 2, &halt);
        p.note_withdrawn(Tick(311), 2);
        assert_eq!(state(&p), OrderState::Withdrawn);
    }
}
