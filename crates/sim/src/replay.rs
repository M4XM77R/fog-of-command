//! The replay for the debrief (DESIGN.md phase 6): the whole run again, to look
//! at any moment with the truth next to the player's picture.
//!
//! A run is fully given by mission, seed, plan and command log, so the replay
//! simply simulates it again. It keeps a copy of the simulation every
//! `SNAPSHOT_EVERY`, so jumping anywhere costs at most that many steps.

use serde::Serialize;

use crate::command::ScheduledCommand;
use crate::geom::{Pos, Tick};
use crate::mission::Mission;
use crate::picture::PlayerPicture;
use crate::plan::Plan;
use crate::report::Tone;
use crate::sim::Simulation;
use crate::world::{STRESS_MAX, WorldState};

const SNAPSHOT_EVERY: Tick = Tick::from_secs(30);

/// A finished run, ready to be looked at. Only `Simulation::replay` makes one,
/// and only after the mission (architecture rule 1).
#[derive(Debug, Clone)]
pub struct Replay {
    /// `snapshots[k]` is the run at tick `k * SNAPSHOT_EVERY`, before that step.
    snapshots: Vec<Simulation>,
    end: Tick,
}

/// One moment of the run: what was true and what Control believed.
#[derive(Debug, Clone, Serialize)]
pub struct ReplayFrame {
    pub tick: Tick,
    pub picture: PlayerPicture,
    /// How many radio log entries Control had by then.
    pub log_len: usize,
    pub truth: TruthFrame,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TruthFrame {
    pub units: Vec<UnitFrame>,
    pub enemies: Vec<EnemyFrame>,
    pub alarm: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitFrame {
    pub callsign: String,
    pub pos: Pos,
    pub compromised: bool,
    /// Stress in points, 0 to 100 (squads only, else 0).
    pub stress: u8,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnemyFrame {
    pub pos: Pos,
    pub strength: u32,
    /// Searching after an alarm.
    pub searching: bool,
    /// Subdued by a squad (M7).
    pub detained: bool,
}

impl Replay {
    pub(crate) fn record(
        mission: &Mission,
        seed: u64,
        plan: &Plan,
        commands: Vec<ScheduledCommand>,
    ) -> Self {
        let mut sim = Simulation::new(mission, seed, plan, commands);
        let mut snapshots = Vec::new();
        loop {
            if sim.tick().0.is_multiple_of(SNAPSHOT_EVERY.0) {
                snapshots.push(sim.clone());
            }
            if sim.outcome().is_some() {
                break;
            }
            sim.step();
        }
        Self {
            snapshots,
            end: sim.tick(),
        }
    }

    /// The tick the mission ended.
    pub fn end(&self) -> Tick {
        self.end
    }

    /// The run at `tick` (at most the end), as it stood before that tick was simulated.
    pub fn frame(&self, tick: Tick) -> ReplayFrame {
        let sim = self.at(tick);
        ReplayFrame {
            tick: sim.tick(),
            picture: sim.picture().clone(),
            log_len: sim.picture().radio_log().len(),
            truth: TruthFrame::of(sim.world()),
        }
    }

    fn at(&self, tick: Tick) -> Simulation {
        let tick = tick.min(self.end);
        let k = ((tick.0 / SNAPSHOT_EVERY.0) as usize).min(self.snapshots.len() - 1);
        let mut sim = self.snapshots[k].clone();
        while sim.tick() < tick && sim.outcome().is_none() {
            sim.step();
        }
        sim
    }
}

impl TruthFrame {
    fn of(world: &WorldState) -> Self {
        Self {
            units: world
                .units
                .iter()
                .enumerate()
                .map(|(i, u)| UnitFrame {
                    callsign: u.callsign.clone(),
                    pos: u.pos,
                    compromised: u.compromised,
                    stress: (u64::from(u.stress) * 100 / u64::from(STRESS_MAX)) as u8,
                    tone: world.tone(i),
                })
                .collect(),
            enemies: world
                .enemies
                .iter()
                .map(|e| EnemyFrame {
                    pos: e.pos,
                    strength: e.strength,
                    searching: e.search.is_some(),
                    detained: e.detained,
                })
                .collect(),
            alarm: world.alarm.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Action, Codeword, Command};
    use crate::geom::Waypoint;

    const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

    /// A short, eventful run: both squads walk in, Eagle turns around, Abort.
    fn finished() -> Simulation {
        let m = Mission::from_json(NACHTLICHT).unwrap();
        let mut plan = Plan::suggested(&m);
        plan.squads[0].route = vec![Waypoint {
            name: "N".into(),
            pos: Pos::from_metres(300, 200),
        }];
        plan.squads[1].route = vec![Waypoint {
            name: "M".into(),
            pos: Pos::from_metres(100, 100),
        }];
        let mut sim = Simulation::new(&m, 5, &plan, Vec::new());
        while sim.outcome().is_none() {
            match sim.tick().0 {
                600 => sim.issue(Command::order("Eagle", Action::Halt)),
                900 => sim.issue(Command::order("Eagle", Action::Report)),
                1500 | 1800 | 2100 => sim.issue(Command::Codeword {
                    word: Codeword::Abort,
                }),
                _ => {}
            }
            sim.step();
        }
        sim
    }

    #[test]
    fn no_replay_before_the_end() {
        let m = Mission::from_json(NACHTLICHT).unwrap();
        let sim = Simulation::new(&m, 1, &Plan::suggested(&m), Vec::new());
        assert!(sim.replay().is_none());
    }

    #[test]
    fn the_replay_ends_where_the_run_ended() {
        let sim = finished();
        let replay = sim.replay().unwrap();
        assert_eq!(replay.end(), sim.tick());
        let last = replay.frame(Tick(u64::MAX));
        assert_eq!(&last.picture, sim.picture());
        assert_eq!(last.log_len, sim.picture().radio_log().len());
        assert_eq!(last.truth, TruthFrame::of(sim.world()));
    }

    #[test]
    fn jumping_around_gives_the_same_as_playing_through() {
        let sim = finished();
        let replay = sim.replay().unwrap();
        let ticks = [Tick(1234), Tick(10), Tick(901), Tick(0), Tick(1234)];
        for t in ticks {
            let frame = replay.frame(t);
            // Fresh run straight to the tick.
            let mut fresh = Simulation::new(
                sim.mission(),
                sim.seed(),
                sim.plan(),
                sim.command_log().to_vec(),
            );
            while fresh.tick() < t.min(replay.end()) {
                fresh.step();
            }
            assert_eq!(frame.tick, fresh.tick());
            assert_eq!(&frame.picture, fresh.picture());
            assert_eq!(frame.truth, TruthFrame::of(fresh.world()));
        }
    }
}
