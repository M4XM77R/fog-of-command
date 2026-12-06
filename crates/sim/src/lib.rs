//! Deterministic simulation core.
//!
//! The true state of the world (`WorldState`) is private to this crate.
//! Everything outside only sees what was reported (`PlayerPicture`), and after
//! the mission the `Debrief`.

mod command;
mod debrief;
mod geom;
mod history;
mod intel;
mod mission;
mod phase;
mod picture;
mod plan;
mod radio;
mod replay;
mod report;
mod sim;
mod tutorial;
mod world;

pub use command::{Action, ActionKind, Codeword, CodewordOrder, Command, ScheduledCommand};
pub use debrief::{
    BuildingTruth, Criterion, Debrief, Detail, EnemyTruth, FailReason, Grade, Grading, IntelCheck,
    Outcome, UnitTruth, Verdict,
};
pub use geom::{Pos, Tick, Waypoint};
pub use history::{History, Marker, MarkerKind, StressCurve, Unscrambled};
pub use intel::{Reliability, Source};
pub use mission::{
    AreaSpec, BuildingSpec, DelaySpec, DroneSpec, EnemySpec, IntelClaim, IntelSpec, Mission,
    MissionError, OccupantSpec, PhaseLineSpec, Point, PostSpec, RadioSpec, ReconSpec, SquadSpec,
    StressSpec, VariantSpec, WaypointSpec,
};
pub use phase::Phase;
pub use picture::{
    Area, Briefing, BuildingEntry, BuildingReport, ChannelView, ContactEntry, Experience,
    ObjectiveTip, OrderState, OrderStatus, PhaseLine, PlayerPicture, PositionFix, RadioEntry,
    ReconMenu, ReportedStatus, TipOffer, UnitBrief, UnitKind, UnitPicture,
};
pub use plan::{ContactRule, Pace, Plan, PlanError, Recon, SquadPlan};
pub use radio::Speaker;
pub use replay::{EnemyFrame, Replay, ReplayFrame, TruthFrame, UnitFrame};
pub use report::{Gap, Report, ReportKind, SecureFailure, Tone};
pub use sim::Simulation;
pub use tutorial::{Event, Highlight, StepSpec, Trigger, Tutorial, TutorialSpec, TutorialView};
