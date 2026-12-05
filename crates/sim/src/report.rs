//! Reports a squad sends back. They are the only source of the player's picture.

use std::fmt;

use serde::Serialize;

use crate::command::CommandKind;
use crate::geom::{Pos, Tick};
use crate::intel::Reliability;

/// A report with the tick it was sent at (= when the squad saw what it reports)
/// and the tick it reached Control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub tick: Tick,
    pub received: Tick,
    pub kind: ReportKind,
}

/// JSON form (shared with the UI): `{"type": "acknowledged", "data": "halt"}`,
/// `{"type": "waypoint_reached", "data": {"waypoint": "Blue", "pos": {"x": 1, "y": 2}}}`,
/// `{"type": "position", "data": {"x": 1, "y": 2}}`, `{"type": "route_complete"}`,
/// `{"type": "contact", "data": {"contact": 1, "pos": {..}, "strength": 3, "reliability": "probable"}}`,
/// `{"type": "contact_lost", "data": {"contact": 1}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum ReportKind {
    /// The squad confirms it received a command.
    Acknowledged(CommandKind),
    WaypointReached {
        waypoint: String,
        pos: Pos,
    },
    /// Periodic position report.
    Position(Pos),
    /// The last waypoint of the current route was reached.
    RouteComplete,
    /// An enemy group in sight. `contact` is the squad's number for it (C1, C2, ...).
    /// `strength` is `None` when the squad cannot tell.
    Contact {
        contact: u32,
        pos: Pos,
        strength: Option<u32>,
        reliability: Reliability,
    },
    /// A group the squad reported earlier is out of sight.
    ContactLost {
        contact: u32,
    },
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:>7}] ", self.tick.to_string())?;
        if self.received != self.tick {
            write!(f, "(rcvd {}) ", self.received)?;
        }
        match &self.kind {
            ReportKind::Acknowledged(kind) => write!(f, "ACK {kind:?}"),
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_readable_debug_output() {
        let r = Report {
            tick: Tick(52),
            received: Tick(52),
            kind: ReportKind::Position(Pos::new(1500, -260)),
        };
        assert_eq!(r.to_string(), "[   5.2s] POSITION (1.5 m, -0.3 m)");
        let r = Report {
            tick: Tick(3),
            received: Tick(3),
            kind: ReportKind::Acknowledged(CommandKind::Halt),
        };
        assert_eq!(r.to_string(), "[   0.3s] ACK Halt");
        let r = Report {
            tick: Tick(100),
            received: Tick(145),
            kind: ReportKind::Contact {
                contact: 2,
                pos: Pos::new(40_000, 5_000),
                strength: None,
                reliability: Reliability::Unclear,
            },
        };
        assert_eq!(
            r.to_string(),
            "[  10.0s] (rcvd 14.5s) CONTACT C2 x? at (40.0 m, 5.0 m) (Unclear)"
        );
    }
}
