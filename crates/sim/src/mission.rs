//! Mission data as loaded from `missions/*.json` (architecture rule 4).

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::Reliability;

/// A mission file. Distances are given in metres, speeds in mm/s, times in seconds.
/// Everything below `squads` is optional, so small test missions stay small.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub name: String,
    /// Key of the mission texts in the language file (`mission.<key>.*`).
    #[serde(default)]
    pub text_key: Option<String>,
    /// Seconds until the mission fails (dawn). 0: no limit.
    #[serde(default)]
    pub time_limit_s: u64,
    pub squads: Vec<SquadSpec>,
    /// Seconds between two position reports. 0 disables them.
    /// Also the interval at which a unit repeats a contact report.
    pub position_report_interval_s: u64,
    /// Time a report needs from a unit to Control. Default: no delay.
    #[serde(default)]
    pub radio_delay_s: DelaySpec,
    /// The truth: enemy groups on the map. Never shown to the player.
    #[serde(default)]
    pub enemies: Vec<EnemySpec>,
    /// Enemies notice a squad within this range (halved for a quiet squad). 0: never.
    #[serde(default)]
    pub enemy_detect_range_m: i64,
    /// What the informant can tell. Tips with `cost` 0 are always given.
    #[serde(default)]
    pub intel: Vec<IntelSpec>,
    #[serde(default)]
    pub recon: ReconSpec,
    #[serde(default)]
    pub drone: Option<DroneSpec>,
    #[serde(default)]
    pub observation_post: Option<PostSpec>,
    /// Buildings on the map. Who is inside is the truth.
    #[serde(default)]
    pub buildings: Vec<BuildingSpec>,
    /// Where the objective is brought out. Also where `Abort` leads.
    #[serde(default)]
    pub exfil: Option<AreaSpec>,
    #[serde(default)]
    pub phase_lines: Vec<PhaseLineSpec>,
    /// Rules of engagement: squads must not enter these areas.
    #[serde(default)]
    pub no_go_zones: Vec<AreaSpec>,
    /// After an alarm, the objective is taken away after this many seconds.
    #[serde(default)]
    pub alarm_evacuate_s: u64,
    /// A squad must be this close to a building to secure it.
    #[serde(default)]
    pub secure_range_m: i64,
    /// How long securing a building takes.
    #[serde(default)]
    pub secure_s: u64,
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

/// One informant tip.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntelSpec {
    /// Recon points it costs. 0: part of the briefing.
    #[serde(default)]
    pub cost: u32,
    pub reliability: Reliability,
    /// When the informant saw it, in seconds relative to mission start (negative = before).
    pub observed_s: i64,
    pub says: IntelClaim,
}

/// What a tip claims. May be wrong.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum IntelClaim {
    /// An enemy group at `pos`. `strength` missing: unknown.
    Enemy {
        pos: Point,
        #[serde(default)]
        strength: Option<u32>,
    },
    /// The objective is held in this building.
    ObjectiveIn { building: String },
}

/// How many recon points the player has and what they buy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReconSpec {
    pub points: u32,
    pub post_cost: u32,
    /// Drone flight time per point, in seconds.
    pub drone_s_per_point: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DroneSpec {
    pub callsign: String,
    pub base: Point,
    pub speed_mm_per_s: i64,
    pub spot_range_m: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostSpec {
    pub callsign: String,
    pub spot_range_m: i64,
    /// Places the player can choose from.
    pub sites: Vec<WaypointSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingSpec {
    pub name: String,
    pub x_m: i64,
    pub y_m: i64,
    #[serde(default)]
    pub civilians: u32,
    /// Armed guards inside (groups outside are `enemies`).
    #[serde(default)]
    pub guards: u32,
    /// The objective (the engineer) is held here.
    #[serde(default)]
    pub objective: bool,
}

/// A named circle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaSpec {
    pub name: String,
    pub x_m: i64,
    pub y_m: i64,
    pub radius_m: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseLineSpec {
    pub name: String,
    pub from: Point,
    pub to: Point,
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
    /// Suggested route, the starting point of the plan.
    #[serde(default)]
    pub route: Vec<WaypointSpec>,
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

/// Why a mission file cannot be used.
#[derive(Debug)]
pub enum MissionError {
    Json(serde_json::Error),
    Invalid(String),
}

impl fmt::Display for MissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MissionError::Json(e) => write!(f, "{e}"),
            MissionError::Invalid(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for MissionError {}

impl Mission {
    /// Parses and checks a mission file.
    pub fn from_json(json: &str) -> Result<Self, MissionError> {
        let mission: Mission = serde_json::from_str(json).map_err(MissionError::Json)?;
        mission.check().map_err(MissionError::Invalid)?;
        Ok(mission)
    }

    /// Checks what serde cannot: names are unique and references exist.
    fn check(&self) -> Result<(), String> {
        if self.squads.is_empty() {
            return Err("a mission needs at least one squad".into());
        }
        let mut callsigns = HashSet::new();
        let units = self
            .squads
            .iter()
            .map(|s| &s.callsign)
            .chain(self.drone.iter().map(|d| &d.callsign))
            .chain(self.observation_post.iter().map(|p| &p.callsign));
        for callsign in units {
            if !callsigns.insert(callsign) {
                return Err(format!("callsign {callsign:?} is used twice"));
            }
        }
        let mut buildings = HashSet::new();
        for b in &self.buildings {
            if !buildings.insert(&b.name) {
                return Err(format!("building {:?} is listed twice", b.name));
            }
        }
        for tip in &self.intel {
            if let IntelClaim::ObjectiveIn { building } = &tip.says {
                if !buildings.contains(building) {
                    return Err(format!("intel names unknown building {building:?}"));
                }
            }
        }
        if self.buildings.iter().filter(|b| b.objective).count() > 1 {
            return Err("only one building can hold the objective".into());
        }
        Ok(())
    }

    pub fn position_report_interval(&self) -> Tick {
        Tick::from_secs(self.position_report_interval_s)
    }

    /// Shortest and longest radio delay in ticks. A `max` below `min` counts as `min`.
    pub fn radio_delay(&self) -> (Tick, Tick) {
        let DelaySpec { min, max } = self.radio_delay_s;
        (Tick::from_secs(min), Tick::from_secs(max.max(min)))
    }

    /// `Tick(0)`: no time limit.
    pub fn time_limit(&self) -> Tick {
        Tick::from_secs(self.time_limit_s)
    }

    /// Index of a building by name.
    pub fn building(&self, name: &str) -> Option<usize> {
        self.buildings.iter().position(|b| b.name == name)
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

impl SquadSpec {
    pub fn route(&self) -> Vec<Waypoint> {
        self.route.iter().map(WaypointSpec::to_waypoint).collect()
    }
}

impl AreaSpec {
    pub fn centre(&self) -> Pos {
        Pos::from_metres(self.x_m, self.y_m)
    }

    pub fn radius(&self) -> i64 {
        self.radius_m.max(0) * 1000
    }

    pub fn contains(&self, pos: Pos) -> bool {
        self.centre().distance_to(pos) <= self.radius()
    }
}

impl BuildingSpec {
    pub fn pos(&self) -> Pos {
        Pos::from_metres(self.x_m, self.y_m)
    }

    /// Everyone inside: civilians, guards and the objective.
    pub fn persons(&self) -> u32 {
        self.civilians + self.guards + u32::from(self.objective)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M1_TEST: &str = include_str!("../../../missions/m1_test.json");
    const M3_TEST: &str = include_str!("../../../missions/m3_test.json");
    const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

    #[test]
    fn bundled_test_mission_parses() {
        let mission = Mission::from_json(M1_TEST).expect("m1_test.json must be valid");
        let squad = &mission.squads[0];
        assert!(!squad.route.is_empty());
        assert!(squad.speed_mm_per_s > squad.speed_jitter_mm_per_s);
    }

    #[test]
    fn m1_mission_has_no_enemies_and_no_delay() {
        let mission = Mission::from_json(M1_TEST).unwrap();
        assert!(mission.enemies.is_empty() && mission.intel.is_empty());
        assert_eq!(mission.radio_delay(), (Tick(0), Tick(0)));
        assert_eq!(mission.squads[0].spot_range_m, 0);
        assert_eq!(mission.time_limit(), Tick(0));
    }

    #[test]
    fn bundled_m3_mission_parses() {
        let mission = Mission::from_json(M3_TEST).expect("m3_test.json must be valid");
        assert!(!mission.enemies.is_empty());
        assert!(!mission.intel.is_empty());
        assert!(mission.squads[0].spot_range_m > 0);
        assert_eq!(mission.radio_delay(), (Tick(20), Tick(80)));
    }

    #[test]
    fn nachtlicht_matches_the_design() {
        let m = Mission::from_json(NACHTLICHT).expect("nachtlicht.json must be valid");
        assert_eq!(m.squads.len(), 2, "two squads");
        assert!(m.drone.is_some(), "a drone");
        assert_eq!(
            m.time_limit(),
            Tick::from_secs(40 * 60),
            "40 minutes to dawn"
        );
        // The informant is wrong about one detail: the free tip names the wrong building.
        let free: Vec<&IntelSpec> = m.intel.iter().filter(|t| t.cost == 0).collect();
        assert_eq!(free.len(), 1);
        let IntelClaim::ObjectiveIn { building } = &free[0].says else {
            panic!("the free tip is about the objective");
        };
        let named = &m.buildings[m.building(building).unwrap()];
        assert!(!named.objective && named.civilians > 0);
        assert!(m.buildings.iter().any(|b| b.objective));
        assert!(m.exfil.is_some());
    }

    #[test]
    fn metres_are_converted_to_millimetres() {
        let json = r#"{
            "name": "t",
            "squads": [{ "callsign": "A", "start": { "x_m": 1, "y_m": -2 },
                       "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0,
                       "route": [ { "name": "Blue", "x_m": 3, "y_m": 4 } ] }],
            "position_report_interval_s": 5
        }"#;
        let mission = Mission::from_json(json).unwrap();
        assert_eq!(mission.squads[0].start.to_pos(), Pos::new(1000, -2000));
        assert_eq!(
            mission.squads[0].route(),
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

    #[test]
    fn broken_references_are_rejected() {
        let base = r#""name": "t", "position_report_interval_s": 0,
            "squads": [{ "callsign": "A", "start": { "x_m": 0, "y_m": 0 },
                       "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }]"#;
        let twice = format!(
            r#"{{ {base}, "drone": {{ "callsign": "A", "base": {{ "x_m": 0, "y_m": 0 }},
               "speed_mm_per_s": 1, "spot_range_m": 1 }} }}"#
        );
        assert!(Mission::from_json(&twice).is_err(), "callsign twice");
        let unknown = format!(
            r#"{{ {base}, "intel": [{{ "reliability": "probable", "observed_s": 0,
               "says": {{ "type": "objective_in", "building": "Nowhere" }} }}] }}"#
        );
        assert!(Mission::from_json(&unknown).is_err(), "unknown building");
        let none = r#"{ "name": "t", "position_report_interval_s": 0, "squads": [] }"#;
        assert!(Mission::from_json(none).is_err(), "no squad");
    }
}
