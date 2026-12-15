//! Battle generator (M10): turns a fight on the front map into a battle
//! mission (`Mission::battle`), and fights it out with a simple bot when the
//! player does not command it. Both run on the same simulation.
//!
//! Layout in local metres. Take: the squads start on a line at (0, 0), the
//! sector lies 300 m north. Hold: the squads start in the sector at (0, 0),
//! the attackers come in waves from the north.

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::SeedableRng;

use crate::catalog::UnitClass;
use crate::debrief::Outcome;
use crate::mission::{
    AreaSpec, BattleGoal, BattleSpec, BuildingSpec, EnemySpec, Mission, Point, SquadSpec,
    StressSpec, WaypointSpec,
};
use crate::operation::{RosterUnit, codename};
use crate::plan::Plan;
use crate::region::{Terrain, roll};
use crate::sim::Simulation;

/// Random stream of the battle generator.
const STREAM_SKIRMISH: u64 = 23;
/// Enemy fighters per point of front strength.
pub const FIGHTERS_PER_STRENGTH: u32 = 6;
/// Fighters in one enemy group at most.
const GROUP_MAX: u32 = 4;
/// Where the sector of a take lies.
const TAKE_SECTOR: (i64, i64) = (0, 300);
/// Squads see at least this far in a battle (muzzle flashes give groups away).
const BATTLE_SIGHT_M: i64 = 200;

/// Everything a battle is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BattleSetup {
    pub goal: BattleGoal,
    pub units: Vec<RosterUnit>,
    /// Enemy fighters in all.
    pub fighters: u32,
    pub terrain: Terrain,
    /// An outpost has buildings to fight from.
    pub outpost: Option<String>,
    pub region: String,
    pub seed: u64,
}

fn pt(x_m: i64, y_m: i64) -> Point {
    Point { x_m, y_m }
}

/// Splits `fighters` into groups of at most `GROUP_MAX`, as even as possible.
fn groups(fighters: u32) -> Vec<u32> {
    let n = fighters.div_ceil(GROUP_MAX).max(1);
    (0..n)
        .map(|i| fighters / n + u32::from(i < fighters % n))
        .filter(|&f| f > 0)
        .collect()
}

/// Cover in the sector: an outpost's buildings or the lie of the land.
fn cover(setup: &BattleSetup, rng: &mut ChaCha8Rng) -> Vec<BuildingSpec> {
    let names: &[&str] = match (setup.outpost.is_some(), setup.terrain) {
        (true, _) => &["Blockhouse", "Sheds"],
        (false, Terrain::Forest) => &["Treeline"],
        (false, Terrain::Hills) => &["Crest"],
        (false, Terrain::Mountains) => &["Rocks", "Ledge"],
        _ => &[],
    };
    let (cx, cy) = TAKE_SECTOR;
    names
        .iter()
        .enumerate()
        .map(|(i, name)| BuildingSpec {
            name: (*name).to_owned(),
            x_m: cx + if i == 0 { -20 } else { 25 } + roll(rng, -5, 5),
            y_m: cy + roll(rng, -10, 15),
            civilians: 0,
            guards: 0,
            objective: false,
        })
        .collect()
}

/// A complete battle mission.
pub fn generate(setup: &BattleSetup) -> Mission {
    let mut rng = ChaCha8Rng::seed_from_u64(setup.seed);
    rng.set_stream(STREAM_SKIRMISH);
    let mut m = Mission::from_json(
        r#"{ "name": "battle", "position_report_interval_s": 30, "squads": [{ "callsign": "X", "start": { "x_m": 0, "y_m": 0 },
             "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0 }] }"#,
    )
    .expect("the battle template is valid");

    let n = setup.units.len() as i64;
    let take = setup.goal == BattleGoal::Take;
    m.squads = setup
        .units
        .iter()
        .enumerate()
        .map(|(i, u)| {
            let st = u.class.stats();
            let x = (2 * i as i64 - (n - 1)) * if take { 25 } else { 12 };
            SquadSpec {
                callsign: u.callsign.clone(),
                start: pt(x, if take { 0 } else { roll(&mut rng, -8, 8) }),
                speed_mm_per_s: st.speed_mm_per_s,
                speed_jitter_mm_per_s: st.jitter_mm_per_s,
                spot_range_m: st.spot_range_m.max(BATTLE_SIGHT_M),
                route: Vec::new(),
                stress_factor_pct: st.stress_factor_pct,
                class: Some(u.class),
                signature_pct: st.signature_pct,
                subdue_bonus_pct: 0,
                power: u.class.power(),
                strength_pct: u32::from(u.strength),
            }
        })
        .collect();

    let sizes = groups(setup.fighters);
    m.enemies = sizes
        .iter()
        .enumerate()
        .map(|(i, &strength)| {
            let k = i as i64;
            if take {
                let (cx, cy) = TAKE_SECTOR;
                let x = cx + (k % 3 - 1) * 22 + roll(&mut rng, -6, 6);
                let y = cy + (k / 3) * 18 + roll(&mut rng, -8, 8);
                EnemySpec {
                    id: format!("G{}", i + 1),
                    strength,
                    start: pt(x, y),
                    patrol: Vec::new(),
                    speed_mm_per_s: 0,
                    delay_s: 0,
                    assault: false,
                }
            } else {
                // Waves of two groups, 20 s apart, from the north arc.
                let x = (k % 3 - 1) * 120 + roll(&mut rng, -30, 30);
                EnemySpec {
                    id: format!("G{}", i + 1),
                    strength,
                    start: pt(x, 380 + roll(&mut rng, 0, 40)),
                    patrol: vec![pt(x / 6, 10 + roll(&mut rng, -10, 10))],
                    speed_mm_per_s: 1200,
                    delay_s: (k / 2) as u64 * 20,
                    assault: true,
                }
            }
        })
        .collect();
    if take {
        m.buildings = cover(setup, &mut rng);
    }

    let (cx, cy) = if take { TAKE_SECTOR } else { (0, 0) };
    let place = setup
        .outpost
        .clone()
        .unwrap_or_else(|| terrain_name(setup.terrain).to_owned());
    m.battle = Some(BattleSpec {
        goal: setup.goal,
        sector: AreaSpec {
            name: place.clone(),
            x_m: cx,
            y_m: cy,
            radius_m: if take { 45 } else { 50 },
        },
        hold_s: 30,
        fire_range_m: 150,
    });
    // Where the squads fall back to when the player calls the battle off.
    m.exfil = Some(AreaSpec {
        name: "Rally Point".into(),
        x_m: 0,
        y_m: if take { -20 } else { -250 },
        radius_m: 40,
    });
    m.time_limit_s = if take { 900 } else { 420 };
    m.position_report_interval_s = 30;
    m.enemy_detect_range_m = 0;
    m.name = format!("Battle {}", codename(setup.seed));
    m.text_key = Some(match setup.goal {
        BattleGoal::Take => "battle_take".into(),
        BattleGoal::Hold => "battle_hold".into(),
    });
    m.text_params = BTreeMap::from([
        ("place".to_owned(), place),
        ("region".to_owned(), setup.region.clone()),
    ]);
    m.stress = Some(StressSpec {
        new_contact: 5,
        near_per_s: 0,
        near_m: 0,
        alarm: 0,
        cut_off_per_10s: 0,
        cut_off_after_s: 0,
        say_again: 5,
        spotted_again: 0,
        calm_per_10s: 3,
    });
    m
}

fn terrain_name(terrain: Terrain) -> &'static str {
    match terrain {
        Terrain::Forest => "Woodland",
        Terrain::Hills => "High Ground",
        Terrain::Mountains => "Pass",
        Terrain::Coast | Terrain::Sea => "Shore",
        Terrain::Plains => "Open Ground",
    }
}

/// The plan the bot fights with: take goes straight for the sector, hold
/// stays put.
pub fn bot_plan(mission: &Mission) -> Plan {
    let mut plan = Plan::suggested(mission);
    if let Some(b) = mission
        .battle
        .as_ref()
        .filter(|b| b.goal == BattleGoal::Take)
    {
        for (i, squad) in plan.squads.iter_mut().enumerate() {
            let x = mission.squads[i].start.x_m / 3;
            squad.route = vec![
                WaypointSpec {
                    name: b.sector.name.clone(),
                    x_m: b.sector.x_m + x,
                    y_m: b.sector.y_m,
                }
                .to_waypoint(),
            ];
        }
    }
    plan
}

/// How a battle went: the outcome and each squad's strength at the end
/// (percent, in the order of `BattleSetup::units`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BattleResult {
    pub outcome: Outcome,
    pub strengths: Vec<u32>,
}

/// Fights the battle out without the player: the same simulation, no orders.
pub fn auto_resolve(setup: &BattleSetup) -> BattleResult {
    let mission = generate(setup);
    let mut sim = Simulation::new(&mission, setup.seed, &bot_plan(&mission), Vec::new());
    loop {
        sim.step();
        if let (Some(outcome), Some(debrief)) = (sim.outcome(), sim.debrief()) {
            return BattleResult {
                outcome,
                strengths: debrief.units.iter().map(|u| u.strength).collect(),
            };
        }
    }
}

/// Squads for a garrison of this much firepower (rifle squads, at least one).
pub fn garrison(power: u32) -> Vec<RosterUnit> {
    let n = power.div_ceil(UnitClass::Rifle.power()).clamp(1, 6);
    (0..n)
        .map(|i| RosterUnit::new(format!("Guard {}", i + 1), UnitClass::Rifle))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(goal: BattleGoal, units: usize, fighters: u32) -> BattleSetup {
        BattleSetup {
            goal,
            units: (0..units)
                .map(|i| RosterUnit::new(format!("S{i}"), UnitClass::Rifle))
                .collect(),
            fighters,
            terrain: Terrain::Plains,
            outpost: Some("Mill".into()),
            region: "Vell".into(),
            seed: 5,
        }
    }

    #[test]
    fn fighters_split_into_small_groups() {
        assert_eq!(groups(9), vec![3, 3, 3]);
        assert_eq!(groups(10), vec![4, 3, 3]);
        assert_eq!(groups(2), vec![2]);
        assert_eq!(groups(0), Vec::<u32>::new());
    }

    #[test]
    fn a_generated_battle_is_a_valid_mission() {
        for goal in [BattleGoal::Take, BattleGoal::Hold] {
            let m = generate(&setup(goal, 3, 10));
            m.check_for_tests().unwrap();
            assert_eq!(m.squads.len(), 3);
            assert_eq!(m.enemies.iter().map(|e| e.strength).sum::<u32>(), 10);
            assert_eq!(m.battle.as_ref().unwrap().goal, goal);
        }
    }

    #[test]
    fn an_outpost_has_cover_and_open_ground_has_none() {
        let mut s = setup(BattleGoal::Take, 1, 4);
        assert_eq!(generate(&s).buildings.len(), 2);
        s.outpost = None;
        assert!(generate(&s).buildings.is_empty());
    }

    #[test]
    fn hold_attackers_come_in_waves() {
        let m = generate(&setup(BattleGoal::Hold, 2, 16));
        let delays: Vec<u64> = m.enemies.iter().map(|e| e.delay_s).collect();
        assert_eq!(delays, vec![0, 0, 20, 20]);
        assert!(m.enemies.iter().all(|e| e.assault));
    }

    #[test]
    fn more_squads_beat_the_same_enemy_more_often() {
        let wins = |units| {
            (0..20)
                .filter(|&seed| {
                    let mut s = setup(BattleGoal::Take, units, 9);
                    s.seed = seed;
                    auto_resolve(&s).outcome == Outcome::Success
                })
                .count()
        };
        assert!(wins(3) > wins(1), "{} vs {}", wins(3), wins(1));
    }

    #[test]
    fn auto_resolve_is_deterministic() {
        let s = setup(BattleGoal::Hold, 2, 10);
        assert_eq!(auto_resolve(&s), auto_resolve(&s));
        assert_eq!(auto_resolve(&s).strengths.len(), 2);
    }

    #[test]
    fn a_battle_debrief_grades_the_losses() {
        let m = generate(&setup(BattleGoal::Take, 2, 6));
        let mut sim = Simulation::new(&m, 1, &bot_plan(&m), Vec::new());
        while sim.outcome().is_none() {
            sim.step();
        }
        let d = sim.debrief().unwrap();
        let own = d
            .gradings
            .iter()
            .find(|g| g.criterion == crate::debrief::Criterion::OwnPeople)
            .unwrap();
        assert!(matches!(
            own.detail,
            crate::debrief::Detail::Casualties { .. }
        ));
        assert!(
            d.gradings
                .iter()
                .all(|g| g.criterion != crate::debrief::Criterion::Civilians)
        );
        assert_eq!(d.enemies.iter().map(|e| e.strength).sum::<u32>(), 6);
    }

    #[test]
    fn calling_a_battle_off_ends_it_at_the_rally_point() {
        use crate::command::{Codeword, Command, ScheduledCommand};
        let m = generate(&setup(BattleGoal::Take, 1, 3));
        let abort = ScheduledCommand::new(
            crate::geom::Tick(10),
            Command::Codeword {
                word: Codeword::Abort,
            },
        );
        let mut sim = Simulation::new(&m, 1, &Plan::suggested(&m), vec![abort]);
        for _ in 0..3000 {
            sim.step();
        }
        assert_eq!(sim.outcome(), Some(Outcome::Aborted));
    }

    #[test]
    fn a_garrison_has_rifle_squads_for_its_power() {
        assert_eq!(garrison(20).len(), 5);
        assert_eq!(garrison(1).len(), 1);
    }
}

/// Win rates of the bot by squads and enemy strength, to compare with the
/// front's odds formula. `cargo test -p sim --release --lib skirmish_balance -- --ignored --nocapture`
#[cfg(test)]
mod skirmish_balance {
    use super::*;
    use crate::front::chance;

    #[test]
    #[ignore]
    fn show() {
        for goal in [BattleGoal::Take, BattleGoal::Hold] {
            println!("{goal:?}: rifles x strength -> sim win % (formula %)");
            for rifles in 1..=4u32 {
                let mut line = format!("{rifles} rifle(s):");
                for strength in 1..=6u32 {
                    let wins = (0..40u64)
                        .filter(|&seed| {
                            let s = BattleSetup {
                                goal,
                                units: garrison(rifles * 4),
                                fighters: strength * FIGHTERS_PER_STRENGTH,
                                terrain: Terrain::Plains,
                                outpost: (goal == BattleGoal::Take).then(|| "Mill".into()),
                                region: "R".into(),
                                seed,
                            };
                            auto_resolve(&s).outcome == Outcome::Success
                        })
                        .count();
                    let formula = chance(rifles * 4, strength * 5);
                    line += &format!(" {:>3}({:>2})", wins * 100 / 40, formula);
                }
                println!("{line}");
            }
        }
    }
}
