//! Reports units send back. They are the only source of the player's picture.

use std::fmt;

use serde::Serialize;

use crate::command::{ActionKind, Codeword};
use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::Reliability;
use crate::plan::ContactRule;

/// A report with the unit that sent it, the tick it was sent at (= when the
/// unit saw what it reports) and the tick it reached Control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub from: String,
    pub tick: Tick,
    pub received: Tick,
    pub kind: ReportKind,
    /// How the sender sounds. Follows from their stress, never states it.
    pub tone: Tone,
    /// Parts Control could not make out. Their values in `kind` are blanked
    /// (architecture rule 1: a garbled value never reaches the UI).
    pub gaps: Vec<Gap>,
}

/// How a squad sounds on the radio (DESIGN.md: stress makes reports short and vague).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Calm,
    Tense,
    Shaken,
}

/// A part of a report lost to interference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    /// The whole call: Control heard the sender, nothing else.
    All,
    Position,
    Strength,
    Persons,
    Armed,
    /// Name of a waypoint, phase line or building.
    Name,
}

impl Report {
    pub fn missing(&self, gap: Gap) -> bool {
        self.gaps.contains(&gap) || self.gaps.contains(&Gap::All)
    }

    /// Unreadable as a whole.
    pub fn unreadable(&self) -> bool {
        self.gaps.contains(&Gap::All)
    }
}

impl ReportKind {
    /// Parts interference can take out of this report. Empty: it is either
    /// heard or not heard at all.
    pub(crate) fn gap_candidates(&self) -> &'static [Gap] {
        match self {
            ReportKind::Position(_) | ReportKind::Sitrep { .. } => &[Gap::Position],
            ReportKind::WaypointReached { .. } => &[Gap::Position, Gap::Name],
            ReportKind::Contact { .. } => &[Gap::Strength, Gap::Position],
            ReportKind::Building { .. } => &[Gap::Persons, Gap::Armed],
            ReportKind::PhaseLine { .. }
            | ReportKind::ObjectiveSecured { .. }
            | ReportKind::ObjectiveNotFound { .. }
            | ReportKind::SecureFailed { .. } => &[Gap::Name],
            _ => &[],
        }
    }

    /// Blanks the value of a gap. Blanked values are never used: the picture
    /// checks `Report::missing` first.
    pub(crate) fn blank(&mut self, gap: Gap) {
        let blank_pos = Pos::new(0, 0);
        match (self, gap) {
            (ReportKind::Position(pos), Gap::Position)
            | (ReportKind::Sitrep { pos, .. }, Gap::Position)
            | (ReportKind::WaypointReached { pos, .. }, Gap::Position)
            | (ReportKind::Contact { pos, .. }, Gap::Position) => *pos = blank_pos,
            (ReportKind::Contact { strength, .. }, Gap::Strength) => *strength = None,
            (ReportKind::Building { persons, .. }, Gap::Persons) => *persons = None,
            (ReportKind::Building { armed, .. }, Gap::Armed) => *armed = None,
            (ReportKind::WaypointReached { waypoint: name, .. }, Gap::Name)
            | (ReportKind::PhaseLine { line: name }, Gap::Name)
            | (ReportKind::ObjectiveSecured { building: name }, Gap::Name)
            | (ReportKind::ObjectiveNotFound { building: name }, Gap::Name)
            | (ReportKind::SecureFailed { building: name, .. }, Gap::Name) => name.clear(),
            (kind, Gap::All) => *kind = ReportKind::Unreadable,
            _ => {}
        }
    }

    /// Urgent calls go before routine ones on the channel.
    pub(crate) fn is_flash(&self) -> bool {
        matches!(
            self,
            ReportKind::Contact { .. }
                | ReportKind::Compromised
                | ReportKind::ObjectiveSecured { .. }
                | ReportKind::ObjectiveNotFound { .. }
                | ReportKind::TakingCover { .. }
                | ReportKind::Subdued { .. }
                | ReportKind::SubdueFailed { .. }
        )
    }

    /// How long the call takes on the channel, in seconds.
    pub(crate) fn airtime_s(&self) -> u64 {
        match self {
            ReportKind::Acknowledged { .. }
            | ReportKind::CodewordReceived(_)
            | ReportKind::SayAgain
            | ReportKind::ConfirmOrder { .. } => 1,
            ReportKind::Contact { .. } => 4,
            ReportKind::Building { .. } => 3,
            ReportKind::Sitrep { .. } => 5,
            _ => 2,
        }
    }
}

/// Why securing a building did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SecureFailure {
    /// The unit is not at the building (or is no squad).
    NotInPosition,
    /// After an alarm, one squad alone cannot do it.
    Outnumbered,
}

/// Why a takedown did not work (M7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubdueFailure {
    /// The group is not where the squad looks, or already down.
    NoContact,
    /// The group is there, but further off than the takedown range.
    TooFar,
    /// Not in this mission's rules, or the unit is no squad.
    NotAllowed,
    /// It turned loud: the group got away and the alarm is up.
    Loud,
    /// Still tying up the last group.
    Busy,
}

/// JSON form (shared with the UI): `{"type": "<name>", "data": ...}` with the
/// variant name in snake case, e.g. `{"type": "position", "data": {"x": 1, "y": 2}}`,
/// `{"type": "route_complete"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum ReportKind {
    /// The unit confirms an order. With `on`, it waits for that code word.
    Acknowledged {
        action: ActionKind,
        on: Option<Codeword>,
    },
    /// The unit heard a code word.
    CodewordReceived(Codeword),
    WaypointReached {
        waypoint: String,
        pos: Pos,
    },
    /// Periodic position report.
    Position(Pos),
    /// The last waypoint of the current route was reached.
    RouteComplete,
    /// An enemy group in sight. `contact` is the number for it (C1, C2, ...).
    /// `strength` is `None` when the unit cannot tell.
    Contact {
        contact: u32,
        pos: Pos,
        strength: Option<u32>,
        reliability: Reliability,
    },
    /// A group the unit reported earlier is out of sight.
    ContactLost {
        contact: u32,
    },
    /// The squad acts on its briefing after a new contact. `retreat_to` is set
    /// for `Evade`.
    OnContact {
        rule: ContactRule,
        contact: u32,
        retreat_to: Option<Waypoint>,
    },
    /// The squad crossed a phase line.
    PhaseLine {
        line: String,
    },
    /// What a unit can make out about a building. `None`: cannot tell.
    Building {
        building: String,
        persons: Option<u32>,
        armed: Option<bool>,
        reliability: Reliability,
    },
    /// The squad was spotted by the enemy.
    Compromised,
    ObjectiveSecured {
        building: String,
    },
    ObjectiveNotFound {
        building: String,
    },
    SecureFailed {
        building: String,
        reason: SecureFailure,
    },
    /// Takedown done: the squad says how many it holds. Under stress it may
    /// have miscounted (M7).
    Subdued {
        contact: u32,
        detained: u32,
    },
    SubdueFailed {
        contact: u32,
        reason: SubdueFailure,
    },
    /// The detained group is tied up: the squad can move again.
    DetaineesSecured {
        contact: u32,
    },
    DroneLaunched,
    /// Flight time runs out: the drone flies back to base on its own.
    DroneReturning,
    DroneLanded,
    /// The drone has no flight time left.
    DroneUnavailable,
    /// The unit could not make out Control's last call and did nothing.
    SayAgain,
    /// The unit doubts the order (low trust) and waits until Control sends it again.
    ConfirmOrder {
        action: ActionKind,
    },
    /// Answer to a `Report` request: where, whether on the move, whether it has
    /// the objective with it.
    Sitrep {
        pos: Pos,
        moving: bool,
        escorting: bool,
    },
    /// Shaken by a new contact, the squad goes to ground on its own.
    TakingCover {
        contact: u32,
    },
    /// Calm again after taking cover: the squad moves on.
    MovingOn,
    /// Garbled beyond recognition. Only ever a blanked report (`Gap::All`).
    Unreadable,
    /// The squad is taking fire (M10). `contact`: from which group, if known.
    UnderFire {
        contact: Option<u32>,
    },
    /// Losses: the squad's fighting strength in percent.
    Casualties {
        strength: u32,
    },
    /// Too many losses: the squad falls back to its start on its own.
    FallingBack {
        strength: u32,
    },
    /// The squad cannot fight or move any more.
    OutOfAction,
    /// The group broke under fire and runs.
    EnemyBroken {
        contact: u32,
    },
    EnemyDestroyed {
        contact: u32,
    },
    /// The squad stands in the sector and no enemy is left there.
    SectorClear,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:>7}] {}: ", self.tick.to_string(), self.from)?;
        if self.received != self.tick {
            write!(f, "(rcvd {}) ", self.received)?;
        }
        match &self.kind {
            ReportKind::Acknowledged { action, on: None } => write!(f, "ACK {action:?}"),
            ReportKind::Acknowledged {
                action,
                on: Some(word),
            } => write!(f, "ACK {action:?} on {word:?}"),
            ReportKind::CodewordReceived(word) => write!(f, "CODEWORD {word:?}"),
            ReportKind::WaypointReached { waypoint, pos } => {
                write!(f, "WAYPOINT {waypoint} reached at {pos}")
            }
            ReportKind::Position(pos) => write!(f, "POSITION {pos}"),
            ReportKind::RouteComplete => write!(f, "ROUTE COMPLETE"),
            ReportKind::Contact {
                contact,
                pos,
                strength,
                reliability,
            } => {
                let strength = strength.map_or("?".to_owned(), |s| s.to_string());
                write!(
                    f,
                    "CONTACT C{contact} x{strength} at {pos} ({reliability:?})"
                )
            }
            ReportKind::ContactLost { contact } => write!(f, "CONTACT C{contact} LOST"),
            ReportKind::OnContact { rule, contact, .. } => {
                write!(f, "ON CONTACT C{contact}: {rule:?}")
            }
            ReportKind::PhaseLine { line } => write!(f, "CROSSING PL {line}"),
            ReportKind::Building {
                building,
                persons,
                armed,
                reliability,
            } => {
                let persons = persons.map_or("?".to_owned(), |p| p.to_string());
                let armed = match armed {
                    Some(true) => "armed",
                    Some(false) => "unarmed",
                    None => "armed?",
                };
                write!(
                    f,
                    "BUILDING {building}: {persons} persons, {armed} ({reliability:?})"
                )
            }
            ReportKind::Compromised => write!(f, "COMPROMISED"),
            ReportKind::ObjectiveSecured { building } => {
                write!(f, "OBJECTIVE SECURED in {building}")
            }
            ReportKind::ObjectiveNotFound { building } => {
                write!(f, "OBJECTIVE NOT FOUND in {building}")
            }
            ReportKind::SecureFailed { building, reason } => {
                write!(f, "CANNOT SECURE {building}: {reason:?}")
            }
            ReportKind::Subdued { contact, detained } => {
                write!(f, "C{contact} SUBDUED, {detained} detained")
            }
            ReportKind::SubdueFailed { contact, reason } => {
                write!(f, "CANNOT SUBDUE C{contact}: {reason:?}")
            }
            ReportKind::DetaineesSecured { contact } => {
                write!(f, "DETAINEES OF C{contact} SECURED")
            }
            ReportKind::DroneLaunched => write!(f, "DRONE LAUNCHED"),
            ReportKind::DroneReturning => write!(f, "DRONE RETURNING"),
            ReportKind::DroneLanded => write!(f, "DRONE LANDED"),
            ReportKind::DroneUnavailable => write!(f, "DRONE UNAVAILABLE"),
            ReportKind::SayAgain => write!(f, "SAY AGAIN"),
            ReportKind::ConfirmOrder { action } => write!(f, "CONFIRM {action:?}?"),
            ReportKind::Sitrep {
                pos,
                moving,
                escorting,
            } => write!(
                f,
                "SITREP at {pos}, {}{}",
                if *moving { "moving" } else { "static" },
                if *escorting { ", with objective" } else { "" }
            ),
            ReportKind::TakingCover { contact } => write!(f, "TAKING COVER (C{contact})"),
            ReportKind::MovingOn => write!(f, "MOVING ON"),
            ReportKind::Unreadable => write!(f, "~~~ unreadable ~~~"),
            ReportKind::UnderFire { contact } => match contact {
                Some(c) => write!(f, "UNDER FIRE from C{c}"),
                None => write!(f, "UNDER FIRE"),
            },
            ReportKind::Casualties { strength } => write!(f, "CASUALTIES, {strength}% strength"),
            ReportKind::FallingBack { strength } => {
                write!(f, "FALLING BACK, {strength}% strength")
            }
            ReportKind::OutOfAction => write!(f, "OUT OF ACTION"),
            ReportKind::EnemyBroken { contact } => write!(f, "C{contact} BROKEN, RUNNING"),
            ReportKind::EnemyDestroyed { contact } => write!(f, "C{contact} DESTROYED"),
            ReportKind::SectorClear => write!(f, "SECTOR CLEAR"),
        }?;
        if !self.gaps.is_empty() && !self.unreadable() {
            write!(f, " [garbled: {:?}]", self.gaps)?;
        }
        if self.tone != Tone::Calm {
            write!(f, " ({:?})", self.tone)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(tick: u64, received: u64, kind: ReportKind) -> Report {
        Report {
            from: "Eagle".into(),
            tick: Tick(tick),
            received: Tick(received),
            kind,
            tone: Tone::Calm,
            gaps: Vec::new(),
        }
    }

    #[test]
    fn display_is_readable_debug_output() {
        let r = report(52, 52, ReportKind::Position(Pos::new(1500, -260)));
        assert_eq!(r.to_string(), "[   5.2s] Eagle: POSITION (1.5 m, -0.3 m)");
        let r = report(
            3,
            3,
            ReportKind::Acknowledged {
                action: ActionKind::Halt,
                on: Some(Codeword::Anchor),
            },
        );
        assert_eq!(r.to_string(), "[   0.3s] Eagle: ACK Halt on Anchor");
        let r = report(
            100,
            145,
            ReportKind::Contact {
                contact: 2,
                pos: Pos::new(40_000, 5_000),
                strength: None,
                reliability: Reliability::Unclear,
            },
        );
        assert_eq!(
            r.to_string(),
            "[  10.0s] Eagle: (rcvd 14.5s) CONTACT C2 x? at (40.0 m, 5.0 m) (Unclear)"
        );
    }
}
