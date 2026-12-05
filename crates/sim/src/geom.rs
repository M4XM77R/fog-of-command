//! Time and integer geometry.
//!
//! Positions are integer millimetres so that movement is exact and
//! identical on every machine (no floating point in the simulation).

use std::fmt;

use serde::{Deserialize, Serialize};

/// Simulation time. One tick is 100 ms of game time.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Tick(pub u64);

impl Tick {
    pub const PER_SECOND: u64 = 10;

    pub const fn from_secs(secs: u64) -> Self {
        Self(secs * Self::PER_SECOND)
    }

    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl fmt::Display for Tick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}s",
            self.0 / Self::PER_SECOND,
            self.0 % Self::PER_SECOND
        )
    }
}

/// A point on the map in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Pos {
    pub x: i64,
    pub y: i64,
}

impl Pos {
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }

    pub const fn from_metres(x: i64, y: i64) -> Self {
        Self::new(x * 1000, y * 1000)
    }

    /// Straight-line distance in millimetres, rounded down.
    pub fn distance_to(self, other: Pos) -> i64 {
        let dx = other.x - self.x;
        let dy = other.y - self.y;
        (dx * dx + dy * dy).isqrt()
    }

    /// Moves at most `step` millimetres towards `target`.
    ///
    /// Returns the new position and whether the target was reached.
    /// A step that would overshoot ends exactly on the target.
    pub fn step_towards(self, target: Pos, step: i64) -> (Pos, bool) {
        let dist = self.distance_to(target);
        if dist <= step {
            return (target, true);
        }
        let step = step.max(0);
        let x = self.x + (target.x - self.x) * step / dist;
        let y = self.y + (target.y - self.y) * step / dist;
        (Pos::new(x, y), false)
    }
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Floats are fine here: display only, never fed back into the simulation.
        write!(
            f,
            "({:.1} m, {:.1} m)",
            self.x as f64 / 1000.0,
            self.y as f64 / 1000.0
        )
    }
}

/// A named point on a route, e.g. "Blue".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waypoint {
    pub name: String,
    pub pos: Pos,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_conversion_and_display() {
        assert_eq!(Tick::from_secs(5), Tick(50));
        assert_eq!(Tick(123).to_string(), "12.3s");
    }

    #[test]
    fn distance_is_euclidean() {
        assert_eq!(Pos::new(0, 0).distance_to(Pos::new(3000, 4000)), 5000);
    }

    #[test]
    fn step_moves_exactly_step_along_axis() {
        let (pos, reached) = Pos::new(0, 0).step_towards(Pos::new(1000, 0), 140);
        assert_eq!(pos, Pos::new(140, 0));
        assert!(!reached);
    }

    #[test]
    fn step_moves_diagonally() {
        let (pos, reached) = Pos::new(0, 0).step_towards(Pos::new(3000, 4000), 500);
        assert_eq!(pos, Pos::new(300, 400));
        assert!(!reached);
    }

    #[test]
    fn overshooting_step_snaps_to_target() {
        let target = Pos::new(100, 0);
        assert_eq!(Pos::new(0, 0).step_towards(target, 140), (target, true));
        assert_eq!(
            Pos::new(0, 0).step_towards(Pos::new(140, 0), 140),
            (Pos::new(140, 0), true)
        );
    }

    #[test]
    fn zero_or_negative_step_does_not_move() {
        let start = Pos::new(0, 0);
        assert_eq!(start.step_towards(Pos::new(1000, 0), 0), (start, false));
        assert_eq!(start.step_towards(Pos::new(1000, 0), -50), (start, false));
    }

    #[test]
    fn standing_on_target_counts_as_reached() {
        let p = Pos::new(7, 7);
        assert_eq!(p.step_towards(p, 0), (p, true));
    }
}
