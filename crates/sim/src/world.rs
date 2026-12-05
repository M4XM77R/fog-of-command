//! The truth. Never leaves this crate (`pub(crate)`), see architecture rule 1.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::RngCore;

use crate::command::Command;
use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::Reliability;
use crate::mission::{EnemySpec, Mission};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorldState {
    pub squad: Squad,
    pub enemies: Vec<Enemy>,
}

/// An enemy group. Does not react to the squad (M3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Enemy {
    pub id: String,
    pub strength: u32,
    pub pos: Pos,
    /// Start point followed by the patrol points. Walked in a loop.
    circuit: Vec<Pos>,
    /// Index in `circuit` the group is heading for.
    next: usize,
    /// Speed in mm per tick.
    speed: i64,
}

/// What the squad remembers about one enemy group it has seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sighting {
    /// Contact number the squad gave this group (C1, C2, ...).
    pub label: u32,
    pub visible: bool,
    pub last_report: Tick,
    pub last_reliability: Reliability,
}

/// What the squad noticed about the enemy during one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpotEvent {
    Seen {
        label: u32,
        pos: Pos,
        strength: Option<u32>,
        reliability: Reliability,
    },
    Lost {
        label: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Squad {
    pub pos: Pos,
    pub route: Vec<Waypoint>,
    /// Index of the waypoint the squad is heading for.
    pub next: usize,
    pub halted: bool,
    /// Base speed in mm per tick.
    pub speed: i64,
    /// Maximum speed deviation in mm per tick.
    pub jitter: i64,
    /// Sight range in mm. 0: sees nothing.
    pub spot_range: i64,
    /// One entry per enemy group (same index as `WorldState::enemies`).
    pub sightings: Vec<Option<Sighting>>,
    /// Contact number for the next newly seen group.
    pub next_label: u32,
}

/// What happened to the squad during one movement step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MoveEvent {
    WaypointReached(String),
    RouteComplete,
}

impl WorldState {
    pub fn from_mission(mission: &Mission) -> Self {
        let per_tick = Tick::PER_SECOND as i64;
        Self {
            squad: Squad {
                pos: mission.squad.start.to_pos(),
                route: mission.route(),
                next: 0,
                halted: false,
                speed: mission.squad.speed_mm_per_s / per_tick,
                jitter: (mission.squad.speed_jitter_mm_per_s / per_tick).max(0),
                spot_range: mission.squad.spot_range_m.max(0) * 1000,
                sightings: vec![None; mission.enemies.len()],
                next_label: 1,
            },
            enemies: mission.enemies.iter().map(Enemy::from_spec).collect(),
        }
    }

    /// Moves every enemy group one tick along its patrol.
    pub fn advance_enemies(&mut self) {
        for enemy in &mut self.enemies {
            enemy.advance();
        }
    }

    /// The squad looks around. Reports a group when it comes into sight, when the
    /// reliability of the sighting changes, and every `repeat` ticks while it stays
    /// in sight (`Tick(0)`: no repeats). Reports `Lost` when a group leaves the range.
    pub fn spot(&mut self, now: Tick, repeat: Tick, rng: &mut ChaCha8Rng) -> Vec<SpotEvent> {
        let mut events = Vec::new();
        let squad = &mut self.squad;
        if squad.spot_range <= 0 {
            return events;
        }
        for (enemy, slot) in self.enemies.iter().zip(squad.sightings.iter_mut()) {
            let distance = squad.pos.distance_to(enemy.pos);
            let in_sight = distance <= squad.spot_range;
            let reliability = Reliability::of_sighting(distance, squad.spot_range);
            let due = match slot {
                None => in_sight,
                Some(s) if !in_sight => {
                    if s.visible {
                        s.visible = false;
                        events.push(SpotEvent::Lost { label: s.label });
                    }
                    false
                }
                Some(s) => {
                    !s.visible
                        || s.last_reliability != reliability
                        || (repeat.0 > 0 && now.0 >= s.last_report.0 + repeat.0)
                }
            };
            if !due {
                continue;
            }
            let label = match slot {
                Some(s) => s.label,
                None => {
                    squad.next_label += 1;
                    squad.next_label - 1
                }
            };
            *slot = Some(Sighting {
                label,
                visible: true,
                last_report: now,
                last_reliability: reliability,
            });
            events.push(SpotEvent::Seen {
                label,
                pos: blur(enemy.pos, reliability.max_position_error(), rng),
                strength: estimate_strength(enemy.strength, reliability, rng),
                reliability,
            });
        }
        events
    }
}

/// A random point at most `radius` mm away from `pos` (uniform in the disc).
fn blur(pos: Pos, radius: i64, rng: &mut ChaCha8Rng) -> Pos {
    if radius <= 0 {
        return pos;
    }
    let span = (2 * radius + 1) as u64;
    loop {
        let dx = (rng.next_u64() % span) as i64 - radius;
        let dy = (rng.next_u64() % span) as i64 - radius;
        if dx * dx + dy * dy <= radius * radius {
            return Pos::new(pos.x + dx, pos.y + dy);
        }
    }
}

/// Exact when confirmed, off by up to one when probable, unknown when unclear.
fn estimate_strength(strength: u32, reliability: Reliability, rng: &mut ChaCha8Rng) -> Option<u32> {
    match reliability {
        Reliability::Confirmed => Some(strength),
        Reliability::Probable => {
            let estimate = match rng.next_u32() % 3 {
                0 => strength.saturating_sub(1),
                1 => strength,
                _ => strength + 1,
            };
            Some(estimate.max(1))
        }
        Reliability::Unclear => None,
    }
}

impl Enemy {
    fn from_spec(spec: &EnemySpec) -> Self {
        let start = spec.start.to_pos();
        let mut circuit = vec![start];
        circuit.extend(spec.patrol.iter().map(|p| p.to_pos()));
        Self {
            id: spec.id.clone(),
            strength: spec.strength,
            pos: start,
            circuit,
            next: 1,
            speed: spec.speed_mm_per_s.max(0) / Tick::PER_SECOND as i64,
        }
    }

    fn advance(&mut self) {
        if self.circuit.len() < 2 || self.speed == 0 {
            return;
        }
        let (pos, reached) = self.pos.step_towards(self.circuit[self.next], self.speed);
        self.pos = pos;
        if reached {
            self.next = (self.next + 1) % self.circuit.len();
        }
    }
}

impl Squad {
    pub fn target(&self) -> Option<&Waypoint> {
        self.route.get(self.next)
    }

    pub fn is_moving(&self) -> bool {
        !self.halted && self.target().is_some()
    }

    pub fn execute(&mut self, command: Command) {
        match command {
            Command::Halt => self.halted = true,
            Command::Resume => self.halted = false,
            Command::SetRoute(route) => {
                self.route = route;
                self.next = 0;
            }
        }
    }

    /// Speed for this tick: base speed plus a random deviation in `-jitter..=jitter`.
    fn speed_this_tick(&self, rng: &mut ChaCha8Rng) -> i64 {
        let span = 2 * self.jitter + 1;
        let offset = i64::from(rng.next_u32()) % span - self.jitter;
        (self.speed + offset).max(0)
    }

    /// Moves one tick along the route. Returns what happened, in order.
    pub fn advance(&mut self, rng: &mut ChaCha8Rng) -> Vec<MoveEvent> {
        let mut events = Vec::new();
        if !self.is_moving() {
            return events;
        }
        let step = self.speed_this_tick(rng);
        let Some(target) = self.target() else {
            return events;
        };
        let (pos, reached) = self.pos.step_towards(target.pos, step);
        if reached {
            events.push(MoveEvent::WaypointReached(target.name.clone()));
        }
        self.pos = pos;
        if reached {
            self.next += 1;
            if self.next == self.route.len() {
                events.push(MoveEvent::RouteComplete);
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use rand_chacha::rand_core::SeedableRng;

    use super::*;
    use crate::mission::Point;

    fn enemy(start: (i64, i64), patrol: &[(i64, i64)], speed_mm_per_s: i64) -> Enemy {
        Enemy::from_spec(&EnemySpec {
            id: "E".into(),
            strength: 4,
            start: Point {
                x_m: start.0,
                y_m: start.1,
            },
            patrol: patrol
                .iter()
                .map(|&(x_m, y_m)| Point { x_m, y_m })
                .collect(),
            speed_mm_per_s,
        })
    }

    #[test]
    fn enemy_without_patrol_stands_still() {
        let mut e = enemy((5, 5), &[], 1000);
        e.advance();
        assert_eq!(e.pos, Pos::from_metres(5, 5));
    }

    #[test]
    fn patrol_loops_back_to_the_start() {
        // 1 m/s = 100 mm per tick. Out 1 m, back 1 m.
        let mut e = enemy((0, 0), &[(1, 0)], 1000);
        let mut path = Vec::new();
        for _ in 0..25 {
            e.advance();
            path.push(e.pos.x);
        }
        assert_eq!(path[9], 1000, "reaches the patrol point after 10 ticks");
        assert_eq!(path[19], 0, "back at the start after 20 ticks");
        assert_eq!(path[24], 500, "and out again");
    }

    #[test]
    fn blur_stays_within_radius_and_varies() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let origin = Pos::new(0, 0);
        let points: Vec<Pos> = (0..300).map(|_| blur(origin, 10_000, &mut rng)).collect();
        assert!(points.iter().all(|p| origin.distance_to(*p) <= 10_000));
        assert!(points.iter().any(|p| *p != points[0]));
        assert_eq!(blur(origin, 0, &mut rng), origin);
    }

    #[test]
    fn strength_estimate_follows_reliability() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        assert_eq!(
            estimate_strength(4, Reliability::Confirmed, &mut rng),
            Some(4)
        );
        assert_eq!(estimate_strength(4, Reliability::Unclear, &mut rng), None);
        let guesses: Vec<u32> = (0..100)
            .filter_map(|_| estimate_strength(4, Reliability::Probable, &mut rng))
            .collect();
        assert!(guesses.iter().all(|g| (3..=5).contains(g)));
        assert!(guesses.contains(&3) && guesses.contains(&5));
        let lone: Vec<u32> = (0..50)
            .filter_map(|_| estimate_strength(1, Reliability::Probable, &mut rng))
            .collect();
        assert!(lone.iter().all(|&g| g >= 1), "never reports zero");
    }
}
