//! Orders the player sends to a squad.

use serde::{Deserialize, Serialize};

use crate::geom::{Tick, Waypoint};

/// An order for the squad.
///
/// JSON form (shared with the UI): `{"type": "halt"}` or
/// `{"type": "set_route", "data": [{"name": "Blue", "pos": {"x": 0, "y": 0}}]}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Command {
    /// Stop moving and hold position.
    Halt,
    /// Continue the current route after a `Halt`.
    Resume,
    /// Replace the route. Does not lift a `Halt`.
    SetRoute(Vec<Waypoint>),
}

/// The type of a command without its payload, used in acknowledgements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    Halt,
    Resume,
    SetRoute,
}

impl Command {
    pub fn kind(&self) -> CommandKind {
        match self {
            Command::Halt => CommandKind::Halt,
            Command::Resume => CommandKind::Resume,
            Command::SetRoute(_) => CommandKind::SetRoute,
        }
    }
}

/// A command that is executed at a fixed tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledCommand {
    pub at: Tick,
    pub command: Command,
}

impl ScheduledCommand {
    pub fn new(at: Tick, command: Command) -> Self {
        Self { at, command }
    }
}
