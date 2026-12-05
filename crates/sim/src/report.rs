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
    DroneLaunched,
    /// Flight time runs out: the drone flies back to base on its own.
    DroneReturning,
    DroneLanded,
    /// The drone has no flight time left.
    DroneUnavailable,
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
            ReportKind::DroneLaunched => write!(f, "DRONE LAUNCHED"),
            ReportKind::DroneReturning => write!(f, "DRONE RETURNING"),
            ReportKind::DroneLanded => write!(f, "DRONE LANDED"),
            ReportKind::DroneUnavailable => write!(f, "DRONE UNAVAILABLE"),
        }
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
