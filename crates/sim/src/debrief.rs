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
    /// Every squad is out of action (M10).
    Overrun,
    /// The enemy held the sector (M10).
    SectorLost,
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
    Outcome {
        outcome: Outcome,
    },
    Compromised {
        squads: u32,
    },
    Civilians {
        endangered: bool,
    },
    Violations {
        count: u32,
    },
    TimeLeft {
        left: Tick,
    },
    Dawn,
    /// Battles (M10): the squads' average fighting strength at the end, percent.
    Casualties {
        strength: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Grading {
    pub criterion: Criterion,
    pub grade: Grade,
    pub detail: Detail,
}

/// The assessment in one word, from the outcome and the grades (M6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Failed, or a rule of engagement broken.
    Inquiry,
    /// Accomplished with a failed criterion, or aborted cleanly.
    UnderReview,
    /// Accomplished, nothing failed.
    Satisfactory,
    /// Accomplished, everything good.
    Commendation,
}

impl Verdict {
    /// A clean, timely abort is no failure (DESIGN.md, pillar 4): it gets
    /// `UnderReview`, never `Inquiry`.
    pub fn of(outcome: Outcome, gradings: &[Grading]) -> Self {
        let rules_broken = gradings
            .iter()
            .any(|g| g.criterion == Criterion::Rules && g.grade != Grade::Good);
        let any = |grade: Grade| gradings.iter().any(|g| g.grade == grade);
        match outcome {
            Outcome::Failed { .. } => Verdict::Inquiry,
            _ if rules_broken => Verdict::Inquiry,
            Outcome::Aborted => Verdict::UnderReview,
            Outcome::Success if any(Grade::Bad) => Verdict::UnderReview,
            Outcome::Success if any(Grade::Partial) => Verdict::Satisfactory,
            Outcome::Success => Verdict::Commendation,
        }
    }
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
    /// Subdued by a squad (M7).
    pub detained: bool,
    /// Slipped away during the takedown.
    pub escaped: u32,
    /// Fighters left at the end (M10 battles; `strength` is how many it started with).
    pub left: u32,
    /// Broke under fire and ran (M10).
    pub broken: bool,
}

/// One takedown as it really went (M7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Takedown {
    pub squad: String,
    /// The contact number in the order.
    pub contact: String,
    pub at: Tick,
    pub result: TakedownResult,
    /// Counted against the rules of engagement.
    pub violation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TakedownResult {
    /// No noise. `reported` is what the squad said it holds.
    Silent {
        detained: u32,
        escaped: u32,
        reported: u32,
    },
    /// It turned loud: alarm.
    Loud,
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
    /// Fighting strength at the end, percent (M10).
    pub strength: u32,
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
    pub verdict: Verdict,
    pub ended_at: Tick,
    pub time_limit: Tick,
    pub gradings: Vec<Grading>,
    pub alarm_at: Option<Tick>,
    pub enemies: Vec<EnemyTruth>,
    pub buildings: Vec<BuildingTruth>,
    pub units: Vec<UnitTruth>,
    pub intel: Vec<IntelCheck>,
    pub takedowns: Vec<Takedown>,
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
        let gradings = if mission.battle.is_some() {
            battle_gradings(world, outcome, ended_at, time_limit)
        } else {
            vec![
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
            ]
        };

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
                    strength: enemy.start_strength,
                    left: enemy.strength,
                    broken: enemy.routed,
                    start: enemy.start,
                    pos: enemy.pos,
                    contacts: labels.into_iter().map(|l| format!("C{l}")).collect(),
                    detained: enemy.detained,
                    escaped: enemy.escaped,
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
            verdict: Verdict::of(outcome, &gradings),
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
                    strength: u.strength.div_ceil(1000),
                })
                .collect(),
            intel,
            takedowns: world.takedowns.clone(),
            variant: mission.variant.clone(),
            history,
        }
    }
}

/// A battle is judged by its result, the losses and (taking a sector) the
/// pace; there are no civilians and no takedown rules on the field.
fn battle_gradings(
    world: &WorldState,
    outcome: Outcome,
    ended_at: Tick,
    limit: Tick,
) -> Vec<Grading> {
    let squads: Vec<u32> = world.squads().map(|u| u.strength.div_ceil(1000)).collect();
    let strength = squads.iter().sum::<u32>() / (squads.len().max(1) as u32);
    let mut gradings = vec![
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
            grade: match strength {
                70.. => Grade::Good,
                40..70 => Grade::Partial,
                _ => Grade::Bad,
            },
            detail: Detail::Casualties { strength },
        },
    ];
    let take = world
        .battle
        .as_ref()
        .is_some_and(|b| b.goal == crate::mission::BattleGoal::Take);
    if take {
        let left = Tick(limit.0.saturating_sub(ended_at.0));
        gradings.push(Grading {
            criterion: Criterion::Time,
            grade: if outcome != Outcome::Success {
                Grade::Bad
            } else if left.0 * 2 >= limit.0 {
                Grade::Good
            } else {
                Grade::Partial
            },
            detail: Detail::TimeLeft { left },
        });
    }
    gradings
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

    fn grades(pairs: &[(Criterion, Grade)]) -> Vec<Grading> {
        pairs
            .iter()
            .map(|&(criterion, grade)| Grading {
                criterion,
                grade,
                detail: Detail::Dawn,
            })
            .collect()
    }

    #[test]
    fn verdict_follows_outcome_and_grades() {
        use Criterion::*;
        use Grade::*;
        let all_good = grades(&[
            (Mission, Good),
            (OwnPeople, Good),
            (Civilians, Good),
            (Rules, Good),
            (Time, Good),
        ]);
        assert_eq!(
            Verdict::of(Outcome::Success, &all_good),
            Verdict::Commendation
        );
        let late = grades(&[(Mission, Good), (Rules, Good), (Time, Partial)]);
        assert_eq!(Verdict::of(Outcome::Success, &late), Verdict::Satisfactory);
        let spotted = grades(&[(Mission, Good), (Rules, Good), (OwnPeople, Bad)]);
        assert_eq!(
            Verdict::of(Outcome::Success, &spotted),
            Verdict::UnderReview
        );
        let broken = grades(&[(Mission, Good), (Rules, Partial)]);
        assert_eq!(Verdict::of(Outcome::Success, &broken), Verdict::Inquiry);
        let clean_abort = grades(&[(Mission, Partial), (Rules, Good), (OwnPeople, Bad)]);
        assert_eq!(
            Verdict::of(Outcome::Aborted, &clean_abort),
            Verdict::UnderReview,
            "abort is legitimate"
        );
        assert_eq!(Verdict::of(Outcome::Aborted, &broken), Verdict::Inquiry);
        let dawn = Outcome::Failed {
            reason: FailReason::Dawn,
        };
        assert_eq!(Verdict::of(dawn, &all_good), Verdict::Inquiry);
        assert!(
            Verdict::Commendation > Verdict::Satisfactory
                && Verdict::UnderReview > Verdict::Inquiry
        );
    }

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
