//! Information about the enemy: where it came from and how far to trust it.

use serde::{Deserialize, Serialize};

/// How far a piece of information can be trusted (DESIGN.md, "Informationen").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reliability {
    Confirmed,
    Probable,
    Unclear,
}

impl Reliability {
    /// Reliability of a sighting at `distance` with sight range `range` (both mm).
    ///
    /// The nearest third of the range gives `Confirmed`, the middle third
    /// `Probable`, the far third `Unclear`.
    pub fn of_sighting(distance: i64, range: i64) -> Self {
        if distance * 3 <= range {
            Reliability::Confirmed
        } else if distance * 3 <= range * 2 {
            Reliability::Probable
        } else {
            Reliability::Unclear
        }
    }

    /// Largest position error of a sighting with this reliability, in mm.
    pub const fn max_position_error(self) -> i64 {
        match self {
            Reliability::Confirmed => 0,
            Reliability::Probable => 10_000,
            Reliability::Unclear => 25_000,
        }
    }
}

/// Where a contact on the player's map came from.
///
/// JSON form: `{"type": "informant"}` or `{"type": "squad", "callsign": "Eagle"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    /// Briefing information from an informant, given before the mission.
    Informant,
    /// A sighting reported by one of the player's squads.
    Squad { callsign: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reliability_depends_on_the_third_of_the_range() {
        let range = 60_000;
        assert_eq!(Reliability::of_sighting(0, range), Reliability::Confirmed);
        assert_eq!(
            Reliability::of_sighting(20_000, range),
            Reliability::Confirmed
        );
        assert_eq!(
            Reliability::of_sighting(20_001, range),
            Reliability::Probable
        );
        assert_eq!(
            Reliability::of_sighting(40_000, range),
            Reliability::Probable
        );
        assert_eq!(
            Reliability::of_sighting(40_001, range),
            Reliability::Unclear
        );
        assert_eq!(
            Reliability::of_sighting(60_000, range),
            Reliability::Unclear
        );
    }

    #[test]
    fn better_reliability_means_smaller_error() {
        assert!(
            Reliability::Confirmed.max_position_error()
                < Reliability::Probable.max_position_error()
        );
        assert!(
            Reliability::Probable.max_position_error() < Reliability::Unclear.max_position_error()
        );
    }
}
