//! Reports a squad sends back. They are the only source of the player's picture.

use std::fmt;

use crate::command::CommandKind;
use crate::geom::{Pos, Tick};

/// A report with the tick it was sent at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub tick: Tick,
    pub kind: ReportKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:>7}] ", self.tick.to_string())?;
        match &self.kind {
            ReportKind::Acknowledged(kind) => write!(f, "ACK {kind:?}"),
            ReportKind::WaypointReached { waypoint, pos } => {
                write!(f, "WAYPOINT {waypoint} reached at {pos}")
            }
            ReportKind::Position(pos) => write!(f, "POSITION {pos}"),
            ReportKind::RouteComplete => write!(f, "ROUTE COMPLETE"),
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
            kind: ReportKind::Position(Pos::new(1500, -260)),
        };
        assert_eq!(r.to_string(), "[   5.2s] POSITION (1.5 m, -0.3 m)");
        let r = Report {
            tick: Tick(3),
            kind: ReportKind::Acknowledged(CommandKind::Halt),
        };
        assert_eq!(r.to_string(), "[   0.3s] ACK Halt");
    }
}
