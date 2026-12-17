//! Mission data as loaded from `missions/*.json` (architecture rule 4).

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::catalog::UnitClass;
use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::Reliability;
use crate::tutorial::TutorialSpec;

/// Random stream that picks the variant. The simulation's own streams are 0 to 9.
const STREAM_VARIANT: u64 = 10;

/// A mission file. Distances are given in metres, speeds in mm/s, times in seconds.
/// Everything below `squads` is optional, so small test missions stay small.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub name: String,
    /// Key of the mission texts in the language file (`mission.<key>.*`).
    #[serde(default)]
    pub text_key: Option<String>,
    /// Values for the `{placeholders}` in the mission texts (generated operations, M8).
    #[serde(default)]
    pub text_params: BTreeMap<String, String>,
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
    /// Shared radio channel with interference. `None`: every report goes straight
    /// through after `radio_delay_s` (M1 to M4 behaviour).
    #[serde(default)]
    pub radio: Option<RadioSpec>,
    /// Stress of the squads. `None`: squads never get stressed.
    #[serde(default)]
    pub stress: Option<StressSpec>,
    /// Squads may subdue enemy groups (M7). `None`: they cannot.
    #[serde(default)]
    pub subdue: Option<SubdueSpec>,
    /// After an alarm, the nearest moving enemy group searches the spot for this long.
    /// 0: nobody searches.
    #[serde(default)]
    pub alarm_search_s: u64,
    /// After an alarm, enemies notice squads this much further away (percent).
    #[serde(default)]
    pub alarm_detect_bonus_pct: i64,
    /// Ways the night can be set up. The seed picks one (`Mission::for_seed`).
    #[serde(default)]
    pub variants: Vec<VariantSpec>,
    /// Training steps (M6). Only the training mission has them.
    #[serde(default)]
    pub tutorial: Option<TutorialSpec>,
    /// How much squads weave off the straight line: the most they drift
    /// sideways, in percent of their step (70: about 35°). 0: ruler-straight
    /// (test missions).
    #[serde(default)]
    pub squad_sway_pct: i64,
    /// Always played with this seed (training: the same run every time).
    #[serde(default)]
    pub fixed_seed: Option<u64>,
    /// Id of the mission the debrief offers next (story order), if any.
    #[serde(default)]
    pub next_mission: Option<String>,
    /// Name of the variant this mission was resolved to. Set by `for_seed`.
    #[serde(skip)]
    pub variant: Option<String>,
    /// A fight for a sector instead of getting something out (M10).
    #[serde(default)]
    pub battle: Option<BattleSpec>,
}

/// What a battle mission is won by (M10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleGoal {
    /// Clear the sector of fighting enemies and hold it for `hold_s`.
    Take,
    /// Still hold the sector when time runs out (or every attacker is beaten).
    Hold,
}

/// A battle mission (M10): squads and enemy groups in range of each other
/// fire, wear each other down and fall back.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleSpec {
    pub goal: BattleGoal,
    pub sector: AreaSpec,
    /// Take: how long a squad must stand in the cleared sector. Hold: how long
    /// the enemy may stand in it alone before it is lost.
    #[serde(default = "default_hold_s")]
    pub hold_s: u64,
    /// Groups this close exchange fire, in metres.
    #[serde(default = "default_fire_range_m")]
    pub fire_range_m: i64,
}

fn default_hold_s() -> u64 {
    60
}

fn default_fire_range_m() -> i64 {
    150
}

/// The radio net (DESIGN.md "Funk"): one channel, interference by distance,
/// dead zones and the sender's stress.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadioSpec {
    /// Where Control's antenna stands.
    pub control: Point,
    /// Chance that any call is garbled, in percent.
    pub base_garble_pct: u32,
    /// Extra chance at `range_m` from Control and beyond (linear up to there).
    pub range_garble_pct: u32,
    pub range_m: i64,
    /// Extra chance for a fully stressed sender.
    pub stress_garble_pct: u32,
    /// Places where no call gets in or out.
    #[serde(default)]
    pub dead_zones: Vec<AreaSpec>,
}

/// How squads get stressed. Amounts in stress points (0 to 100).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StressSpec {
    pub new_contact: u32,
    /// Per second while an enemy is within `near_m`.
    pub near_per_s: u32,
    pub near_m: i64,
    pub alarm: u32,
    /// Per 10 seconds in a dead zone after `cut_off_after_s`.
    pub cut_off_per_10s: u32,
    pub cut_off_after_s: u64,
    pub say_again: u32,
    /// Spotted again by a searching enemy.
    pub spotted_again: u32,
    /// Calm-down per 10 seconds while nothing stressful happens.
    pub calm_per_10s: u32,
}

/// Rules of engagement for subduing enemy groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubdueRules {
    /// A takedown that turns loud breaks the rules, unless the squad had
    /// already been spotted (self-defence).
    #[default]
    SilentOnly,
    /// Loud is allowed.
    Any,
}

/// How subduing an enemy group works (M7). Chances in percent, times in seconds.
/// Every field has a default, so `"subdue": {}` is a valid mission entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SubdueSpec {
    pub rules: SubdueRules,
    /// The group must be this close when the order comes.
    pub range_m: i64,
    /// Closing in before the attempt is decided.
    pub approach_s: u64,
    /// After a silent takedown the squad is busy detaining the group.
    pub detain_s: u64,
    /// Chance against a single enemy, calm and briefed for `fast`.
    pub chance_pct: i64,
    /// Less for every enemy beyond the first.
    pub per_extra_enemy_pct: i64,
    /// More when the squad moves quietly.
    pub quiet_bonus_pct: i64,
    /// More for every other squad within `range_m` of the group.
    pub support_pct: i64,
    pub tense_malus_pct: i64,
    pub shaken_malus_pct: i64,
    /// Chance that one enemy slips away unnoticed (groups of two or more).
    pub slip_tense_pct: u32,
    pub slip_shaken_pct: u32,
    /// The one who slipped away raises the alarm after this long.
    pub escape_alarm_min_s: u64,
    pub escape_alarm_max_s: u64,
    /// Stress a squad takes when a takedown turns loud.
    pub failed_stress: u32,
}

impl Default for SubdueSpec {
    fn default() -> Self {
        Self {
            rules: SubdueRules::SilentOnly,
            range_m: 40,
            approach_s: 15,
            detain_s: 60,
            chance_pct: 65,
            per_extra_enemy_pct: 20,
            quiet_bonus_pct: 10,
            support_pct: 15,
            tense_malus_pct: 15,
            shaken_malus_pct: 30,
            slip_tense_pct: 25,
            slip_shaken_pct: 50,
            escape_alarm_min_s: 30,
            escape_alarm_max_s: 90,
            failed_stress: 30,
        }
    }
}

/// One way the night can be: who is where. Replaces the base mission's enemies
/// and intel when given, and sets the occupants of the named buildings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantSpec {
    pub name: String,
    #[serde(default)]
    pub enemies: Option<Vec<EnemySpec>>,
    #[serde(default)]
    pub intel: Option<Vec<IntelSpec>>,
    #[serde(default)]
    pub occupants: Vec<OccupantSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OccupantSpec {
    pub building: String,
    #[serde(default)]
    pub civilians: u32,
    #[serde(default)]
    pub guards: u32,
    #[serde(default)]
    pub objective: bool,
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
    /// Waits this long before it starts moving (M10: attack waves).
    #[serde(default)]
    pub delay_s: u64,
    /// Walks its patrol once and stays at the end instead of looping (M10:
    /// an attack on the sector).
    #[serde(default)]
    pub assault: bool,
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
    /// How much stress the squad takes, in percent (experience). Default 100.
    #[serde(default = "full")]
    pub stress_factor_pct: u32,
    /// What the unit is (M8). `None`: a plain squad, as in the story missions.
    #[serde(default)]
    pub class: Option<UnitClass>,
    /// How easy the squad is to notice, in percent of the enemy's detection
    /// range (a tank is loud, a recon team is not). Default 100.
    #[serde(default = "full")]
    pub signature_pct: u32,
    /// Added to the chance of a silent takedown by this squad, in percent.
    #[serde(default)]
    pub subdue_bonus_pct: i64,
    /// Firepower in a battle at full strength (M10). Default 4, a rifle squad.
    #[serde(default = "rifle_power")]
    pub power: u32,
    /// Fighting strength at the start, percent (M10: losses from earlier battles).
    #[serde(default = "full")]
    pub strength_pct: u32,
}

fn full() -> u32 {
    100
}

fn rifle_power() -> u32 {
    4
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

    /// The mission as the seed sets it up: one of the variants, picked by the
    /// seed. Without variants, the mission itself. The result has no variants left.
    pub fn for_seed(&self, seed: u64) -> Mission {
        if self.variants.is_empty() {
            return self.clone();
        }
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(STREAM_VARIANT);
        let index = (rng.next_u64() % self.variants.len() as u64) as usize;
        self.with_variant(index)
    }

    /// The mission set up as the variant with this name, if there is one.
    pub fn variant_named(&self, name: &str) -> Option<Mission> {
        let index = self.variants.iter().position(|v| v.name == name)?;
        Some(self.with_variant(index))
    }

    fn with_variant(&self, index: usize) -> Mission {
        let variant = &self.variants[index];
        let mut m = self.clone();
        m.variants = Vec::new();
        m.variant = Some(variant.name.clone());
        if let Some(enemies) = &variant.enemies {
            m.enemies = enemies.clone();
        }
        if let Some(intel) = &variant.intel {
            m.intel = intel.clone();
        }
        for o in &variant.occupants {
            if let Some(b) = m.buildings.iter_mut().find(|b| b.name == o.building) {
                b.civilians = o.civilians;
                b.guards = o.guards;
                b.objective = o.objective;
            }
        }
        m
    }

    /// Checks what serde cannot: names are unique and references exist.
    /// Every variant must be a valid mission, and must offer the same recon
    /// (same tips at the same prices), so the menu gives nothing away.
    fn check(&self) -> Result<(), String> {
        self.check_one()?;
        let mut names = HashSet::new();
        for (i, v) in self.variants.iter().enumerate() {
            if !names.insert(&v.name) {
                return Err(format!("variant {:?} is listed twice", v.name));
            }
            for o in &v.occupants {
                if self.building(&o.building).is_none() {
                    return Err(format!(
                        "variant {:?} names unknown building {:?}",
                        v.name, o.building
                    ));
                }
            }
            let m = self.with_variant(i);
            let prices = |m: &Mission| m.intel.iter().map(|t| t.cost).collect::<Vec<_>>();
            if prices(&m) != prices(self) {
                return Err(format!(
                    "variant {:?} must offer the same tips at the same prices",
                    v.name
                ));
            }
            m.check_one()
                .map_err(|e| format!("variant {:?}: {e}", v.name))?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn check_for_tests(&self) -> Result<(), String> {
        self.check()
    }

    fn check_one(&self) -> Result<(), String> {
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
            if let IntelClaim::ObjectiveIn { building } = &tip.says
                && !buildings.contains(building)
            {
                return Err(format!("intel names unknown building {building:?}"));
            }
        }
        if self.buildings.iter().filter(|b| b.objective).count() > 1 {
            return Err("only one building can hold the objective".into());
        }
        if let Some(b) = &self.battle
            && (b.sector.radius_m <= 0 || b.fire_range_m <= 0)
        {
            return Err("a battle needs a sector and a fire range above 0".into());
        }
        if let Some(tutorial) = &self.tutorial {
            if self.text_key.is_none() {
                return Err("a tutorial needs the mission's text_key for its texts".into());
            }
            tutorial.check()?;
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
    fn subdue_rules_have_defaults() {
        let m = Mission::from_json(
            r#"{ "name": "t", "position_report_interval_s": 0, "subdue": { "rules": "any" },
                 "squads": [{ "callsign": "E", "start": { "x_m": 0, "y_m": 0 },
                              "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }] }"#,
        )
        .unwrap();
        let spec = m.subdue.unwrap();
        assert_eq!(spec.rules, SubdueRules::Any);
        assert_eq!(spec.range_m, 40);
        assert_eq!(spec.chance_pct, 65);
    }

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

    #[test]
    fn the_seed_picks_the_variant() {
        let m = Mission::from_json(NACHTLICHT).unwrap();
        assert_eq!(m.variants.len(), 3);
        let mut seen = HashSet::new();
        for seed in 0..30 {
            let a = m.for_seed(seed);
            assert_eq!(a, m.for_seed(seed), "same seed, same night");
            assert!(a.variants.is_empty());
            assert_eq!(a.buildings.iter().filter(|b| b.objective).count(), 1);
            seen.insert(a.variant.clone().unwrap());
        }
        assert_eq!(seen.len(), 3, "every variant comes up: {seen:?}");
        // The informant is wrong about a different detail each night.
        let night = |name: &str| m.variant_named(name).unwrap();
        let held_in = |m: &Mission| {
            m.buildings
                .iter()
                .find(|b| b.objective)
                .unwrap()
                .name
                .clone()
        };
        let free_tip = |m: &Mission| match &m.intel[0].says {
            IntelClaim::ObjectiveIn { building } => building.clone(),
            other => panic!("{other:?}"),
        };
        assert_ne!(free_tip(&night("barn")), held_in(&night("barn")));
        assert_eq!(free_tip(&night("workshop")), held_in(&night("workshop")));
        assert_eq!(free_tip(&night("silo")), held_in(&night("silo")));
        assert_ne!(night("workshop").enemies, night("silo").enemies);
    }

    #[test]
    fn variants_must_be_valid_and_give_nothing_away() {
        let with = |variant: &str| {
            format!(
                r#"{{ "name": "t", "position_report_interval_s": 0,
                  "squads": [{{ "callsign": "A", "start": {{ "x_m": 0, "y_m": 0 }},
                             "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }}],
                  "buildings": [{{ "name": "Barn", "x_m": 1, "y_m": 1 }}],
                  "intel": [{{ "cost": 1, "reliability": "probable", "observed_s": 0,
                     "says": {{ "type": "objective_in", "building": "Barn" }} }}],
                  "variants": [{variant}] }}"#
            )
        };
        assert!(Mission::from_json(&with(r#"{ "name": "a" }"#)).is_ok());
        let unknown = r#"{ "name": "a", "occupants": [{ "building": "Silo" }] }"#;
        assert!(
            Mission::from_json(&with(unknown)).is_err(),
            "unknown building"
        );
        let pricier = r#"{ "name": "a", "intel": [{ "cost": 2, "reliability": "probable",
            "observed_s": 0, "says": { "type": "objective_in", "building": "Barn" } }] }"#;
        assert!(
            Mission::from_json(&with(pricier)).is_err(),
            "tip prices differ"
        );
        let twice = r#"{ "name": "a" }, { "name": "a" }"#;
        assert!(Mission::from_json(&with(twice)).is_err(), "name twice");
    }
}
