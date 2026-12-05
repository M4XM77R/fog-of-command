//! One running mission plus the real-time state around it (pause).
//! Kept free of Tauri so it can be tested like any other Rust code.

use serde::Serialize;
use sim::{Command, Mission, PlayerPicture, RadioEntry, Simulation, Tick};

/// Everything the UI needs to draw itself from scratch.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub seed: u64,
    /// Game time elapsed.
    pub time: Tick,
    pub paused: bool,
    pub picture: PlayerPicture,
    pub radio_log: Vec<RadioEntry>,
}

/// What changed during one tick. Sent to the UI ten times per second.
#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub time: Tick,
    pub picture: PlayerPicture,
    /// New radio log entries of this tick, in order.
    pub entries: Vec<RadioEntry>,
}

pub struct Session {
    sim: Simulation,
    seed: u64,
    paused: bool,
}

impl Session {
    pub fn new(mission: &Mission, seed: u64) -> Self {
        Self {
            sim: Simulation::new(mission, seed, Vec::new()),
            seed,
            paused: false,
        }
    }

    pub fn view(&self) -> View {
        View {
            seed: self.seed,
            time: self.sim.tick(),
            paused: self.paused,
            picture: self.sim.picture().clone(),
            radio_log: self.sim.picture().radio_log().to_vec(),
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Commands given during a pause run on the first tick after it.
    pub fn issue(&mut self, command: Command) {
        self.sim.issue(command);
    }

    /// Advances one tick unless paused.
    pub fn tick(&mut self) -> Option<Update> {
        if self.paused {
            return None;
        }
        let before = self.sim.picture().radio_log().len();
        self.sim.step();
        let picture = self.sim.picture();
        Some(Update {
            time: self.sim.tick(),
            picture: picture.clone(),
            entries: picture.radio_log()[before..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use sim::{CommandKind, Report, ReportKind};

    use super::*;

    const M1_TEST: &str = include_str!("../../missions/m1_test.json");

    fn session() -> Session {
        Session::new(&Mission::from_json(M1_TEST).unwrap(), 42)
    }

    #[test]
    fn paused_session_does_not_advance() {
        let mut s = session();
        s.set_paused(true);
        assert!(s.tick().is_none());
        assert_eq!(s.view().time, Tick(0));
        s.set_paused(false);
        assert_eq!(s.tick().map(|u| u.time), Some(Tick(1)));
    }

    #[test]
    fn issued_command_shows_up_as_order_and_acknowledgement() {
        let mut s = session();
        s.tick();
        s.set_paused(true);
        s.issue(Command::Halt);
        s.set_paused(false);
        let update = s.tick().unwrap();
        assert_eq!(
            update.entries,
            [
                RadioEntry::Order {
                    tick: Tick(1),
                    command: Command::Halt
                },
                RadioEntry::Report(Report {
                    tick: Tick(1),
                    received: Tick(1),
                    kind: ReportKind::Acknowledged(CommandKind::Halt)
                }),
            ]
        );
        assert_eq!(s.view().radio_log, update.entries);
    }

    #[test]
    fn default_mission_loads_with_briefing_intel() {
        let mission = Mission::from_json(super::super::DEFAULT_MISSION).unwrap();
        let view = Session::new(&mission, 42).view();
        assert!(!view.picture.contacts().is_empty());
    }
}
