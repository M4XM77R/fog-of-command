//! One mission from briefing to debrief, plus the real-time state around it
//! (pause, speed). Kept free of Tauri so it can be tested like any other Rust code.

use serde::{Deserialize, Serialize};
use sim::{
    Briefing, Command, Debrief, Mission, Plan, PlanError, PlayerPicture, RadioEntry, ReconMenu,
    Replay, ReplayFrame, Simulation, Tick,
};

/// The six phases of DESIGN.md ("Spielablauf").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// 1. Read the mission.
    Mission,
    /// 2. Spend recon points.
    Recon,
    /// 3. Routes, code words, fallback.
    Planning,
    /// 4. Pace and behaviour on contact.
    Briefing,
    /// 5. Real time with pause.
    Running,
    /// 6. Truth next to the picture.
    Debrief,
}

/// Game speeds the player can choose: 1:1, x2, x4.
pub const SPEEDS: [u8; 3] = [1, 2, 4];

/// Everything the UI needs to draw itself from scratch.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub seed: u64,
    pub phase: Phase,
    pub paused: bool,
    pub speed: u8,
    pub menu: ReconMenu,
    pub plan: Plan,
    /// What the player knows before the mission, given the recon in `plan`.
    pub briefing: Briefing,
    /// Game time elapsed.
    pub time: Tick,
    /// From the start of the mission on.
    pub picture: Option<PlayerPicture>,
    pub radio_log: Vec<RadioEntry>,
    /// Only in the debrief phase (architecture rule 1).
    pub debrief: Option<Debrief>,
}

/// What changed since the last update. Sent to the UI ten times per second.
#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub time: Tick,
    pub phase: Phase,
    pub picture: PlayerPicture,
    /// New radio log entries, in order.
    pub entries: Vec<RadioEntry>,
}

/// Why the UI's request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionError {
    /// Not possible in this phase.
    WrongPhase {
        phase: Phase,
    },
    /// Recon is fixed once planning has started.
    ReconLocked,
    InvalidPlan {
        error: PlanError,
    },
    UnknownSpeed {
        speed: u8,
    },
}

pub struct Session {
    /// The mission file as loaded, with all its variants.
    base: Mission,
    /// The night this seed set up. What the player sees is drawn from it.
    mission: Mission,
    seed: u64,
    phase: Phase,
    plan: Plan,
    sim: Option<Simulation>,
    paused: bool,
    speed: u8,
    /// Built when the mission ends.
    replay: Option<Replay>,
}

impl Session {
    pub fn new(base: Mission, seed: u64) -> Self {
        let mission = base.for_seed(seed);
        Self {
            plan: Plan::suggested(&mission),
            base,
            mission,
            seed,
            phase: Phase::Mission,
            sim: None,
            paused: false,
            speed: 1,
            replay: None,
        }
    }

    pub fn view(&self) -> View {
        let picture = self.sim.as_ref().map(|s| s.picture().clone());
        View {
            seed: self.seed,
            phase: self.phase,
            paused: self.paused,
            speed: self.speed,
            menu: ReconMenu::new(&self.mission),
            plan: self.plan.clone(),
            briefing: Briefing::new(&self.mission, &self.plan),
            time: self.sim.as_ref().map_or(Tick(0), Simulation::tick),
            radio_log: picture
                .as_ref()
                .map_or(Vec::new(), |p| p.radio_log().to_vec()),
            picture,
            debrief: match self.phase {
                Phase::Debrief => self.sim.as_ref().and_then(|s| s.debrief().cloned()),
                _ => None,
            },
        }
    }

    /// Moves between the phases before the mission and keeps the plan draft.
    /// Recon is fixed once the player has moved on to planning: no peeking at
    /// tips and then selling them back.
    pub fn plan(&mut self, phase: Phase, plan: Plan) -> Result<(), SessionError> {
        let before = matches!(self.phase, Phase::Mission | Phase::Recon);
        let target_before = matches!(phase, Phase::Mission | Phase::Recon);
        match (self.phase, phase) {
            (Phase::Running | Phase::Debrief, _) => {
                return Err(SessionError::WrongPhase { phase: self.phase });
            }
            (_, Phase::Running | Phase::Debrief) => {
                return Err(SessionError::WrongPhase { phase });
            }
            _ => {}
        }
        if !before && (target_before || plan.recon != self.plan.recon) {
            return Err(SessionError::ReconLocked);
        }
        plan.validate_recon(&self.mission)
            .map_err(|error| SessionError::InvalidPlan { error })?;
        if !target_before {
            plan.validate(&self.mission)
                .map_err(|error| SessionError::InvalidPlan { error })?;
        }
        self.plan = plan;
        self.phase = phase;
        Ok(())
    }

    /// Starts the mission with the final plan (from the briefing phase).
    pub fn start(&mut self, plan: Plan) -> Result<(), SessionError> {
        if self.phase != Phase::Briefing {
            return Err(SessionError::WrongPhase { phase: self.phase });
        }
        if plan.recon != self.plan.recon {
            return Err(SessionError::ReconLocked);
        }
        plan.validate(&self.mission)
            .map_err(|error| SessionError::InvalidPlan { error })?;
        self.sim = Some(Simulation::new(&self.mission, self.seed, &plan, Vec::new()));
        self.plan = plan;
        self.phase = Phase::Running;
        self.paused = false;
        Ok(())
    }

    /// Back to the start of the same mission, with the given seed (the same one
    /// to play that night again, a new one for a new night).
    pub fn restart(&mut self, seed: u64) {
        *self = Session::new(self.base.clone(), seed);
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// One moment of the finished run, with the truth. Debrief only (rule 1).
    pub fn replay_frame(&self, tick: Tick) -> Result<ReplayFrame, SessionError> {
        match (&self.replay, self.phase) {
            (Some(replay), Phase::Debrief) => Ok(replay.frame(tick)),
            _ => Err(SessionError::WrongPhase { phase: self.phase }),
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn set_speed(&mut self, speed: u8) -> Result<(), SessionError> {
        if !SPEEDS.contains(&speed) {
            return Err(SessionError::UnknownSpeed { speed });
        }
        self.speed = speed;
        Ok(())
    }

    /// Commands given during a pause run on the first tick after it.
    pub fn issue(&mut self, command: Command) -> Result<(), SessionError> {
        match (&mut self.sim, self.phase) {
            (Some(sim), Phase::Running) => {
                sim.issue(command);
                Ok(())
            }
            _ => Err(SessionError::WrongPhase { phase: self.phase }),
        }
    }

    /// One real-time tick: advances `speed` game ticks unless paused or not running.
    /// Moves to the debrief when the mission ends.
    pub fn tick(&mut self) -> Option<Update> {
        if self.paused || self.phase != Phase::Running {
            return None;
        }
        let sim = self.sim.as_mut()?;
        let before = sim.picture().radio_log().len();
        for _ in 0..self.speed {
            sim.step();
            if sim.outcome().is_some() {
                self.phase = Phase::Debrief;
                self.replay = sim.replay();
                break;
            }
        }
        let picture = sim.picture();
        Some(Update {
            time: sim.tick(),
            phase: self.phase,
            picture: picture.clone(),
            entries: picture.radio_log()[before..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use sim::{Action, ActionKind, Codeword, IntelClaim, Report, ReportKind, Tone};

    trait FreeTip {
        fn intel_objective_tip(&self) -> Option<String>;
    }

    impl FreeTip for Mission {
        fn intel_objective_tip(&self) -> Option<String> {
            self.intel.iter().find_map(|t| match &t.says {
                IntelClaim::ObjectiveIn { building } if t.cost == 0 => Some(building.clone()),
                _ => None,
            })
        }
    }

    use super::*;

    const M1_TEST: &str = include_str!("../../missions/m1_test.json");

    fn running(mission: &str) -> Session {
        let mut s = Session::new(Mission::from_json(mission).unwrap(), 42);
        let plan = s.view().plan;
        s.plan(Phase::Briefing, plan.clone()).unwrap();
        s.start(plan).unwrap();
        s
    }

    fn nightlight() -> Session {
        Session::new(
            Mission::from_json(super::super::DEFAULT_MISSION).unwrap(),
            42,
        )
    }

    #[test]
    fn nothing_runs_before_the_mission_starts() {
        let mut s = nightlight();
        assert!(s.tick().is_none());
        assert_eq!(s.view().phase, Phase::Mission);
        assert!(s.view().picture.is_none());
        assert_eq!(
            s.issue(Command::Codeword {
                word: Codeword::Abort
            }),
            Err(SessionError::WrongPhase {
                phase: Phase::Mission
            })
        );
    }

    #[test]
    fn recon_is_locked_once_planning_starts() {
        let mut s = nightlight();
        let mut plan = s.view().plan;
        plan.recon.tips = vec![1];
        s.plan(Phase::Recon, plan.clone()).unwrap();
        assert_eq!(s.view().briefing.intel.len(), 1, "bought tip is shown");
        s.plan(Phase::Planning, plan.clone()).unwrap();
        let mut more = plan.clone();
        more.recon.tips = vec![1, 2];
        assert_eq!(
            s.plan(Phase::Briefing, more),
            Err(SessionError::ReconLocked)
        );
        assert_eq!(
            s.plan(Phase::Recon, plan.clone()),
            Err(SessionError::ReconLocked),
            "no way back"
        );
        assert_eq!(s.plan(Phase::Briefing, plan), Ok(()));
    }

    #[test]
    fn overspending_is_refused() {
        let mut s = nightlight();
        let mut plan = s.view().plan;
        plan.recon.drone_points = 6;
        assert!(matches!(
            s.plan(Phase::Recon, plan),
            Err(SessionError::InvalidPlan { .. })
        ));
    }

    #[test]
    fn mission_starts_from_the_briefing_only() {
        let mut s = nightlight();
        let plan = s.view().plan;
        assert!(s.start(plan.clone()).is_err());
        s.plan(Phase::Briefing, plan.clone()).unwrap();
        s.start(plan).unwrap();
        assert_eq!(s.view().phase, Phase::Running);
        assert_eq!(s.tick().map(|u| u.time), Some(Tick(1)));
    }

    #[test]
    fn paused_session_does_not_advance() {
        let mut s = running(M1_TEST);
        s.set_paused(true);
        assert!(s.tick().is_none());
        assert_eq!(s.view().time, Tick(0));
        s.set_paused(false);
        assert_eq!(s.tick().map(|u| u.time), Some(Tick(1)));
    }

    #[test]
    fn speed_runs_several_ticks_per_update() {
        let mut s = running(M1_TEST);
        assert_eq!(s.set_speed(3), Err(SessionError::UnknownSpeed { speed: 3 }));
        s.set_speed(4).unwrap();
        assert_eq!(s.tick().map(|u| u.time), Some(Tick(4)));
    }

    #[test]
    fn issued_command_shows_up_as_order_and_acknowledgement() {
        let mut s = running(M1_TEST);
        s.tick();
        s.set_paused(true);
        let halt = Command::order("Eagle", Action::Halt);
        s.issue(halt.clone()).unwrap();
        s.set_paused(false);
        let update = s.tick().unwrap();
        assert_eq!(
            update.entries,
            [
                RadioEntry::Order {
                    tick: Tick(1),
                    call: 0,
                    command: halt
                },
                RadioEntry::Report(Report {
                    from: "Eagle".into(),
                    tick: Tick(1),
                    received: Tick(1),
                    kind: ReportKind::Acknowledged {
                        action: ActionKind::Halt,
                        on: None
                    },
                    tone: Tone::Calm,
                    gaps: Vec::new(),
                }),
            ]
        );
        assert_eq!(s.view().radio_log, update.entries);
    }

    #[test]
    fn debrief_only_after_the_end() {
        let mut s = nightlight();
        let plan = s.view().plan;
        s.plan(Phase::Briefing, plan.clone()).unwrap();
        s.start(plan).unwrap();
        s.set_speed(4).unwrap();
        // 40 minutes = 24,000 ticks = 6,000 updates at x4.
        for _ in 0..5999 {
            assert!(s.tick().is_some());
            assert!(s.view().debrief.is_none());
            assert!(s.replay_frame(Tick(0)).is_err(), "no truth before the end");
        }
        let last = s.tick().unwrap();
        assert_eq!(last.phase, Phase::Debrief);
        assert!(s.tick().is_none(), "nothing runs after the end");
        assert!(s.view().debrief.is_some());
        let frame = s.replay_frame(Tick(600)).unwrap();
        assert_eq!(frame.tick, Tick(600));
        assert!(!frame.truth.units.is_empty());
        s.restart(43);
        assert_eq!(s.view().phase, Phase::Mission);
        assert_eq!(s.view().seed, 43);
        assert!(s.view().debrief.is_none());
        assert!(s.replay_frame(Tick(0)).is_err());
    }

    #[test]
    fn the_seed_sets_up_the_night_and_the_briefing_shows_only_that() {
        let base = Mission::from_json(super::super::DEFAULT_MISSION).unwrap();
        let mut nights = std::collections::BTreeSet::new();
        for seed in 0..12 {
            let s = Session::new(base.clone(), seed);
            let tip = s.view().briefing.objective_tips[0].building.clone();
            assert_eq!(tip, s.mission.intel_objective_tip().unwrap());
            nights.insert(s.mission.variant.clone().unwrap());
            // Same seed, same night; restart keeps the mission file with all variants.
            let mut again = Session::new(base.clone(), seed);
            again.restart(seed);
            assert_eq!(again.mission, s.mission);
        }
        assert_eq!(nights.len(), 3);
    }
}
