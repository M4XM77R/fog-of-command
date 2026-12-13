//! What happened when: recorded during the run for the debrief and the replay.
//! Contains truth (stress, lost calls), so it only leaves the crate inside the
//! `Debrief` (architecture rule 1).

use serde::Serialize;

use crate::geom::Tick;
use crate::report::ReportKind;

/// Stress of one squad, one sample every `StressCurve::EVERY`, in points 0 to 100.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StressCurve {
    pub callsign: String,
    pub samples: Vec<u8>,
}

impl StressCurve {
    pub const EVERY: Tick = Tick::from_secs(10);
}

/// Something worth jumping to in the replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    /// A unit sent the first report of a new contact.
    Contact,
    Compromised,
    Alarm,
    /// Control sent a code word.
    Codeword,
    /// A call reached Control garbled.
    Garbled,
    /// A call never reached Control.
    Lost,
    TakingCover,
    Secured,
    NotFound,
    /// A takedown went silent (as reported).
    Subdued,
    /// A takedown turned loud.
    SubdueLoud,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Marker {
    pub tick: Tick,
    pub kind: MarkerKind,
    /// The unit it is about, if any.
    pub unit: Option<String>,
}

/// A garbled report in clear: `entry` is its index in the radio log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unscrambled {
    pub entry: usize,
    pub kind: ReportKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct History {
    pub stress: Vec<StressCurve>,
    pub markers: Vec<Marker>,
    pub unscrambled: Vec<Unscrambled>,
    /// Reports that never reached Control.
    pub lost_calls: u32,
    /// Reports that reached Control garbled.
    pub garbled_calls: u32,
}

impl History {
    pub(crate) fn mark(&mut self, tick: Tick, kind: MarkerKind, unit: Option<&str>) {
        self.markers.push(Marker {
            tick,
            kind,
            unit: unit.map(str::to_owned),
        });
    }
}
