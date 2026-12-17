//! Operation generator (M8): turns an outpost of the region, the units the
//! player sends and the base's support into a complete `Mission`. The result is
//! plain mission data, played by the same simulation as the story missions
//! (architecture rule 4: no mission needs its own code).
//!
//! Layout in local metres: the squads start around (0, 0), the outpost's
//! compound lies some 500 m to the north-east.

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::SeedableRng;
use serde::{Deserialize, Serialize};

use crate::catalog::UnitClass;
use crate::intel::Reliability;
use crate::mission::{
    AreaSpec, BuildingSpec, DelaySpec, DroneSpec, EnemySpec, IntelClaim, IntelSpec, Mission,
    OccupantSpec, PhaseLineSpec, Point, PostSpec, RadioSpec, ReconSpec, SquadSpec, StressSpec,
    SubdueSpec, VariantSpec, WaypointSpec,
};
use crate::region::{Outpost, OutpostKind, Terrain, pick, roll, shuffle};

/// Random stream of the generator.
const STREAM_OPERATION: u64 = 22;

/// A unit of the base's roster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterUnit {
    pub callsign: String,
    pub class: UnitClass,
    /// Fighting strength in percent (M10): losses stay until healed.
    #[serde(default = "full_strength")]
    pub strength: u8,
}

fn full_strength() -> u8 {
    100
}

impl RosterUnit {
    /// A new unit at full strength.
    pub fn new(callsign: impl Into<String>, class: UnitClass) -> Self {
        Self {
            callsign: callsign.into(),
            class,
            strength: 100,
        }
    }
}

/// What the base adds to every operation, by facility level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Support {
    pub radar: u8,
    pub airstrip: u8,
    pub hospital: u8,
}

const CODENAMES: [&str; 32] = [
    "Ember",
    "Glass",
    "Juniper",
    "Lodestone",
    "Saltmarsh",
    "Kestrel",
    "Quiet Harbour",
    "Tinder",
    "Larch",
    "Slate",
    "Lantern Rise",
    "Frostline",
    "Copper",
    "Thistle",
    "Mirror",
    "Undertow",
    "Ashfall",
    "Bellwether",
    "Cinder",
    "Driftwood",
    "Fieldstone",
    "Gossamer",
    "Hollowbrook",
    "Ironwood",
    "Keystone",
    "Marigold",
    "Nightjar",
    "Overcast",
    "Pale Moon",
    "Rookery",
    "Silver Birch",
    "Wayfarer",
];

const NO_GO: [&str; 5] = ["Village", "Clinic", "Minefield", "School", "Hamlet"];
const POST_SITES: [&str; 5] = ["Ridge", "Mill", "Water Tower", "Quarry", "Chapel"];
const DEAD_ZONES: [&str; 3] = ["Hollow", "Gully", "Ravine"];

fn buildings_of(kind: OutpostKind) -> &'static [&'static str] {
    match kind {
        OutpostKind::Camp => &["Barracks", "Mess Tent", "Armoury", "Watchtower", "Garage"],
        OutpostKind::Depot => &[
            "Warehouse",
            "Fuel Shed",
            "Office",
            "Loading Bay",
            "Gatehouse",
        ],
        OutpostKind::RadarSite => &["Radar Hut", "Generator", "Control Room", "Bunker", "Store"],
        OutpostKind::Harbour => &[
            "Boathouse",
            "Pier Office",
            "Net Store",
            "Warehouse",
            "Crane",
        ],
        OutpostKind::Airfield => &["Hangar", "Tower", "Fuel Store", "Crew Hut", "Workshop"],
        OutpostKind::Stronghold => &["Keep", "Gatehouse", "Bunker", "Armoury", "Command Post"],
    }
}

fn pt(x_m: i64, y_m: i64) -> Point {
    Point { x_m, y_m }
}

/// The codename of an operation against this outpost on this attempt.
pub fn codename(seed: u64) -> &'static str {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(STREAM_OPERATION + 1);
    pick(&mut rng, &CODENAMES)
}

/// Builds the mission. `seed` decides the layout; the simulation's seed later
/// picks one of the three variants (where the objective really is).
pub fn generate(
    outpost: &Outpost,
    region_name: &str,
    units: &[RosterUnit],
    support: Support,
    seed: u64,
) -> Mission {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(STREAM_OPERATION);
    let s = i64::from(outpost.strength);
    let (cx, cy) = (roll(&mut rng, 420, 520), roll(&mut rng, 330, 420));

    // Buildings around the compound's centre, at least 45 m apart.
    let mut names: Vec<&str> = buildings_of(outpost.kind).to_vec();
    shuffle(&mut rng, &mut names);
    let count = 3 + usize::from(s >= 3) + usize::from(s >= 5);
    let mut buildings: Vec<BuildingSpec> = Vec::new();
    for name in names.iter().take(count) {
        let mut pos = (cx, cy);
        for attempt in 0..40 {
            let r = 110 + attempt;
            let p = (cx + roll(&mut rng, -r, r), cy + roll(&mut rng, -r, r));
            let free = buildings
                .iter()
                .all(|b| (b.x_m - p.0).pow(2) + (b.y_m - p.1).pow(2) >= 45 * 45);
            if free {
                pos = p;
                break;
            }
        }
        buildings.push(BuildingSpec {
            name: (*name).to_owned(),
            x_m: pos.0,
            y_m: pos.1,
            civilians: 0,
            guards: 0,
            objective: false,
        });
    }

    // Shared by all variants: the way in is watched by a checkpoint, a patrol
    // walks around the compound; stronger outposts have more.
    let side = if roll(&mut rng, 0, 1) == 0 { 1 } else { -1 };
    // Unit vector to the compound (in thousandths) and its normal.
    let len = (cx * cx + cy * cy).isqrt();
    let (ux, uy) = (cx * 1000 / len, cy * 1000 / len);
    let along = |f: i64, lateral: i64| {
        let d = len * f / 100;
        pt(
            (ux * d - uy * lateral) / 1000,
            (uy * d + ux * lateral) / 1000,
        )
    };
    let checkpoint = along(roll(&mut rng, 52, 62), -side * roll(&mut rng, 10, 50));
    let ring = |r: i64, phase: i64| -> Vec<Point> {
        // Four corners of a diamond around the centre, starting at `phase`.
        let corners = [(r, 0), (0, r), (-r, 0), (0, -r)];
        (0..4)
            .map(|k| {
                let (dx, dy) = corners[((k + phase) % 4) as usize];
                pt(cx + dx, cy + dy)
            })
            .collect()
    };
    let mut shared = vec![EnemySpec {
        id: "checkpoint".into(),
        strength: 2,
        start: checkpoint,
        patrol: Vec::new(),
        speed_mm_per_s: 0,
        delay_s: 0,
        assault: false,
    }];
    let inner = ring(roll(&mut rng, 85, 105), roll(&mut rng, 0, 3));
    shared.push(EnemySpec {
        id: "patrol".into(),
        strength: 2,
        start: inner[0],
        patrol: inner[1..].to_vec(),
        speed_mm_per_s: 700,
        delay_s: 0,
        assault: false,
    });
    if s >= 3 {
        let outer = ring(roll(&mut rng, 135, 160), roll(&mut rng, 0, 3));
        shared.push(EnemySpec {
            id: "patrol-2".into(),
            strength: (1 + s / 3) as u32,
            start: outer[0],
            patrol: outer[1..].to_vec(),
            speed_mm_per_s: 600,
            delay_s: 0,
            assault: false,
        });
    }
    if s >= 5 {
        shared.push(EnemySpec {
            id: "gate".into(),
            strength: 3,
            start: along(80, side * 25),
            patrol: Vec::new(),
            speed_mm_per_s: 0,
            delay_s: 0,
            assault: false,
        });
    }

    // Three variants: the objective in one of three buildings, civilians in the
    // next, the third one empty (or with a reserve at strength 4+).
    let candidates: Vec<usize> = (0..3).collect();
    let guards_strength = (1 + s / 2) as u32;
    let wrong_tip = roll(&mut rng, 0, 99) < 30;
    let civilians = roll(&mut rng, 2, 5) as u32;
    let inside_guards = u32::from(s >= 2);
    let mut variants = Vec::new();
    for v in 0..3 {
        let obj = candidates[v];
        let civ = candidates[(v + 1) % 3];
        let empty = candidates[(v + 2) % 3];
        let at = |b: usize, dx: i64, dy: i64| pt(buildings[b].x_m + dx, buildings[b].y_m + dy);
        let mut enemies = vec![EnemySpec {
            id: "guards".into(),
            strength: guards_strength,
            start: at(obj, roll(&mut rng, -12, 12), roll(&mut rng, 8, 14)),
            patrol: Vec::new(),
            speed_mm_per_s: 0,
            delay_s: 0,
            assault: false,
        }];
        if s >= 4 {
            enemies.push(EnemySpec {
                id: "reserve".into(),
                strength: 2,
                start: at(empty, 10, -10),
                patrol: Vec::new(),
                speed_mm_per_s: 0,
                delay_s: 0,
                assault: false,
            });
        }
        enemies.extend(shared.iter().cloned());
        // The free tip names the right building, or (30 %) the empty one.
        let named = if wrong_tip { empty } else { obj };
        let guards_seen = enemies[0].start;
        let intel = vec![
            IntelSpec {
                cost: 0,
                reliability: Reliability::Probable,
                observed_s: -7200,
                says: IntelClaim::ObjectiveIn {
                    building: buildings[named].name.clone(),
                },
            },
            IntelSpec {
                cost: 1,
                reliability: Reliability::Probable,
                observed_s: -3600,
                says: IntelClaim::Enemy {
                    pos: pt(checkpoint.x_m + 4, checkpoint.y_m - 3),
                    strength: Some(2),
                },
            },
            IntelSpec {
                cost: 1,
                reliability: Reliability::Probable,
                observed_s: -5400,
                says: IntelClaim::Enemy {
                    pos: pt(guards_seen.x_m - 3, guards_seen.y_m + 4),
                    strength: Some(guards_strength),
                },
            },
            IntelSpec {
                cost: 2,
                reliability: Reliability::Unclear,
                observed_s: -1800,
                says: IntelClaim::Enemy {
                    pos: inner[0],
                    strength: None,
                },
            },
        ];
        variants.push(VariantSpec {
            name: buildings[obj].name.clone(),
            enemies: Some(enemies),
            intel: Some(intel),
            occupants: vec![
                OccupantSpec {
                    building: buildings[obj].name.clone(),
                    civilians: 0,
                    guards: inside_guards,
                    objective: true,
                },
                OccupantSpec {
                    building: buildings[civ].name.clone(),
                    civilians,
                    guards: 0,
                    objective: false,
                },
                OccupantSpec {
                    building: buildings[empty].name.clone(),
                    civilians: 0,
                    guards: 0,
                    objective: false,
                },
            ],
        });
    }
    // The base mission is the first variant, so it is valid on its own.
    let first = &variants[0];
    let base_enemies = first.enemies.clone().unwrap_or_default();
    let base_intel = first.intel.clone().unwrap_or_default();
    for o in &first.occupants {
        if let Some(b) = buildings.iter_mut().find(|b| b.name == o.building) {
            b.civilians = o.civilians;
            b.guards = o.guards;
            b.objective = o.objective;
        }
    }

    // Squads: on foot from the start line, by helicopter from a landing zone
    // near the compound, by boat from a landing spot on the water side.
    let mut ground = 0;
    let mut air = 0;
    let mut water = 0;
    let squads: Vec<SquadSpec> = units
        .iter()
        .map(|u| {
            let st = u.class.stats();
            let start = match u.class {
                UnitClass::AirAssault => {
                    air += 1;
                    let p = along(52, -side * (90 + 20 * air));
                    pt(p.x_m, p.y_m)
                }
                UnitClass::Boat if outpost.coastal => {
                    water += 1;
                    pt(cx + 230, cy - 140 + 20 * water)
                }
                _ => {
                    ground += 1;
                    pt(0, 25 * (ground - 1))
                }
            };
            SquadSpec {
                callsign: u.callsign.clone(),
                start,
                speed_mm_per_s: st.speed_mm_per_s,
                speed_jitter_mm_per_s: st.jitter_mm_per_s,
                spot_range_m: st.spot_range_m,
                route: Vec::new(),
                stress_factor_pct: st
                    .stress_factor_pct
                    .saturating_sub(15 * u32::from(support.hospital))
                    .max(30),
                class: Some(u.class),
                signature_pct: st.signature_pct,
                subdue_bonus_pct: st.subdue_bonus_pct,
                power: u.class.power(),
                strength_pct: 100,
            }
        })
        .collect();

    let no_go_name = *pick(&mut rng, &NO_GO);
    let no_go_centre = along(roll(&mut rng, 35, 45), side * roll(&mut rng, 85, 110));
    let mut sites: Vec<&str> = POST_SITES.to_vec();
    shuffle(&mut rng, &mut sites);
    let post_sites = vec![
        WaypointSpec {
            name: sites[0].into(),
            x_m: cx - roll(&mut rng, 20, 60),
            y_m: cy + roll(&mut rng, 110, 150),
        },
        WaypointSpec {
            name: sites[1].into(),
            x_m: cx + roll(&mut rng, 130, 170),
            y_m: cy - roll(&mut rng, 40, 80),
        },
    ];
    let hilly = matches!(outpost.terrain, Terrain::Hills | Terrain::Mountains);
    let dead_zones = if hilly || (outpost.terrain == Terrain::Forest && roll(&mut rng, 0, 1) == 0) {
        vec![AreaSpec {
            name: (*pick(&mut rng, &DEAD_ZONES)).into(),
            x_m: cx + roll(&mut rng, 90, 150),
            y_m: cy - roll(&mut rng, 140, 200),
            radius_m: roll(&mut rng, 35, 50),
        }]
    } else {
        Vec::new()
    };
    let detect = match outpost.terrain {
        Terrain::Forest => 15,
        Terrain::Mountains => 16,
        Terrain::Hills => 18,
        Terrain::Coast | Terrain::Sea => 22,
        Terrain::Plains => 24,
    } + s / 2;
    let radar = i64::from(support.radar);
    let codename = codename(seed);

    let mut text_params = BTreeMap::new();
    text_params.insert("codename".to_owned(), codename.to_owned());
    text_params.insert("outpost".to_owned(), outpost.name.clone());
    text_params.insert("region".to_owned(), region_name.to_owned());
    text_params.insert("no_go".to_owned(), no_go_name.to_owned());

    Mission {
        name: format!("Operation {codename}"),
        text_key: Some(format!("op_{}", outpost.objective.key())),
        text_params,
        time_limit_s: if s >= 5 { 2700 } else { 2400 },
        squads,
        position_report_interval_s: 60,
        radio_delay_s: DelaySpec { min: 1, max: 2 },
        enemies: base_enemies,
        enemy_detect_range_m: detect,
        intel: base_intel,
        recon: ReconSpec {
            points: 3 + 2 * u32::from(support.radar),
            post_cost: 2,
            drone_s_per_point: if support.airstrip >= 2 { 300 } else { 240 },
        },
        drone: (support.airstrip >= 1).then(|| DroneSpec {
            callsign: "Hawk".into(),
            base: pt(-30, -30),
            speed_mm_per_s: 12_000,
            spot_range_m: if support.airstrip >= 2 { 110 } else { 80 },
        }),
        observation_post: Some(PostSpec {
            callsign: "Owl".into(),
            spot_range_m: 150,
            sites: post_sites,
        }),
        buildings,
        exfil: Some(AreaSpec {
            name: "Pickup".into(),
            x_m: 45,
            y_m: -35,
            radius_m: 20,
        }),
        phase_lines: vec![
            PhaseLineSpec {
                name: "Red".into(),
                from: pt(-100, cy * 40 / 100),
                to: pt(cx + 250, cy * 40 / 100),
            },
            PhaseLineSpec {
                name: "Blue".into(),
                from: pt(-100, cy * 72 / 100),
                to: pt(cx + 250, cy * 72 / 100),
            },
        ],
        no_go_zones: vec![AreaSpec {
            name: no_go_name.into(),
            x_m: no_go_centre.x_m,
            y_m: no_go_centre.y_m,
            radius_m: roll(&mut rng, 40, 55),
        }],
        alarm_evacuate_s: 300,
        secure_range_m: 15,
        secure_s: 30,
        radio: Some(RadioSpec {
            control: pt(0, 0),
            base_garble_pct: 5,
            range_garble_pct: (20 - 5 * radar).max(5) as u32,
            range_m: 700 + 150 * radar,
            stress_garble_pct: 15,
            dead_zones,
        }),
        stress: Some(StressSpec {
            new_contact: 15,
            near_per_s: 1,
            near_m: 40,
            alarm: 25,
            cut_off_per_10s: 5,
            cut_off_after_s: 60,
            say_again: 5,
            spotted_again: 15,
            calm_per_10s: 1,
        }),
        subdue: Some(SubdueSpec::default()),
        alarm_search_s: 180,
        alarm_detect_bonus_pct: 50,
        variants,
        tutorial: None,
        // Squads weave about 35° off the line (dead reckoning gets a real spread).
        squad_sway_pct: 70,
        fixed_seed: None,
        next_mission: None,
        variant: None,
        battle: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::Region;

    fn units(classes: &[UnitClass]) -> Vec<RosterUnit> {
        classes
            .iter()
            .enumerate()
            .map(|(i, &class)| RosterUnit::new(format!("U{i}"), class))
            .collect()
    }

    #[test]
    fn same_seed_same_operation() {
        let r = Region::generate(5);
        let u = units(&[UnitClass::Rifle, UnitClass::Tank]);
        let a = generate(&r.outposts[2], &r.name, &u, Support::default(), 99);
        let b = generate(&r.outposts[2], &r.name, &u, Support::default(), 99);
        assert_eq!(a, b);
        let c = generate(&r.outposts[2], &r.name, &u, Support::default(), 100);
        assert_ne!(a, c);
    }

    #[test]
    fn every_generated_operation_is_a_valid_mission() {
        let all = units(&UnitClass::ALL);
        for seed in 0..40 {
            let r = Region::generate(seed);
            for o in &r.outposts {
                let support = Support {
                    radar: (seed % 3) as u8,
                    airstrip: (seed % 3) as u8,
                    hospital: (seed % 2) as u8,
                };
                let m = generate(o, &r.name, &all, support, seed * 31 + u64::from(o.id));
                let json_check = m.check_for_tests();
                assert_eq!(json_check, Ok(()), "seed {seed} outpost {}", o.name);
                assert_eq!(m.variants.len(), 3);
                assert_eq!(m.squads.len(), all.len());
                assert_eq!(m.drone.is_some(), support.airstrip > 0);
            }
        }
    }

    #[test]
    fn helicopters_land_close_and_boats_need_the_coast() {
        let r = Region::generate(11);
        let u = units(&[UnitClass::Rifle, UnitClass::AirAssault, UnitClass::Boat]);
        let inland = r.outposts.iter().find(|o| !o.coastal).unwrap();
        let m = generate(inland, &r.name, &u, Support::default(), 1);
        let dist = |p: Point| p.x_m * p.x_m + p.y_m * p.y_m;
        assert_eq!(m.squads[0].start, pt(0, 0));
        assert!(
            dist(m.squads[1].start) > 200 * 200,
            "landing zone near target"
        );
        assert_eq!(m.squads[2].start, pt(0, 25), "no coast: starts on foot");
    }

    #[test]
    fn stronger_outposts_have_more_enemies_and_the_hospital_calms() {
        let r = Region::generate(2);
        let u = units(&[UnitClass::Rifle]);
        let mut weak = r.outposts[0].clone();
        weak.strength = 1;
        let mut strong = weak.clone();
        strong.strength = 5;
        let total = |m: &Mission| m.enemies.iter().map(|e| e.strength).sum::<u32>();
        let a = generate(&weak, &r.name, &u, Support::default(), 3);
        let b = generate(&strong, &r.name, &u, Support::default(), 3);
        assert!(total(&b) > total(&a) + 4, "{} vs {}", total(&b), total(&a));
        let calm = Support {
            hospital: 1,
            ..Support::default()
        };
        let c = generate(&weak, &r.name, &u, calm, 3);
        assert_eq!(c.squads[0].stress_factor_pct, 85);
    }
}
