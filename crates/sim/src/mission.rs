//! Mission data as loaded from `missions/*.json`.

use serde::Deserialize;

use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::Reliability;

/// A mission file. Distances are given in metres, speeds in mm/s.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub name: String,
    pub squad: SquadSpec,
    pub route: Vec<WaypointSpec>,
    /// Seconds between two position reports. 0 disables them.
    /// Also the interval at which a squad repeats a contact report.
    pub position_report_interval_s: u64,
    /// The truth: enemy groups on the map. Never shown to the player.
    #[serde(default)]
    pub enemies: Vec<EnemySpec>,
    /// What the player is told about the enemy before the mission. May be wrong.
    #[serde(default)]
    pub intel: Vec<IntelSpec>,
    /// Time a report needs from the squad to Control. Default: no delay.
    #[serde(default)]
    pub radio_delay_s: DelaySpec,
}

/// An enemy group. Stands at `start` or, with a `patrol`, walks
/// `start -> patrol[0] -> ... -> patrol[last] -> start -> ...` in a loop.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemySpec {
    /// Name for the truth dump and tests, never shown to the player.
    pub id: String,
    pub strength: u32,
    pub start: Point,
    #[serde(default)]
    pub patrol: Vec<Point>,
    #[serde(default)]
    pub speed_mm_per_s: i64,
}

/// One piece of briefing intel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntelSpec {
    pub pos: Point,
    /// `null` or missing: strength unknown.
    #[serde(default)]
    pub strength: Option<u32>,
    pub reliability: Reliability,
    /// When the informant saw it, in seconds relative to mission start (negative = before).
    pub observed_s: i64,
}

/// A range of whole seconds, `min..=max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelaySpec {
    pub min: u64,
    pub max: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadSpec {
    pub callsign: String,
    pub start: Point,
    pub speed_mm_per_s: i64,
    /// Marching speed varies by up to this much per tick, in both directions.
    pub speed_jitter_mm_per_s: i64,
    /// How far the squad can see enemies, in metres. 0: it sees nothing.
    #[serde(default)]
    pub spot_range_m: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x_m: i64,
    pub y_m: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaypointSpec {
    pub name: String,
    pub x_m: i64,
    pub y_m: i64,
}

impl Mission {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn route(&self) -> Vec<Waypoint> {
        self.route.iter().map(WaypointSpec::to_waypoint).collect()
    }

    pub fn position_report_interval(&self) -> Tick {
        Tick::from_secs(self.position_report_interval_s)
    }

    /// Shortest and longest radio delay in ticks. A `max` below `min` counts as `min`.
    pub fn radio_delay(&self) -> (Tick, Tick) {
        let DelaySpec { min, max } = self.radio_delay_s;
        (Tick::from_secs(min), Tick::from_secs(max.max(min)))
    }
}

impl Point {
    pub fn to_pos(self) -> Pos {
        Pos::from_metres(self.x_m, self.y_m)
    }
}

impl WaypointSpec {
    pub fn to_waypoint(&self) -> Waypoint {
        Waypoint {
            name: self.name.clone(),
            pos: Pos::from_metres(self.x_m, self.y_m),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M1_TEST: &str = include_str!("../../../missions/m1_test.json");
    const M3_TEST: &str = include_str!("../../../missions/m3_test.json");

    #[test]
    fn bundled_test_mission_parses() {
        let mission = Mission::from_json(M1_TEST).expect("m1_test.json must be valid");
        assert!(!mission.route.is_empty());
        assert!(mission.squad.speed_mm_per_s > mission.squad.speed_jitter_mm_per_s);
    }

    #[test]
    fn m1_mission_has_no_enemies_and_no_delay() {
        let mission = Mission::from_json(M1_TEST).unwrap();
        assert!(mission.enemies.is_empty() && mission.intel.is_empty());
        assert_eq!(mission.radio_delay(), (Tick(0), Tick(0)));
        assert_eq!(mission.squad.spot_range_m, 0);
    }

    #[test]
    fn bundled_m3_mission_parses() {
        let mission = Mission::from_json(M3_TEST).expect("m3_test.json must be valid");
        assert!(!mission.enemies.is_empty());
        assert!(!mission.intel.is_empty());
        assert!(mission.squad.spot_range_m > 0);
        assert_eq!(mission.radio_delay(), (Tick(20), Tick(80)));
    }

    #[test]
    fn metres_are_converted_to_millimetres() {
        let json = r#"{
            "name": "t",
            "squad": { "callsign": "A", "start": { "x_m": 1, "y_m": -2 },
                       "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 },
            "route": [ { "name": "Blue", "x_m": 3, "y_m": 4 } ],
            "position_report_interval_s": 5
        }"#;
        let mission = Mission::from_json(json).unwrap();
        assert_eq!(mission.squad.start.to_pos(), Pos::new(1000, -2000));
        assert_eq!(
            mission.route(),
            vec![Waypoint {
                name: "Blue".into(),
                pos: Pos::new(3000, 4000)
            }]
        );
        assert_eq!(mission.position_report_interval(), Tick(50));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let json = r#"{ "name": "t", "typo": 1 }"#;
        assert!(Mission::from_json(json).is_err());
    }
}
