//! The player's plan: what recon was bought, and how each squad moves and behaves.
//! Together with the seed and the command log it fixes a whole run.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::command::{Action, Codeword, CodewordOrder};
use crate::geom::{Tick, Waypoint};
use crate::mission::Mission;

/// Recon bought with points before the mission (DESIGN.md phase 2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recon {
    /// Indices into `Mission::intel` of the bought tips. Free tips need not be listed.
    pub tips: Vec<usize>,
    /// Index into the observation post's `sites`, if one was bought.
    pub post: Option<usize>,
    pub drone_points: u32,
}

/// How a squad moves (DESIGN.md phase 4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// 70 % speed, enemies notice the squad only at half the range.
    Quiet,
    #[default]
    Fast,
}

/// What a squad does on its own when it sees a new enemy group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactRule {
    /// Stop and report.
    Hold,
    /// Keep going and report (as before M4).
    #[default]
    Continue,
    /// Go back to the last waypoint reached and hold there.
    Evade,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquadPlan {
    pub route: Vec<Waypoint>,
    /// Route on `Abort`. Empty: straight to the pickup point.
    pub fallback: Vec<Waypoint>,
    pub on_codeword: Vec<CodewordOrder>,
    pub pace: Pace,
    pub on_contact: ContactRule,
}

/// The whole plan. `squads` has one entry per squad of the mission, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub recon: Recon,
    pub squads: Vec<SquadPlan>,
}

/// Why a plan does not fit its mission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlanError {
    TooManyPoints {
        spent: u32,
        available: u32,
    },
    UnknownTip {
        index: usize,
    },
    UnknownPostSite {
        index: usize,
    },
    NoDrone,
    WrongSquadCount {
        expected: usize,
        got: usize,
    },
    AbortIsFixed,
    CodewordTwice {
        squad: usize,
        codeword: Codeword,
    },
    UnknownBuilding {
        name: String,
    },
    /// Contacts only exist once the mission runs: no takedown in the plan.
    SubdueInPlan,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for PlanError {}

impl Plan {
    /// The starting point of planning: no recon, the mission's suggested routes,
    /// default behaviour.
    pub fn suggested(mission: &Mission) -> Self {
        Self {
            recon: Recon::default(),
            squads: mission
                .squads
                .iter()
                .map(|s| SquadPlan {
                    route: s.route(),
                    ..SquadPlan::default()
                })
                .collect(),
        }
    }

    /// Recon points this plan spends.
    pub fn points_spent(&self, mission: &Mission) -> u32 {
        let tips: u32 = self
            .recon
            .tips
            .iter()
            .filter_map(|&i| mission.intel.get(i))
            .map(|t| t.cost)
            .sum();
        let post = if self.recon.post.is_some() {
            mission.recon.post_cost
        } else {
            0
        };
        tips + post + self.recon.drone_points
    }

    /// Bought drone flight time.
    pub fn drone_time(&self, mission: &Mission) -> Tick {
        Tick::from_secs(u64::from(self.recon.drone_points) * mission.recon.drone_s_per_point)
    }

    /// Whether the tip with this index is known to the player.
    pub fn knows_tip(&self, mission: &Mission, index: usize) -> bool {
        mission.intel.get(index).is_some_and(|t| t.cost == 0) || self.recon.tips.contains(&index)
    }

    /// Checks only the recon part (DESIGN.md phase 2).
    pub fn validate_recon(&self, mission: &Mission) -> Result<(), PlanError> {
        if let Some(&index) = self.recon.tips.iter().find(|&&i| i >= mission.intel.len()) {
            return Err(PlanError::UnknownTip { index });
        }
        if let Some(index) = self.recon.post {
            let sites = mission
                .observation_post
                .as_ref()
                .map_or(0, |p| p.sites.len());
            if index >= sites {
                return Err(PlanError::UnknownPostSite { index });
            }
        }
        if self.recon.drone_points > 0 && mission.drone.is_none() {
            return Err(PlanError::NoDrone);
        }
        let mut unique = self.recon.tips.clone();
        unique.sort_unstable();
        unique.dedup();
        let spent = Plan {
            recon: Recon {
                tips: unique,
                ..self.recon.clone()
            },
            squads: Vec::new(),
        }
        .points_spent(mission);
        if spent > mission.recon.points {
            return Err(PlanError::TooManyPoints {
                spent,
                available: mission.recon.points,
            });
        }
        Ok(())
    }

    /// Checks the whole plan against the mission.
    pub fn validate(&self, mission: &Mission) -> Result<(), PlanError> {
        self.validate_recon(mission)?;
        if self.squads.len() != mission.squads.len() {
            return Err(PlanError::WrongSquadCount {
                expected: mission.squads.len(),
                got: self.squads.len(),
            });
        }
        for (squad, plan) in self.squads.iter().enumerate() {
            for (i, order) in plan.on_codeword.iter().enumerate() {
                if order.codeword == Codeword::Abort {
                    return Err(PlanError::AbortIsFixed);
                }
                if plan.on_codeword[..i]
                    .iter()
                    .any(|o| o.codeword == order.codeword)
                {
                    return Err(PlanError::CodewordTwice {
                        squad,
                        codeword: order.codeword,
                    });
                }
                match &order.action {
                    Action::Secure(name) if mission.building(name).is_none() => {
                        return Err(PlanError::UnknownBuilding { name: name.clone() });
                    }
                    Action::Subdue(_) => return Err(PlanError::SubdueInPlan),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NACHTLICHT: &str = include_str!("../../../missions/nachtlicht.json");

    fn mission() -> Mission {
        Mission::from_json(NACHTLICHT).unwrap()
    }

    fn paid_tips(m: &Mission) -> Vec<usize> {
        (0..m.intel.len())
            .filter(|&i| m.intel[i].cost > 0)
            .collect()
    }

    #[test]
    fn suggested_plan_is_valid_and_spends_nothing() {
        let m = mission();
        let plan = Plan::suggested(&m);
        assert_eq!(plan.validate(&m), Ok(()));
        assert_eq!(plan.points_spent(&m), 0);
    }

    #[test]
    fn points_add_up_and_may_not_exceed_the_budget() {
        let m = mission();
        let mut plan = Plan::suggested(&m);
        plan.recon.post = Some(0);
        plan.recon.drone_points = m.recon.points - m.recon.post_cost;
        assert_eq!(plan.points_spent(&m), m.recon.points);
        assert_eq!(plan.validate(&m), Ok(()));
        plan.recon.tips = vec![paid_tips(&m)[0]];
        assert!(matches!(
            plan.validate(&m),
            Err(PlanError::TooManyPoints { .. })
        ));
    }

    #[test]
    fn free_tips_are_known_without_buying() {
        let m = mission();
        let plan = Plan::suggested(&m);
        let free = m.intel.iter().position(|t| t.cost == 0).unwrap();
        let paid = paid_tips(&m)[0];
        assert!(plan.knows_tip(&m, free));
        assert!(!plan.knows_tip(&m, paid));
    }

    #[test]
    fn drone_time_follows_the_points() {
        let m = mission();
        let mut plan = Plan::suggested(&m);
        plan.recon.drone_points = 2;
        assert_eq!(
            plan.drone_time(&m),
            Tick::from_secs(2 * m.recon.drone_s_per_point)
        );
    }

    #[test]
    fn broken_plans_are_rejected() {
        let m = mission();
        let base = Plan::suggested(&m);
        let mut p = base.clone();
        p.recon.tips = vec![99];
        assert_eq!(p.validate(&m), Err(PlanError::UnknownTip { index: 99 }));
        let mut p = base.clone();
        p.recon.post = Some(9);
        assert_eq!(p.validate(&m), Err(PlanError::UnknownPostSite { index: 9 }));
        let mut p = base.clone();
        p.squads.pop();
        assert!(matches!(
            p.validate(&m),
            Err(PlanError::WrongSquadCount { .. })
        ));
        let mut p = base.clone();
        p.squads[0].on_codeword = vec![CodewordOrder {
            codeword: Codeword::Abort,
            action: Action::Halt,
        }];
        assert_eq!(p.validate(&m), Err(PlanError::AbortIsFixed));
        let mut p = base.clone();
        p.squads[1].on_codeword = vec![
            CodewordOrder {
                codeword: Codeword::Anchor,
                action: Action::Halt,
            },
            CodewordOrder {
                codeword: Codeword::Anchor,
                action: Action::Resume,
            },
        ];
        assert!(matches!(
            p.validate(&m),
            Err(PlanError::CodewordTwice { squad: 1, .. })
        ));
        let mut p = base.clone();
        p.squads[0].on_codeword = vec![CodewordOrder {
            codeword: Codeword::Heron,
            action: Action::Secure("Castle".into()),
        }];
        assert!(matches!(
            p.validate(&m),
            Err(PlanError::UnknownBuilding { .. })
        ));
        let mut p = base;
        p.squads[0].on_codeword = vec![CodewordOrder {
            codeword: Codeword::Heron,
            action: Action::Subdue(1),
        }];
        assert_eq!(p.validate(&m), Err(PlanError::SubdueInPlan));
    }

    #[test]
    fn plan_json_round_trips() {
        let m = mission();
        let mut plan = Plan::suggested(&m);
        plan.squads[0].pace = Pace::Quiet;
        plan.squads[0].on_contact = ContactRule::Evade;
        plan.squads[0].on_codeword = vec![CodewordOrder {
            codeword: Codeword::Lantern,
            action: Action::Secure("Barn".into()),
        }];
        let json = serde_json::to_string(&plan).unwrap();
        assert!(json.contains(r#""pace":"quiet","on_contact":"evade""#));
        assert_eq!(serde_json::from_str::<Plan>(&json).unwrap(), plan);
    }
}
