//! Mission data as loaded from `missions/*.json`.

use serde::Deserialize;

use crate::geom::{Pos, Tick, Waypoint};

/// A mission file. Distances are given in metres, speeds in mm/s.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub name: String,
    pub squad: SquadSpec,
    pub route: Vec<WaypointSpec>,
    /// Seconds between two position reports. 0 disables them.
    pub position_report_interval_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadSpec {
    pub callsign: String,
    pub start: Point,
    pub speed_mm_per_s: i64,
    /// Marching speed varies by up to this much per tick, in both directions.
    pub speed_jitter_mm_per_s: i64,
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

    #[test]
    fn bundled_test_mission_parses() {
        let mission = Mission::from_json(M1_TEST).expect("m1_test.json must be valid");
        assert!(!mission.route.is_empty());
        assert!(mission.squad.speed_mm_per_s > mission.squad.speed_jitter_mm_per_s);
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
