//! Battles (M10): squads and enemy groups in range of each other exchange fire
//! every few seconds, wear each other down and fall back. Abstract on purpose:
//! no single shots, no aiming, just strength against strength.
//!
//! A squad's strength is a percentage (kept in thousandths); an enemy group's
//! is its number of fighters. A squad at 40 % falls back to its start on its
//! own, at 0 % it is out of action. An enemy group at 40 % of its fighters
//! breaks and runs; at 0 it is wiped out.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::RngCore;

use crate::debrief::{FailReason, Outcome};
use crate::geom::{Pos, Tick, Waypoint};
use crate::mission::{BattleGoal, BattleSpec};
use crate::picture::UnitKind;
use crate::report::ReportKind;
use crate::world::{Outbox, WorldState};

/// A squad at full strength (100 % in thousandths).
pub(crate) const FULL: u32 = 100_000;
/// One combat round every this often.
pub const ROUND: Tick = Tick::from_secs(2);
/// Damage one enemy fighter does to a squad per round, in thousandths of a percent.
const ENEMY_FIRE: u32 = 1_000;
/// Below this share of its strength a squad falls back on its own (percent).
const FALL_BACK_PCT: u32 = 40;
/// Below this share of its fighters an enemy group breaks (percent), rolled
/// per group and battle.
const BREAK_MIN: u32 = 20;
const BREAK_MAX: u32 = 70;
/// The squads' form for the day (percent of their firepower).
const FORM_MIN: u32 = 40;
const FORM_MAX: u32 = 160;
/// Enemies this close to a building fight from cover (mm).
const COVER_RANGE: i64 = 40_000;
/// Fire into cover does this much (percent).
const COVER_PCT: u32 = 70;
/// A squad defending its own sector, or standing still, takes this much (percent).
const DUG_IN_PCT: u32 = 85;
const HALTED_PCT: u32 = 80;
/// A broken group runs this far away from the sector (mm).
const RUN_AWAY: i64 = 300_000;
/// Stress per round under fire.
const UNDER_FIRE_STRESS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Battle {
    pub goal: BattleGoal,
    pub centre: Pos,
    pub radius: i64,
    pub hold: Tick,
    pub range: i64,
    /// Take: since when a squad stands in the cleared sector. Hold: since when
    /// the enemy stands in it alone.
    pub since: Option<Tick>,
    /// How the squads and the enemy fight today, in percent (rolled in the
    /// first round).
    pub form: Option<(u32, u32)>,
}

impl Battle {
    pub fn new(spec: &BattleSpec) -> Self {
        Self {
            goal: spec.goal,
            centre: spec.sector.centre(),
            radius: spec.sector.radius(),
            hold: Tick::from_secs(spec.hold_s),
            range: spec.fire_range_m.max(0) * 1000,
            since: None,
            form: None,
        }
    }

    fn inside(&self, pos: Pos) -> bool {
        self.centre.distance_to(pos) <= self.radius
    }
}

/// A number from 50 to 150: how well a round went.
fn luck(rng: &mut ChaCha8Rng) -> u32 {
    50 + rng.next_u32() % 101
}

impl WorldState {
    /// Squads still able to fight.
    fn effective(&self) -> impl Iterator<Item = usize> + '_ {
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.kind == UnitKind::Squad && u.strength > 0)
            .map(|(i, _)| i)
    }

    fn nearest_enemy(&self, pos: Pos, range: i64) -> Option<usize> {
        self.enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.fighting() && e.pos.distance_to(pos) <= range)
            .min_by_key(|(e, enemy)| (enemy.pos.distance_to(pos), *e))
            .map(|(e, _)| e)
    }

    fn in_cover(&self, pos: Pos) -> bool {
        self.buildings
            .iter()
            .any(|b| b.pos().distance_to(pos) <= COVER_RANGE)
    }

    /// The contact number a unit gave this group, if it has seen it.
    fn label(&self, unit: usize, enemy: usize) -> Option<u32> {
        self.units[unit].sightings[enemy].map(|s| s.label)
    }

    /// One combat round, every `ROUND`. Returns what the squads report.
    pub fn resolve_combat(&mut self, now: Tick, rng: &mut ChaCha8Rng) -> Outbox {
        let mut out = Outbox::new();
        let Some(battle) = self.battle.clone() else {
            return out;
        };
        if now.0 == 0 || !now.0.is_multiple_of(ROUND.0) {
            return out;
        }
        let form = match battle.form {
            Some(form) => form,
            None => {
                // The day's luck: how well the squads shoot, how long each
                // enemy group stands. It keeps battles from being foregone.
                let mut pick = || FORM_MIN + rng.next_u32() % (FORM_MAX - FORM_MIN + 1);
                let form = (pick(), pick());
                for e in &mut self.enemies {
                    e.break_pct = BREAK_MIN + rng.next_u32() % (BREAK_MAX - BREAK_MIN + 1);
                }
                if let Some(b) = &mut self.battle {
                    b.form = Some(form);
                }
                form
            }
        };
        for e in &mut self.enemies {
            e.engaged = false;
        }
        let squads: Vec<usize> = self.effective().collect();
        let mut to_enemy = vec![0u32; self.enemies.len()];
        // Who hit the group last, so the right squad reports it broken.
        let mut shooter: Vec<Option<usize>> = vec![None; self.enemies.len()];
        let mut to_squad = vec![0u32; self.units.len()];
        let mut fired_on_by: Vec<Option<usize>> = vec![None; self.units.len()];

        for &i in &squads {
            let unit = &self.units[i];
            let Some(e) = self.nearest_enemy(unit.pos, battle.range) else {
                continue;
            };
            let mut fire = unit.power * (unit.strength / 1000) * luck(rng) / 100 * form.0 / 100;
            if self.in_cover(self.enemies[e].pos) {
                fire = fire * COVER_PCT / 100;
            }
            to_enemy[e] += fire;
            shooter[e] = Some(i);
            self.enemies[e].engaged = true;
        }
        for e in 0..self.enemies.len() {
            let enemy = &self.enemies[e];
            if !enemy.fighting() {
                continue;
            }
            let target = squads
                .iter()
                .copied()
                .filter(|&i| self.units[i].pos.distance_to(enemy.pos) <= battle.range)
                .min_by_key(|&i| (self.units[i].pos.distance_to(enemy.pos), i));
            let Some(i) = target else {
                continue;
            };
            let unit = &self.units[i];
            let mut fire = enemy.strength * ENEMY_FIRE * luck(rng) / 100 * form.1 / 100;
            if battle.goal == BattleGoal::Hold && battle.inside(unit.pos) {
                fire = fire * DUG_IN_PCT / 100;
            } else if !unit.is_moving() {
                fire = fire * HALTED_PCT / 100;
            }
            to_squad[i] += fire;
            fired_on_by[i] = Some(e);
            self.enemies[e].engaged = true;
        }

        for e in 0..self.enemies.len() {
            if to_enemy[e] == 0 {
                continue;
            }
            let enemy = &mut self.enemies[e];
            enemy.wounds += to_enemy[e];
            while enemy.wounds >= 1000 && enemy.strength > 0 {
                enemy.wounds -= 1000;
                enemy.strength -= 1;
            }
            let reporter = shooter[e].unwrap_or(0);
            if enemy.strength == 0 {
                if let Some(contact) = self.label(reporter, e) {
                    out.push((reporter, ReportKind::EnemyDestroyed { contact }));
                }
            } else if !enemy.routed
                && enemy.strength * 100 <= enemy.start_strength * enemy.break_pct
            {
                enemy.routed = true;
                enemy.engaged = false;
                let away = run_away(battle.centre, enemy.pos);
                enemy.retreat_to = Some(away);
                if let Some(contact) = self.label(reporter, e) {
                    out.push((reporter, ReportKind::EnemyBroken { contact }));
                }
            }
        }

        for &i in &squads {
            let damage = to_squad[i];
            let was = self.units[i].under_fire;
            self.units[i].under_fire = damage > 0;
            if damage == 0 {
                continue;
            }
            if !was {
                let contact = fired_on_by[i].and_then(|e| self.label(i, e));
                out.push((i, ReportKind::UnderFire { contact }));
            }
            self.stress(i, UNDER_FIRE_STRESS);
            let unit = &mut self.units[i];
            let before = unit.strength;
            unit.strength = unit.strength.saturating_sub(damage);
            let after = unit.strength;
            if after == 0 {
                unit.halted = true;
                unit.route.clear();
                unit.next = 0;
                out.push((i, ReportKind::OutOfAction));
            } else if !unit.falling_back && after * 100 <= FULL * FALL_BACK_PCT {
                unit.falling_back = true;
                unit.halted = false;
                unit.route = vec![Waypoint {
                    name: "Start".into(),
                    pos: unit.base,
                }];
                unit.next = 0;
                out.push((
                    i,
                    ReportKind::FallingBack {
                        strength: pct(after),
                    },
                ));
            } else if before / 20_000 > after / 20_000 {
                out.push((
                    i,
                    ReportKind::Casualties {
                        strength: pct(after),
                    },
                ));
            }
        }

        out.extend(self.watch_sector(now, &battle));
        out
    }

    /// Updates the sector clock and reports the sector clear when a squad
    /// first stands in it with no enemy left there (take).
    fn watch_sector(&mut self, now: Tick, battle: &Battle) -> Outbox {
        let mut out = Outbox::new();
        let enemy_in = self
            .enemies
            .iter()
            .any(|e| e.fighting() && battle.inside(e.pos));
        let squad_in = self.effective().find(|&i| battle.inside(self.units[i].pos));
        let since = match battle.goal {
            BattleGoal::Take => match squad_in {
                Some(i) if !enemy_in => {
                    if battle.since.is_none() {
                        out.push((i, ReportKind::SectorClear));
                    }
                    Some(battle.since.unwrap_or(now))
                }
                _ => None,
            },
            BattleGoal::Hold => {
                if enemy_in && squad_in.is_none() {
                    Some(battle.since.unwrap_or(now))
                } else {
                    None
                }
            }
        };
        if let Some(b) = &mut self.battle {
            b.since = since;
        }
        out
    }

    /// Whether the battle is decided after this tick. `limit` is the time limit
    /// (`Tick(0)`: none); `elapsed` the ticks played.
    pub fn battle_outcome(&self, elapsed: Tick, limit: Tick) -> Option<Outcome> {
        let battle = self.battle.as_ref()?;
        if self.effective().next().is_none() {
            return Some(Outcome::Failed {
                reason: FailReason::Overrun,
            });
        }
        let held_long = battle
            .since
            .is_some_and(|t| elapsed.0 >= t.0 + battle.hold.0);
        let squad_in = self.effective().any(|i| battle.inside(self.units[i].pos));
        match battle.goal {
            BattleGoal::Take => held_long.then_some(Outcome::Success),
            BattleGoal::Hold => {
                let beaten = !self.enemies.is_empty() && !self.enemies.iter().any(|e| e.fighting());
                if held_long {
                    Some(Outcome::Failed {
                        reason: FailReason::SectorLost,
                    })
                } else if squad_in && beaten {
                    Some(Outcome::Success)
                } else if limit.0 > 0 && elapsed >= limit {
                    Some(if squad_in {
                        Outcome::Success
                    } else {
                        Outcome::Failed {
                            reason: FailReason::SectorLost,
                        }
                    })
                } else {
                    None
                }
            }
        }
    }
}

/// Strength in whole percent, rounded up so a squad hanging on never reads 0.
fn pct(strength: u32) -> u32 {
    strength.div_ceil(1000)
}

/// A point `RUN_AWAY` further from the sector centre than `from`.
fn run_away(centre: Pos, from: Pos) -> Pos {
    let (dx, dy) = (from.x - centre.x, from.y - centre.y);
    let d = from.distance_to(centre).max(1);
    let (dx, dy) = if d < 1000 { (0, -1000) } else { (dx, dy) };
    let d = d.max(1000);
    Pos::new(from.x + dx * RUN_AWAY / d, from.y + dy * RUN_AWAY / d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Mission;
    use crate::plan::Plan;
    use crate::sim::Simulation;

    /// One squad "Eagle" at (0, 0), 1 m/s, sees 200 m. `extra` goes into the
    /// mission object (enemies, battle, time limit).
    fn mission(extra: &str) -> Mission {
        Mission::from_json(&format!(
            r#"{{ "name": "battle", "position_report_interval_s": 0,
                 "squads": [{{ "callsign": "Eagle", "start": {{ "x_m": 0, "y_m": 0 }},
                              "speed_mm_per_s": 1000, "speed_jitter_mm_per_s": 0, "spot_range_m": 200 }}],
                 {extra} }}"#
        ))
        .unwrap()
    }

    fn enemy(strength: u32, x_m: i64, y_m: i64) -> String {
        format!(
            r#"{{ "id": "E{x_m}", "strength": {strength}, "start": {{ "x_m": {x_m}, "y_m": {y_m} }} }}"#
        )
    }

    fn take(enemies: &[String]) -> Mission {
        mission(&format!(
            r#""time_limit_s": 900, "enemies": [{}],
               "battle": {{ "goal": "take", "hold_s": 20,
                            "sector": {{ "name": "Hill", "x_m": 100, "y_m": 0, "radius_m": 30 }} }}"#,
            enemies.join(",")
        ))
    }

    fn world(m: &Mission) -> WorldState {
        WorldState::new(m, &Plan::suggested(m))
    }

    fn rng() -> ChaCha8Rng {
        rand_chacha::rand_core::SeedableRng::seed_from_u64(7)
    }

    fn run(m: &Mission, seed: u64) -> (Simulation, Vec<ReportKind>) {
        let mut sim = Simulation::new(m, seed, &Plan::suggested(m), Vec::new());
        let mut reports = Vec::new();
        while sim.outcome().is_none() {
            reports.extend(sim.step().into_iter().map(|r| r.kind));
        }
        (sim, reports)
    }

    #[test]
    fn groups_in_range_wear_each_other_down() {
        let m = take(&[enemy(4, 120, 0)]);
        let mut w = world(&m);
        w.units[0].halted = true;
        w.resolve_combat(ROUND, &mut rng());
        assert!(w.units[0].strength < FULL);
        assert!(w.enemies[0].wounds > 0 || w.enemies[0].strength < 4);
    }

    #[test]
    fn a_weakened_squad_starts_weakened() {
        let mut m = take(&[]);
        m.squads[0].strength_pct = 45;
        assert_eq!(world(&m).units[0].strength, 45_000);
    }

    #[test]
    fn groups_out_of_range_do_not_fight() {
        let m = take(&[enemy(4, 400, 0)]);
        let mut w = world(&m);
        w.resolve_combat(ROUND, &mut rng());
        assert_eq!(w.units[0].strength, FULL);
        assert_eq!(w.enemies[0].wounds, 0);
    }

    #[test]
    fn combat_only_happens_once_a_round() {
        let m = take(&[enemy(4, 120, 0)]);
        let mut w = world(&m);
        w.resolve_combat(Tick(ROUND.0 + 1), &mut rng());
        assert_eq!(w.units[0].strength, FULL);
    }

    #[test]
    fn a_beaten_group_breaks_and_runs() {
        let m = take(&[enemy(5, 120, 0)]);
        let mut w = world(&m);
        w.enemies[0].strength = 2;
        w.enemies[0].wounds = 999;
        w.resolve_combat(ROUND, &mut rng());
        let e = &w.enemies[0];
        assert!(e.routed && !e.fighting());
        let away = e.retreat_to.unwrap();
        assert!(away.distance_to(Pos::from_metres(100, 0)) > 300_000);
    }

    #[test]
    fn a_squad_with_heavy_losses_falls_back_to_its_start() {
        let m = take(&[enemy(6, 120, 0)]);
        let mut w = world(&m);
        w.units[0].pos = Pos::from_metres(50, 0);
        w.units[0].strength = FULL * FALL_BACK_PCT / 100 + 1;
        let out = w.resolve_combat(ROUND, &mut rng());
        assert!(
            out.iter()
                .any(|(_, r)| matches!(r, ReportKind::FallingBack { .. }))
        );
        assert!(w.units[0].falling_back);
        assert_eq!(w.units[0].route[0].pos, Pos::from_metres(0, 0));
    }

    #[test]
    fn a_squad_at_zero_is_out_of_action_and_all_out_is_overrun() {
        let m = take(&[enemy(8, 120, 0)]);
        let mut w = world(&m);
        w.units[0].strength = 1;
        let out = w.resolve_combat(ROUND, &mut rng());
        assert!(out.iter().any(|(_, r)| *r == ReportKind::OutOfAction));
        assert_eq!(
            w.battle_outcome(ROUND, Tick(0)),
            Some(Outcome::Failed {
                reason: FailReason::Overrun
            })
        );
    }

    #[test]
    fn enemies_in_cover_take_less_fire() {
        let open = take(&[enemy(9, 120, 0)]);
        let mut covered = open.clone();
        covered.buildings =
            serde_json::from_str(r#"[{ "name": "Barn", "x_m": 125, "y_m": 0 }]"#).unwrap();
        let fire = |m: &Mission| {
            let mut w = world(m);
            w.units[0].power = 100;
            w.resolve_combat(ROUND, &mut rng());
            u32::from(9 - w.enemies[0].strength as u8) * 1000 + w.enemies[0].wounds
        };
        assert!(fire(&covered) < fire(&open));
    }

    #[test]
    fn a_squad_takes_a_lightly_held_sector() {
        let mut m = take(&[enemy(2, 110, 0)]);
        m.squads[0].route =
            serde_json::from_str(r#"[{ "name": "Hill", "x_m": 100, "y_m": 0 }]"#).unwrap();
        let (sim, reports) = run(&m, 3);
        assert_eq!(sim.outcome(), Some(Outcome::Success));
        assert!(reports.contains(&ReportKind::SectorClear));
        assert!(reports.iter().any(|r| matches!(
            r,
            ReportKind::EnemyBroken { .. } | ReportKind::EnemyDestroyed { .. }
        )));
    }

    #[test]
    fn a_strong_garrison_overruns_a_lone_squad() {
        let mut m = take(&[enemy(12, 110, 0), enemy(12, 100, 10)]);
        m.squads[0].route =
            serde_json::from_str(r#"[{ "name": "Hill", "x_m": 100, "y_m": 0 }]"#).unwrap();
        let (sim, _) = run(&m, 3);
        assert!(matches!(sim.outcome(), Some(Outcome::Failed { .. })));
    }

    fn hold(enemies: &[String]) -> Mission {
        mission(&format!(
            r#""time_limit_s": 300, "enemies": [{}],
               "battle": {{ "goal": "hold", "hold_s": 30,
                            "sector": {{ "name": "Ridge", "x_m": 0, "y_m": 0, "radius_m": 30 }} }}"#,
            enemies.join(",")
        ))
    }

    #[test]
    fn holding_until_time_runs_out_wins() {
        let m = hold(&[]);
        let (sim, _) = run(&m, 1);
        assert_eq!(sim.outcome(), Some(Outcome::Success));
        assert_eq!(sim.tick(), Tick::from_secs(300));
    }

    #[test]
    fn beating_every_attacker_wins_a_hold_early() {
        let attack = r#"{ "id": "A", "strength": 2, "start": { "x_m": 200, "y_m": 0 },
                          "patrol": [{ "x_m": 0, "y_m": 0 }], "speed_mm_per_s": 1500,
                          "assault": true }"#;
        let (sim, _) = run(&hold(&[attack.into()]), 2);
        assert_eq!(sim.outcome(), Some(Outcome::Success));
        assert!(sim.tick() < Tick::from_secs(300));
    }

    #[test]
    fn an_enemy_alone_in_the_sector_takes_it() {
        let mut m = hold(&[enemy(3, 10, 0)]);
        // The squad is elsewhere and cannot fight back.
        m.squads[0].start = serde_json::from_str(r#"{ "x_m": 900, "y_m": 0 }"#).unwrap();
        let (sim, _) = run(&m, 1);
        assert_eq!(
            sim.outcome(),
            Some(Outcome::Failed {
                reason: FailReason::SectorLost
            })
        );
        assert!(sim.tick() <= Tick::from_secs(40));
    }

    #[test]
    fn attack_waves_wait_and_stop_at_their_goal() {
        let attack = r#"{ "id": "A", "strength": 2, "start": { "x_m": 0, "y_m": 500 },
                          "patrol": [{ "x_m": 0, "y_m": 490 }], "speed_mm_per_s": 1000,
                          "delay_s": 5, "assault": true }"#;
        let m = hold(&[attack.into()]);
        let mut w = world(&m);
        for t in 0..Tick::from_secs(5).0 {
            w.advance_enemies(Tick(t));
        }
        assert_eq!(w.enemies[0].pos, Pos::from_metres(0, 500));
        for t in 50..400 {
            w.advance_enemies(Tick(t));
        }
        assert_eq!(w.enemies[0].pos, Pos::from_metres(0, 490));
    }

    #[test]
    fn same_seed_same_battle() {
        let mut m = take(&[enemy(5, 110, 0), enemy(3, 90, 20)]);
        m.squads[0].route =
            serde_json::from_str(r#"[{ "name": "Hill", "x_m": 100, "y_m": 0 }]"#).unwrap();
        let (a, ra) = run(&m, 9);
        let (b, rb) = run(&m, 9);
        assert_eq!(a.outcome(), b.outcome());
        assert_eq!(ra, rb);
    }

    #[test]
    fn a_battle_needs_a_sector() {
        let err = Mission::from_json(
            r#"{ "name": "x", "squads": [{ "callsign": "A", "start": { "x_m": 0, "y_m": 0 } }],
                 "battle": { "goal": "take",
                             "sector": { "name": "S", "x_m": 0, "y_m": 0, "radius_m": 0 } } }"#,
        );
        assert!(err.is_err());
    }
}
