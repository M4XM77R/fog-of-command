//! The campaign's region (M8): terrain, the player's base and the enemy
//! outposts, all generated from one seed. Same seed, same region.
//!
//! An `Outpost` holds the truth about its strength. It stays in the backend;
//! the player only sees an estimate (`CampaignView`).

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};
use serde::{Deserialize, Serialize};

/// Random streams of the region generator (the simulation uses 0 to 10).
const STREAM_TERRAIN: u64 = 20;
const STREAM_OUTPOSTS: u64 = 21;

pub const WIDTH: i32 = 20;
pub const HEIGHT: i32 = 14;
/// How many outposts a region has, the stronghold included.
pub const OUTPOSTS: usize = 7;
/// Captured outposts needed before the stronghold can be attacked.
pub const STRONGHOLD_AFTER: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Sea,
    Coast,
    Plains,
    Forest,
    Hills,
    Mountains,
}

/// One square of the region map (1 km).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

impl Cell {
    /// Squared distance in cells.
    pub fn dist2(self, other: Cell) -> i32 {
        let (dx, dy) = (self.x - other.x, self.y - other.y);
        dx * dx + dy * dy
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutpostKind {
    Camp,
    Depot,
    RadarSite,
    Harbour,
    Airfield,
    /// The last and strongest one. Locked until enough others are taken.
    Stronghold,
}

/// What the operation against an outpost is about. Mechanically always:
/// secure it in a building and bring it to the pickup point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    /// A hostage.
    Rescue,
    /// Documents.
    Seize,
    /// An enemy officer.
    Capture,
}

impl ObjectiveKind {
    pub fn key(self) -> &'static str {
        match self {
            ObjectiveKind::Rescue => "rescue",
            ObjectiveKind::Seize => "seize",
            ObjectiveKind::Capture => "capture",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outpost {
    pub id: u32,
    pub name: String,
    pub kind: OutpostKind,
    pub objective: ObjectiveKind,
    pub cell: Cell,
    pub terrain: Terrain,
    /// Next to the sea: boat teams can land.
    pub coastal: bool,
    /// The truth, 1 to 5. Never sent to the UI as such.
    pub strength: u8,
    /// Lower end of the estimate the player sees (`estimate_low..=estimate_low + 2`).
    pub estimate_low: u8,
    pub reward: u32,
    pub captured: bool,
    /// Operations launched against it.
    pub attempts: u32,
}

impl Outpost {
    /// Reinforced after a failed operation: one stronger, up to 5.
    pub fn reinforce(&mut self) {
        self.strength = (self.strength + 1).min(5);
        self.estimate_low = self
            .estimate_low
            .clamp(self.strength.saturating_sub(2).max(1), self.strength);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    pub width: i32,
    pub height: i32,
    /// Row by row, `width * height` cells.
    pub terrain: Vec<Terrain>,
    pub base: Cell,
    pub outposts: Vec<Outpost>,
}

fn stream(seed: u64, stream: u64) -> ChaCha8Rng {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(stream);
    rng
}

/// A whole number in `lo..=hi`.
pub(crate) fn roll(rng: &mut ChaCha8Rng, lo: i64, hi: i64) -> i64 {
    if hi <= lo {
        return lo;
    }
    lo + (rng.next_u64() % (hi - lo + 1) as u64) as i64
}

/// One element of a non-empty slice.
pub(crate) fn pick<'a, T>(rng: &mut ChaCha8Rng, items: &'a [T]) -> &'a T {
    &items[roll(rng, 0, items.len() as i64 - 1) as usize]
}

/// Fisher-Yates, deterministic for the rng.
pub(crate) fn shuffle<T>(rng: &mut ChaCha8Rng, items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let j = roll(rng, 0, i as i64) as usize;
        items.swap(i, j);
    }
}

/// Smooth noise from 0 to 1000: random values on a coarse lattice, blended
/// linearly in between. Integers only, so every platform gets the same map.
struct Noise {
    step: i32,
    cols: i32,
    values: Vec<i32>,
}

impl Noise {
    fn new(rng: &mut ChaCha8Rng, step: i32) -> Self {
        let cols = WIDTH / step + 2;
        let rows = HEIGHT / step + 2;
        let values = (0..cols * rows)
            .map(|_| roll(rng, 0, 1000) as i32)
            .collect();
        Self { step, cols, values }
    }

    fn at(&self, x: i32, y: i32) -> i32 {
        let (gx, gy) = (x / self.step, y / self.step);
        let (fx, fy) = (x % self.step, y % self.step);
        let v = |cx: i32, cy: i32| self.values[(cy * self.cols + cx) as usize];
        let s = self.step;
        let top = v(gx, gy) * (s - fx) + v(gx + 1, gy) * fx;
        let bottom = v(gx, gy + 1) * (s - fx) + v(gx + 1, gy + 1) * fx;
        (top * (s - fy) + bottom * fy) / (s * s)
    }
}

const SYLLABLES_A: [&str; 14] = [
    "Kal", "Ves", "Mar", "Tor", "Bel", "Ost", "Rin", "Gra", "Sel", "Dun", "Hal", "Var", "Lem",
    "Kor",
];
const SYLLABLES_B: [&str; 14] = [
    "dor", "mark", "ven", "rin", "ach", "stad", "ova", "brück", "wald", "ek", "tal", "mir", "is",
    "hold",
];
const REGION_SUFFIX: [&str; 4] = ["March", "Valley", "Reach", "Highlands"];

fn place_name(rng: &mut ChaCha8Rng) -> String {
    format!("{}{}", pick(rng, &SYLLABLES_A), pick(rng, &SYLLABLES_B))
}

impl Region {
    pub fn generate(seed: u64) -> Region {
        let mut rng = stream(seed, STREAM_TERRAIN);
        let terrain = terrain(&mut rng);
        let name = format!(
            "{} {}",
            place_name(&mut rng),
            pick(&mut rng, &REGION_SUFFIX)
        );
        let mut region = Region {
            name,
            width: WIDTH,
            height: HEIGHT,
            terrain,
            base: Cell { x: 0, y: 0 },
            outposts: Vec::new(),
        };
        region.sink_islands();
        region.base = region.find_base();
        let mut rng = stream(seed, STREAM_OUTPOSTS);
        region.outposts = region.place_outposts(&mut rng);
        region
    }

    pub fn at(&self, cell: Cell) -> Terrain {
        if cell.x < 0 || cell.y < 0 || cell.x >= self.width || cell.y >= self.height {
            return Terrain::Sea;
        }
        self.terrain[(cell.y * self.width + cell.x) as usize]
    }

    pub fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| Cell { x, y }))
    }

    pub fn inside(&self, cell: Cell) -> bool {
        cell.x >= 0 && cell.y >= 0 && cell.x < self.width && cell.y < self.height
    }

    /// Row-major index of a cell inside the map.
    pub fn index(&self, cell: Cell) -> usize {
        (cell.y * self.width + cell.x) as usize
    }

    pub fn is_land(&self, cell: Cell) -> bool {
        self.inside(cell) && self.at(cell) != Terrain::Sea
    }

    /// The four cells next to this one that are on the map.
    pub fn neighbours(&self, cell: Cell) -> impl Iterator<Item = Cell> + '_ {
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(move |(dx, dy)| Cell {
                x: cell.x + dx,
                y: cell.y + dy,
            })
            .filter(|&c| self.inside(c))
    }

    /// Land next to water (the map's edge does not count).
    pub fn is_coastal(&self, cell: Cell) -> bool {
        self.at(cell) != Terrain::Sea
            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                let next = Cell {
                    x: cell.x + dx,
                    y: cell.y + dy,
                };
                self.inside(next) && self.at(next) == Terrain::Sea
            })
    }

    /// A coastal cell near the middle of the west side: the harbour needs the sea.
    fn find_base(&self) -> Cell {
        let anchor = Cell {
            x: 2,
            y: self.height / 2,
        };
        self.cells()
            .filter(|&c| self.is_coastal(c))
            .min_by_key(|&c| (c.dist2(anchor), c.y, c.x))
            .unwrap_or(anchor)
    }

    /// Only the largest landmass stays; smaller islands go under water, so
    /// the base and every outpost are connected on the front map.
    fn sink_islands(&mut self) {
        let mut component = vec![usize::MAX; self.terrain.len()];
        let mut sizes: Vec<usize> = Vec::new();
        let land: Vec<Cell> = self.cells().filter(|&c| self.is_land(c)).collect();
        for start in land {
            if component[self.index(start)] != usize::MAX {
                continue;
            }
            let id = sizes.len();
            let mut size = 0;
            component[self.index(start)] = id;
            let mut stack = vec![start];
            while let Some(cell) = stack.pop() {
                size += 1;
                let next: Vec<Cell> = self
                    .neighbours(cell)
                    .filter(|&n| self.is_land(n) && component[self.index(n)] == usize::MAX)
                    .collect();
                for n in next {
                    component[self.index(n)] = id;
                    stack.push(n);
                }
            }
            sizes.push(size);
        }
        // The first of the largest, in reading order: deterministic.
        let biggest = (0..sizes.len()).max_by_key(|&i| (sizes[i], usize::MAX - i));
        for (t, c) in self.terrain.iter_mut().zip(component) {
            if Some(c) != biggest {
                *t = Terrain::Sea;
            }
        }
    }

    fn place_outposts(&self, rng: &mut ChaCha8Rng) -> Vec<Outpost> {
        let mut candidates: Vec<Cell> = self
            .cells()
            .filter(|&c| self.at(c) != Terrain::Sea && c.dist2(self.base) >= 16)
            .collect();
        shuffle(rng, &mut candidates);
        let mut chosen: Vec<Cell> = Vec::new();
        for spacing in [12, 8, 4, 1] {
            for &c in &candidates {
                if chosen.len() == OUTPOSTS {
                    break;
                }
                if chosen.iter().all(|&o| o.dist2(c) >= spacing) {
                    chosen.push(c);
                }
            }
        }
        // Nearest first: strength grows with the distance from the base.
        chosen.sort_by_key(|&c| (c.dist2(self.base), c.y, c.x));
        let last = chosen.len().saturating_sub(1);
        let mut names: Vec<String> = Vec::new();
        chosen
            .iter()
            .enumerate()
            .map(|(i, &cell)| {
                let terrain = self.at(cell);
                let coastal = self.is_coastal(cell);
                let kind = if i == last {
                    OutpostKind::Stronghold
                } else if coastal {
                    OutpostKind::Harbour
                } else {
                    match terrain {
                        Terrain::Hills | Terrain::Mountains => OutpostKind::RadarSite,
                        Terrain::Forest => OutpostKind::Camp,
                        _ => *pick(rng, &[OutpostKind::Airfield, OutpostKind::Depot]),
                    }
                };
                let strength = if i == last {
                    5
                } else {
                    (1 + i * 4 / OUTPOSTS) as u8
                };
                let objective = *pick(
                    rng,
                    &[
                        ObjectiveKind::Rescue,
                        ObjectiveKind::Seize,
                        ObjectiveKind::Capture,
                    ],
                );
                let mut name = place_name(rng);
                while names.contains(&name) {
                    name = place_name(rng);
                }
                names.push(name.clone());
                let shift = roll(rng, 0, 2) as u8;
                Outpost {
                    id: i as u32 + 1,
                    name,
                    kind,
                    objective,
                    cell,
                    terrain,
                    coastal,
                    strength,
                    estimate_low: strength.saturating_sub(shift).clamp(1, 3),
                    reward: 150 + 90 * u32::from(strength),
                    captured: false,
                    attempts: 0,
                }
            })
            .collect()
    }

    pub fn outpost(&self, id: u32) -> Option<&Outpost> {
        self.outposts.iter().find(|o| o.id == id)
    }

    pub fn outpost_mut(&mut self, id: u32) -> Option<&mut Outpost> {
        self.outposts.iter_mut().find(|o| o.id == id)
    }
}

/// Elevation falls towards the west, so the sea is there and the mountains east.
fn terrain(rng: &mut ChaCha8Rng) -> Vec<Terrain> {
    let coarse = Noise::new(rng, 5);
    let fine = Noise::new(rng, 2);
    let wet = Noise::new(rng, 4);
    let mut out = Vec::with_capacity((WIDTH * HEIGHT) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let mut e = (coarse.at(x, y) * 65 + fine.at(x, y) * 35) / 100;
            e += x * 700 / WIDTH - 300;
            if x <= 1 {
                e -= 600;
            }
            let t = if e < 260 {
                Terrain::Sea
            } else if e > 760 {
                Terrain::Mountains
            } else if e > 620 {
                Terrain::Hills
            } else if wet.at(x, y) > 520 {
                Terrain::Forest
            } else {
                Terrain::Plains
            };
            out.push(t);
        }
    }
    // Land next to the sea and not high: beach.
    let snapshot = out.clone();
    // Beyond the map's edge: more of the same land, not sea.
    let at = |x: i32, y: i32| {
        snapshot[(y.clamp(0, HEIGHT - 1) * WIDTH + x.clamp(0, WIDTH - 1)) as usize]
    };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let t = at(x, y);
            let near_sea = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| at(x + dx, y + dy) == Terrain::Sea);
            if near_sea && matches!(t, Terrain::Plains | Terrain::Forest) {
                out[(y * WIDTH + x) as usize] = Terrain::Coast;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_region_other_seed_other_region() {
        assert_eq!(Region::generate(42), Region::generate(42));
        assert_ne!(Region::generate(42), Region::generate(43));
    }

    #[test]
    fn every_region_has_sea_a_coastal_base_and_all_outposts() {
        for seed in 0..60 {
            let r = Region::generate(seed);
            assert_eq!(r.terrain.len(), (WIDTH * HEIGHT) as usize);
            assert!(r.terrain.contains(&Terrain::Sea), "seed {seed}");
            assert!(r.is_coastal(r.base), "seed {seed}: base not at the sea");
            let mut land = vec![r.base];
            let mut seen = vec![r.base];
            while let Some(c) = land.pop() {
                for n in r.neighbours(c) {
                    if r.is_land(n) && !seen.contains(&n) {
                        seen.push(n);
                        land.push(n);
                    }
                }
            }
            let all_land = r.cells().filter(|&c| r.is_land(c)).count();
            assert_eq!(
                seen.len(),
                all_land,
                "seed {seed}: land cut off from the base"
            );
            assert_eq!(r.outposts.len(), OUTPOSTS, "seed {seed}");
            let strongholds = r
                .outposts
                .iter()
                .filter(|o| o.kind == OutpostKind::Stronghold)
                .count();
            assert_eq!(strongholds, 1);
            for o in &r.outposts {
                assert_ne!(r.at(o.cell), Terrain::Sea, "seed {seed}: {} at sea", o.name);
                assert!(o.cell.dist2(r.base) >= 16, "seed {seed}: too close");
                assert!((1..=5).contains(&o.strength));
                assert!(o.estimate_low <= o.strength && o.strength <= o.estimate_low + 2);
            }
            let mut names: Vec<_> = r.outposts.iter().map(|o| &o.name).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), OUTPOSTS);
        }
    }

    #[test]
    fn farther_outposts_are_at_least_as_strong() {
        let r = Region::generate(7);
        let strengths: Vec<u8> = r.outposts.iter().map(|o| o.strength).collect();
        assert!(strengths.windows(2).all(|w| w[0] <= w[1]), "{strengths:?}");
        assert_eq!(*strengths.last().unwrap(), 5);
    }

    #[test]
    fn reinforcing_keeps_the_estimate_honest() {
        let mut o = Region::generate(3).outposts[0].clone();
        for _ in 0..6 {
            o.reinforce();
            assert!(o.estimate_low <= o.strength && o.strength <= o.estimate_low + 2);
        }
        assert_eq!(o.strength, 5);
    }
}
