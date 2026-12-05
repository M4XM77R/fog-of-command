//! Deterministic simulation core.
//!
//! The true state of the world (`WorldState`) is private to this crate.
//! Everything outside only sees what was reported (`PlayerPicture`), and after
//! the mission the `Debrief`.

mod command;
mod debrief;
mod geom;
mod intel;
mod mission;
mod picture;
mod plan;
mod report;
mod sim;
mod world;

pub use command::{Action, ActionKind, Codeword, CodewordOrder, Command, ScheduledCommand};
pub use debrief::{
    BuildingTruth, Criterion, Debrief, Detail, EnemyTruth, FailReason, Grade, Grading, IntelCheck,
    Outcome, UnitTruth,
};
pub use geom::{Pos, Tick, Waypoint};
pub use intel::{Reliability, Source};
pub use mission::{
    AreaSpec, BuildingSpec, DelaySpec, DroneSpec, EnemySpec, IntelClaim, IntelSpec, Mission,
    MissionError, PhaseLineSpec, Point, PostSpec, ReconSpec, SquadSpec, WaypointSpec,
};
pub use picture::{
    Area, Briefing, BuildingEntry, BuildingReport, ContactEntry, ObjectiveTip, PhaseLine,
    PlayerPicture, PositionFix, RadioEntry, ReconMenu, ReportedStatus, TipOffer, UnitBrief,
    UnitKind, UnitPicture,
};
pub use plan::{ContactRule, Pace, Plan, PlanError, Recon, SquadPlan};
pub use report::{Report, ReportKind, SecureFailure};
pub use sim::Simulation;
