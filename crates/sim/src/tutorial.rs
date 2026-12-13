//! Training steps (M6): what the instructor says next and when the player has
//! done it. The steps are mission data (architecture rule 4). They only react to
//! what the player knows: the phase, their own inputs and the radio log, never
//! the truth (rule 1).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::command::{ActionKind, Command};
use crate::phase::Phase;
use crate::picture::RadioEntry;
use crate::report::{ReportKind, SubdueFailure};

/// The `tutorial` part of a mission file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TutorialSpec {
    pub steps: Vec<StepSpec>,
}

/// One thing the instructor says.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StepSpec {
    /// Text key below `tutorial.<mission text key>.` in the language file.
    pub text: String,
    /// Section of the training, for the progress line. Starts at 1.
    #[serde(default)]
    pub chapter: u8,
    /// Part of the screen to point at.
    #[serde(default)]
    pub highlight: Option<Highlight>,
    /// What moves the training on. Default: the player clicks "continue".
    #[serde(default)]
    pub until: Trigger,
}

/// Parts of the screen a step can point at. The UI knows where they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Highlight {
    PhaseBar,
    /// The text column on the left of the screens before the mission.
    Sidebar,
    Map,
    TopBar,
    Channel,
    Units,
    Radio,
    Orders,
    Replay,
    Grades,
}

/// What the player has to do (or see happen) before the next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Trigger {
    /// Click "continue". During the mission, time stands still until then.
    #[default]
    Continue,
    /// The player reached this phase.
    Phase {
        phase: Phase,
    },
    /// The player paused the mission.
    Paused,
    /// The player changed the game speed.
    SpeedChanged,
    /// The player gave an order, of this kind if given.
    Order {
        #[serde(default)]
        action: Option<ActionKind>,
    },
    /// The player sent a code word.
    Codeword,
    /// A unit acknowledged an order.
    Acknowledged,
    /// A unit answered a report request.
    Sitrep,
    WaypointReached,
    RouteComplete,
    /// A unit reported an enemy contact.
    Contact,
    ObjectiveSecured,
    /// A squad reported how a takedown went: subdued, or loud (M7).
    Takedown,
}

/// Something that happened, as the player knows it.
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    Continue,
    Phase(Phase),
    Paused,
    SpeedChanged,
    Radio(&'a RadioEntry),
}

/// What the UI shows of the training.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TutorialView {
    /// Mission text key: the step texts are `tutorial.<key>.<step.text>`.
    pub key: String,
    /// The current step. `None`: the training is over or was skipped.
    pub step: Option<StepSpec>,
    pub index: usize,
    pub total: usize,
    pub chapters: u8,
    /// Mission time stands still while the instructor talks.
    pub holds: bool,
}

/// The training as it goes along.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tutorial {
    key: String,
    steps: Vec<StepSpec>,
    at: usize,
    phase: Phase,
    /// Everything that happened so far. A step whose trigger already happened
    /// passes at once, so the training never waits for something that is over.
    seen: HashSet<Trigger>,
}

impl Tutorial {
    pub fn new(spec: &TutorialSpec, key: &str) -> Self {
        Self {
            key: key.to_owned(),
            steps: spec.steps.clone(),
            at: 0,
            phase: Phase::Mission,
            seen: HashSet::new(),
        }
    }

    pub fn current(&self) -> Option<&StepSpec> {
        self.steps.get(self.at)
    }

    pub fn index(&self) -> usize {
        self.at
    }

    pub fn is_done(&self) -> bool {
        self.at >= self.steps.len()
    }

    /// The player gives up on the training: no more steps.
    pub fn skip(&mut self) {
        self.at = self.steps.len();
    }

    /// Mission time stands still while a step waits for "continue".
    pub fn holds(&self) -> bool {
        self.phase == Phase::Running && self.current().is_some_and(|s| s.until == Trigger::Continue)
    }

    /// Takes in what happened and moves on as far as it allows.
    pub fn observe(&mut self, event: Event<'_>) {
        if self.is_done() {
            return;
        }
        match event {
            Event::Continue => {
                if self.current().is_some_and(|s| s.until == Trigger::Continue) {
                    self.advance();
                }
            }
            Event::Phase(phase) => {
                self.phase = phase;
                // A player who moves on faster than the instructor talks skips
                // the rest of the old phase.
                let ahead = self.steps[self.at..]
                    .iter()
                    .position(|s| s.until == Trigger::Phase { phase });
                if let Some(offset) = ahead {
                    self.at += offset;
                    self.advance();
                }
            }
            Event::Paused => self.saw(&[Trigger::Paused]),
            Event::SpeedChanged => self.saw(&[Trigger::SpeedChanged]),
            Event::Radio(entry) => self.saw(&triggers_of(entry)),
        }
    }

    fn saw(&mut self, triggers: &[Trigger]) {
        self.seen.extend(triggers.iter().copied());
        if self.current().is_some_and(|s| self.seen.contains(&s.until)) {
            self.advance();
        }
    }

    /// Next step, and on past those that already happened.
    fn advance(&mut self) {
        self.at += 1;
        while self.current().is_some_and(|s| self.seen.contains(&s.until)) {
            self.at += 1;
        }
    }

    pub fn view(&self) -> TutorialView {
        TutorialView {
            key: self.key.clone(),
            step: self.current().cloned(),
            index: self.at.min(self.steps.len()),
            total: self.steps.len(),
            chapters: self.steps.iter().map(|s| s.chapter).max().unwrap_or(0),
            holds: self.holds(),
        }
    }
}

/// The triggers a radio log entry sets off.
fn triggers_of(entry: &RadioEntry) -> Vec<Trigger> {
    match entry {
        RadioEntry::Order { command, .. } => match command {
            Command::Order { action, .. } => vec![
                Trigger::Order { action: None },
                Trigger::Order {
                    action: Some(action.kind()),
                },
            ],
            Command::Codeword { .. } => vec![Trigger::Codeword],
            Command::Withdraw { .. } => Vec::new(),
        },
        RadioEntry::Withdrawn { .. } => Vec::new(),
        RadioEntry::Report(report) => match report.kind {
            ReportKind::Acknowledged { .. } => vec![Trigger::Acknowledged],
            ReportKind::Sitrep { .. } => vec![Trigger::Sitrep],
            ReportKind::WaypointReached { .. } => vec![Trigger::WaypointReached],
            ReportKind::RouteComplete => vec![Trigger::RouteComplete],
            ReportKind::Contact { .. } => vec![Trigger::Contact],
            ReportKind::ObjectiveSecured { .. } => vec![Trigger::ObjectiveSecured],
            ReportKind::Subdued { .. }
            | ReportKind::SubdueFailed {
                reason: SubdueFailure::Loud,
                ..
            } => vec![Trigger::Takedown],
            _ => Vec::new(),
        },
    }
}

impl TutorialSpec {
    /// Checks what serde cannot: there are steps, and each has its own text.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.steps.is_empty() {
            return Err("a tutorial needs at least one step".into());
        }
        let mut texts = HashSet::new();
        for step in &self.steps {
            if step.text.is_empty() {
                return Err("a tutorial step needs a text key".into());
            }
            if !texts.insert(&step.text) {
                return Err(format!("tutorial step {:?} is listed twice", step.text));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Action, Codeword};
    use crate::geom::{Pos, Tick};
    use crate::report::{Report, Tone};

    fn step(text: &str, until: Trigger) -> StepSpec {
        StepSpec {
            text: text.into(),
            chapter: 1,
            highlight: None,
            until,
        }
    }

    fn tutorial(steps: Vec<StepSpec>) -> Tutorial {
        Tutorial::new(&TutorialSpec { steps }, "training")
    }

    fn report(kind: ReportKind) -> RadioEntry {
        RadioEntry::Report(Report {
            from: "Eagle".into(),
            tick: Tick(1),
            received: Tick(1),
            kind,
            tone: Tone::Calm,
            gaps: Vec::new(),
        })
    }

    fn order(action: Action) -> RadioEntry {
        RadioEntry::Order {
            tick: Tick(1),
            call: 0,
            command: Command::order("Eagle", action),
        }
    }

    fn text(t: &Tutorial) -> Option<&str> {
        t.current().map(|s| s.text.as_str())
    }

    #[test]
    fn continue_moves_on_only_from_a_continue_step() {
        let mut t = tutorial(vec![
            step("a", Trigger::Continue),
            step("b", Trigger::Paused),
            step("c", Trigger::Continue),
        ]);
        t.observe(Event::Continue);
        assert_eq!(text(&t), Some("b"));
        t.observe(Event::Continue);
        assert_eq!(text(&t), Some("b"), "b waits for a pause");
        t.observe(Event::Paused);
        assert_eq!(text(&t), Some("c"));
        t.observe(Event::Continue);
        assert!(t.is_done());
        assert_eq!(t.view().step, None);
    }

    #[test]
    fn only_a_decided_takedown_counts_as_one() {
        let mut t = tutorial(vec![
            step("go", Trigger::Takedown),
            step("after", Trigger::Continue),
        ]);
        t.observe(Event::Radio(&report(ReportKind::SubdueFailed {
            contact: 1,
            reason: SubdueFailure::NoContact,
        })));
        assert_eq!(text(&t), Some("go"), "too far off: try again");
        t.observe(Event::Radio(&report(ReportKind::Subdued {
            contact: 1,
            detained: 2,
        })));
        assert_eq!(text(&t), Some("after"));
    }

    #[test]
    fn a_phase_change_skips_ahead_to_its_step() {
        let mut t = tutorial(vec![
            step("read", Trigger::Continue),
            step("more", Trigger::Continue),
            step(
                "to-recon",
                Trigger::Phase {
                    phase: Phase::Recon,
                },
            ),
            step("recon", Trigger::Continue),
        ]);
        t.observe(Event::Phase(Phase::Recon));
        assert_eq!(text(&t), Some("recon"));
        t.observe(Event::Phase(Phase::Mission));
        assert_eq!(text(&t), Some("recon"), "going back changes nothing");
    }

    #[test]
    fn orders_and_reports_set_off_their_triggers() {
        let entries = [
            (order(Action::Report), Trigger::Order { action: None }),
            (
                order(Action::Report),
                Trigger::Order {
                    action: Some(ActionKind::Report),
                },
            ),
            (
                RadioEntry::Order {
                    tick: Tick(1),
                    call: 0,
                    command: Command::Codeword {
                        word: Codeword::Anchor,
                    },
                },
                Trigger::Codeword,
            ),
            (
                report(ReportKind::Acknowledged {
                    action: ActionKind::Halt,
                    on: None,
                }),
                Trigger::Acknowledged,
            ),
            (
                report(ReportKind::Sitrep {
                    pos: Pos::new(0, 0),
                    moving: true,
                    escorting: false,
                }),
                Trigger::Sitrep,
            ),
            (
                report(ReportKind::WaypointReached {
                    waypoint: "A".into(),
                    pos: Pos::new(0, 0),
                }),
                Trigger::WaypointReached,
            ),
            (report(ReportKind::RouteComplete), Trigger::RouteComplete),
            (
                report(ReportKind::Contact {
                    contact: 1,
                    pos: Pos::new(0, 0),
                    strength: None,
                    reliability: crate::intel::Reliability::Unclear,
                }),
                Trigger::Contact,
            ),
            (
                report(ReportKind::ObjectiveSecured {
                    building: "House".into(),
                }),
                Trigger::ObjectiveSecured,
            ),
        ];
        for (entry, trigger) in entries {
            let mut t = tutorial(vec![step("wait", trigger), step("next", Trigger::Continue)]);
            t.observe(Event::Radio(&report(ReportKind::Compromised)));
            assert_eq!(text(&t), Some("wait"), "{trigger:?}: unrelated report");
            t.observe(Event::Radio(&entry));
            assert_eq!(text(&t), Some("next"), "{trigger:?}");
        }
    }

    #[test]
    fn an_order_of_another_kind_does_not_count() {
        let mut t = tutorial(vec![
            step(
                "report",
                Trigger::Order {
                    action: Some(ActionKind::Report),
                },
            ),
            step("next", Trigger::Continue),
        ]);
        t.observe(Event::Radio(&order(Action::Halt)));
        assert_eq!(text(&t), Some("report"));
        t.observe(Event::Radio(&order(Action::Report)));
        assert_eq!(text(&t), Some("next"));
    }

    #[test]
    fn what_already_happened_does_not_have_to_happen_again() {
        let mut t = tutorial(vec![
            step("talk", Trigger::Continue),
            step("wait-contact", Trigger::Contact),
            step("explain", Trigger::Continue),
        ]);
        let contact = report(ReportKind::Contact {
            contact: 1,
            pos: Pos::new(0, 0),
            strength: Some(2),
            reliability: crate::intel::Reliability::Probable,
        });
        t.observe(Event::Radio(&contact));
        assert_eq!(text(&t), Some("talk"), "a talking step waits for the click");
        t.observe(Event::Continue);
        assert_eq!(text(&t), Some("explain"), "the contact came earlier");
    }

    #[test]
    fn time_stands_still_only_while_the_instructor_talks_during_the_mission() {
        let mut t = tutorial(vec![
            step("before", Trigger::Continue),
            step(
                "start",
                Trigger::Phase {
                    phase: Phase::Running,
                },
            ),
            step("talk", Trigger::Continue),
            step("act", Trigger::Paused),
        ]);
        assert!(!t.holds(), "no mission running yet");
        t.observe(Event::Phase(Phase::Running));
        assert_eq!(text(&t), Some("talk"));
        assert!(t.holds());
        assert!(t.view().holds);
        t.observe(Event::Continue);
        assert!(!t.holds(), "the player has to act");
    }

    #[test]
    fn skipping_ends_the_training() {
        let mut t = tutorial(vec![
            step("a", Trigger::Continue),
            step("b", Trigger::Paused),
        ]);
        t.skip();
        assert!(t.is_done());
        assert!(!t.holds());
        let view = t.view();
        assert_eq!((view.index, view.total, view.step), (2, 2, None));
    }

    #[test]
    fn steps_need_their_own_texts() {
        assert!(TutorialSpec { steps: vec![] }.check().is_err());
        let twice = TutorialSpec {
            steps: vec![step("a", Trigger::Continue), step("a", Trigger::Paused)],
        };
        assert!(twice.check().is_err());
        let fine = TutorialSpec {
            steps: vec![step("a", Trigger::Continue), step("b", Trigger::Paused)],
        };
        assert!(fine.check().is_ok());
    }

    #[test]
    fn steps_parse_from_mission_json() {
        let json = r#"{"steps":[
            {"text":"hello","chapter":1,"highlight":"phase_bar"},
            {"text":"go","until":{"type":"phase","phase":"recon"}},
            {"text":"report","until":{"type":"order","action":"report"}},
            {"text":"any","until":{"type":"order"}}
        ]}"#;
        let spec: TutorialSpec = serde_json::from_str(json).unwrap();
        assert_eq!(spec.steps[0].until, Trigger::Continue);
        assert_eq!(spec.steps[0].highlight, Some(Highlight::PhaseBar));
        assert_eq!(
            spec.steps[1].until,
            Trigger::Phase {
                phase: Phase::Recon
            }
        );
        assert_eq!(
            spec.steps[2].until,
            Trigger::Order {
                action: Some(ActionKind::Report)
            }
        );
        assert_eq!(spec.steps[3].until, Trigger::Order { action: None });
    }
}
