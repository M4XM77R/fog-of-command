//! The end of a mission: outcome, grades and the truth for the debrief.
//!
//! `Debrief` is the one place where truth leaves the crate (architecture rule 1,
//! with its M4 addition): a summary built only once the mission is over.

use serde::Serialize;

use crate::geom::{Pos, Tick};
use crate::history::History;
use crate::mission::{IntelClaim, Mission};
use crate::plan::Plan;
use crate::world::{Objective, WorldState};

/// How a mission ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Outcome {
    /// The objective was brought to the pickup point.
    Success,
    /// `Abort` was called and every squad reached the pickup point.
    Aborted,
    Failed {
        reason: FailReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailReason {
    /// Time ran out.
    Dawn,
    /// The objective was taken away after an alarm.
    ObjectiveMoved,
}

/// The five criteria from DESIGN.md ("Bewertung").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    Mission,
    OwnPeople,
    Civilians,
    Rules,
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Good,
    Partial,
    Bad,
}

/// The fact behind a grade, for the UI to put into words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Detail {
    Outcome { outcome: Outcome },
    Compromised { squads: u32 },
    Civilians { endangered: bool },
    Violations { count: u32 },
    TimeLeft { left: Tick },
    Dawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Grading {
    pub criterion: Criterion,
    pub grade: Grade,
    pub detail: Detail,
}

/// Finishing with at least this much time left counts as good.
pub const GOOD_TIME_LEFT: Tick = Tick::from_secs(10 * 60);

/// An enemy group as it really was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnemyTruth {
    pub strength: u32,
    pub start: Pos,
    /// Where it was at the end.
    pub pos: Pos,
    /// The contact numbers units gave it (`C1`, ...). Empty: never seen.
    pub contacts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildingTruth {
    pub name: String,
    pub pos: Pos,
    pub civilians: u32,
    pub guards: u32,
    pub objective: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitTruth {
    pub callsign: String,
    pub pos: Pos,
    pub compromised: bool,
}

/// Whether an informant tip the player had was right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntelCheck {
    pub id: String,
    pub correct: bool,
}

/// Everything for the debrief screen. Built once, when the mission is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Debrief {
    pub outcome: Outcome,
    pub ended_at: Tick,
    pub time_limit: Tick,
    pub gradings: Vec<Grading>,
    pub alarm_at: Option<Tick>,
    pub enemies: Vec<EnemyTruth>,
    pub buildings: Vec<BuildingTruth>,
    pub units: Vec<UnitTruth>,
    pub intel: Vec<IntelCheck>,
    /// How the night was set up (mission variant), if the mission has variants.
    pub variant: Option<String>,
    /// Stress curves, replay markers, garbled calls in clear.
    pub history: History,
}

/// An enemy tip counts as right if a group started within this distance (or
/// within the tip's own uncertainty, if larger) and the strength, if given, fits.
const TIP_TOLERANCE: i64 = 15_000;

impl Debrief {
    pub(crate) fn build(
        world: &WorldState,
        mission: &Mission,
        plan: &Plan,
        outcome: Outcome,
        ended_at: Tick,
        history: History,
    ) -> Self {
        let compromised = world.squads().filter(|u| u.compromised).count() as u32;
        let time_limit = mission.time_limit();
        let gradings = vec![
            Grading {
                criterion: Criterion::Mission,
                grade: match outcome {
                    Outcome::Success => Grade::Good,
                    Outcome::Aborted => Grade::Partial,
                    Outcome::Failed { .. } => Grade::Bad,
                },
                detail: Detail::Outcome { outcome },
            },
            Grading {
                criterion: Criterion::OwnPeople,
                grade: match compromised {
                    0 => Grade::Good,
                    1 => Grade::Partial,
                    _ => Grade::Bad,
                },
                detail: Detail::Compromised {
                    squads: compromised,
                },
            },
            Grading {
                criterion: Criterion::Civilians,
                grade: if world.civilians_endangered {
                    Grade::Bad
                } else {
                    Grade::Good
                },
                detail: Detail::Civilians {
                    endangered: world.civilians_endangered,
                },
            },
            Grading {
                criterion: Criterion::Rules,
                grade: match world.rule_violations {
                    0 => Grade::Good,
                    1 => Grade::Partial,
                    _ => Grade::Bad,
                },
                detail: Detail::Violations {
                    count: world.rule_violations,
                },
            },
            time_grading(outcome, ended_at, time_limit),
        ];

        let enemies = world
            .enemies
            .iter()
            .enumerate()
            .map(|(e, enemy)| {
                let mut labels: Vec<u32> = world
                    .units
                    .iter()
                    .filter_map(|u| u.sightings[e].map(|s| s.label))
                    .collect();
                labels.sort_unstable();
                EnemyTruth {
                    strength: enemy.strength,
                    start: enemy.start,
                    pos: enemy.pos,
                    contacts: labels.into_iter().map(|l| format!("C{l}")).collect(),
                }
            })
            .collect();

        let intel = mission
            .intel
            .iter()
            .enumerate()
            .filter(|&(i, _)| plan.knows_tip(mission, i))
            .map(|(i, tip)| {
                let correct = match &tip.says {
                    IntelClaim::Enemy { pos, strength } => {
                        let tolerance = TIP_TOLERANCE.max(tip.reliability.max_position_error());
                        world.enemies.iter().any(|e| {
                            e.start.distance_to(pos.to_pos()) <= tolerance
                                && strength.is_none_or(|s| s == e.strength)
                        })
                    }
                    IntelClaim::ObjectiveIn { building } => mission
                        .buildings
                        .iter()
                        .any(|b| &b.name == building && b.objective),
                };
                IntelCheck {
                    id: format!("INF{}", i + 1),
                    correct,
                }
            })
            .collect();

        Self {
            outcome,
            ended_at,
            time_limit,
            gradings,
            alarm_at: world.alarm,
            enemies,
            buildings: world
                .buildings
                .iter()
                .map(|b| BuildingTruth {
                    name: b.name.clone(),
                    pos: b.pos(),
                    civilians: b.civilians,
                    guards: b.guards,
                    objective: b.objective && world.objective != Objective::Moved,
                })
                .collect(),
            units: world
                .units
                .iter()
                .map(|u| UnitTruth {
                    callsign: u.callsign.clone(),
                    pos: u.pos,
                    compromised: u.compromised,
                })
                .collect(),
            intel,
            variant: mission.variant.clone(),
            history,
        }
    }
}

fn time_grading(outcome: Outcome, ended_at: Tick, limit: Tick) -> Grading {
    let (grade, detail) = match outcome {
        Outcome::Failed {
            reason: FailReason::Dawn,
        } => (Grade::Bad, Detail::Dawn),
        _ => {
            let left = Tick(limit.0.saturating_sub(ended_at.0));
            let grade = if limit.0 == 0 || left >= GOOD_TIME_LEFT {
                Grade::Good
            } else {
                Grade::Partial
            };
            (grade, Detail::TimeLeft { left })
        }
    };
    Grading {
        criterion: Criterion::Time,
        grade,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_good_with_ten_minutes_left_and_bad_at_dawn() {
        let limit = Tick::from_secs(2400);
        let early = time_grading(Outcome::Success, Tick::from_secs(1800), limit);
        assert_eq!(early.grade, Grade::Good);
        let late = time_grading(Outcome::Success, Tick::from_secs(1801), limit);
        assert_eq!(late.grade, Grade::Partial);
        let dawn = time_grading(
            Outcome::Failed {
                reason: FailReason::Dawn,
            },
            limit,
            limit,
        );
        assert_eq!((dawn.grade, dawn.detail), (Grade::Bad, Detail::Dawn));
    }
}
