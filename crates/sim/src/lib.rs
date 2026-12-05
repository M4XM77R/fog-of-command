//! Deterministic simulation core.
//!
//! The true state of the world (`WorldState`) is private to this crate.
//! Everything outside only sees what was reported (`PlayerPicture`).

mod command;
mod geom;
mod mission;
mod picture;
mod report;
mod sim;
mod world;

pub use command::{Command, CommandKind, ScheduledCommand};
pub use geom::{Pos, Tick, Waypoint};
pub use mission::{Mission, Point, SquadSpec, WaypointSpec};
pub use picture::{Briefing, PlayerPicture, PositionFix, RadioEntry, ReportedStatus};
pub use report::{Report, ReportKind};
pub use sim::Simulation;
