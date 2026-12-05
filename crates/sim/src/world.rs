//! The truth. Never leaves this crate (`pub(crate)`), see architecture rule 1.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::RngCore;

use crate::command::Command;
use crate::geom::{Pos, Tick, Waypoint};
use crate::mission::Mission;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorldState {
    pub squad: Squad,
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
            },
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
