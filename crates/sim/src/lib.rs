//! Deterministic simulation core.
//!
//! The true state of the world (`WorldState`) is private to this crate.
//! Everything outside only sees what was reported (`PlayerPicture`), and after
//! the mission the `Debrief`.

mod campaign;
mod catalog;
mod combat;
mod command;
mod debrief;
mod front;
mod geom;
mod history;
mod intel;
mod mission;
mod operation;
mod phase;
mod picture;
mod plan;
mod radio;
mod region;
mod replay;
mod report;
mod sim;
mod skirmish;
mod tutorial;
mod world;

pub use campaign::{
    CAMPAIGN_VERSION, Campaign, CampaignError, CampaignView, FacilityView, LogEntry, Operation,
    OperationResult, OutpostStatus, OutpostView, RecruitView, START_CREDITS,
};
pub use catalog::{Facility, UnitClass, UnitStats};
pub use command::{Action, ActionKind, Codeword, CodewordOrder, Command, ScheduledCommand};
pub use debrief::{
    BuildingTruth, Criterion, Debrief, Detail, EnemyTruth, FailReason, Grade, Grading, IntelCheck,
    Outcome, Takedown, TakedownResult, UnitTruth, Verdict,
};
pub use front::{BattleKind, Difficulty, Group, GroupView, Raider, RaiderView, Side, TargetView};
pub use geom::{Pos, Tick, Waypoint};
pub use history::{History, Marker, MarkerKind, StressCurve, Unscrambled};
pub use intel::{Reliability, Source};
pub use mission::{
    AreaSpec, BattleGoal, BattleSpec, BuildingSpec, DelaySpec, DroneSpec, EnemySpec, IntelClaim,
    IntelSpec, Mission, MissionError, OccupantSpec, PhaseLineSpec, Point, PostSpec, RadioSpec,
    ReconSpec, SquadSpec, StressSpec, SubdueRules, SubdueSpec, VariantSpec, WaypointSpec,
};
pub use operation::{RosterUnit, Support, generate as generate_operation};
pub use phase::Phase;
pub use picture::{
    Area, BattleBrief, Briefing, BuildingEntry, BuildingReport, ChannelView, ContactEntry,
    Experience, ObjectiveTip, OrderState, OrderStatus, PhaseLine, PlayerPicture, PositionFix,
    RadioEntry, ReconMenu, ReportedStatus, SubdueBrief, TipOffer, UnitBrief, UnitKind, UnitPicture,
};
pub use plan::{ContactRule, Pace, Plan, PlanError, Recon, SquadPlan};
pub use radio::Speaker;
pub use region::{Cell, ObjectiveKind, Outpost, OutpostKind, Region, Terrain};
pub use replay::{EnemyFrame, Replay, ReplayFrame, TruthFrame, UnitFrame};
pub use report::{Gap, Report, ReportKind, SecureFailure, SubdueFailure, Tone};
pub use sim::Simulation;
pub use skirmish::{BattleSetup, auto_resolve, generate as generate_battle};
pub use tutorial::{Event, Highlight, StepSpec, Trigger, Tutorial, TutorialSpec, TutorialView};
