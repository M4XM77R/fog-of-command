//! The six phases of a mission (DESIGN.md, "Spielablauf").

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// 1. Read the mission.
    Mission,
    /// 2. Spend recon points.
    Recon,
    /// 3. Routes, code words, fallback.
    Planning,
    /// 4. Pace and behaviour on contact.
    Briefing,
    /// 5. Real time with pause.
    Running,
    /// 6. Truth next to the picture.
    Debrief,
}
