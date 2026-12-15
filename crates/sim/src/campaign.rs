//! The campaign (M8): a base that grows between operations. Credits buy
//! facilities and units; each operation against an outpost of the region is
//! generated (`operation::generate`) and played as a normal mission. Its
//! verdict pays out, captures the outpost, or makes it stronger.
//!
//! `Campaign` is the whole state, truth included (outpost strengths). It is
//! saved by the backend; the UI only ever gets a `CampaignView`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::{Facility, UnitClass, UnitStats};
use crate::debrief::{Outcome, Verdict};
use crate::front::{self, BattleKind, Difficulty, Group, GroupView, Raider, RaiderView, Side};
use crate::mission::Mission;
use crate::operation::{self, RosterUnit, Support};
use crate::region::{Cell, ObjectiveKind, OutpostKind, Region, STRONGHOLD_AFTER, Terrain};

/// Start credits on normal difficulty.
pub const START_CREDITS: u32 = 600;
/// Bumped when the saved campaign changes shape: older saves start over.
pub const CAMPAIGN_VERSION: u32 = 2;
/// Log entries kept.
const LOG_MAX: usize = 80;

/// Why a base action or an operation was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CampaignError {
    NotEnoughCredits {
        needed: u32,
        have: u32,
    },
    MaxLevel,
    Requires {
        facility: Facility,
        level: u8,
    },
    UnknownOutpost,
    Captured,
    /// The stronghold waits until enough outposts are taken.
    Locked {
        needed: usize,
    },
    NoUnits,
    TooManyUnits {
        slots: usize,
    },
    UnknownUnit {
        callsign: String,
    },
    /// Boat teams only go to outposts by the sea.
    NeedsCoast {
        callsign: String,
    },
    UnknownGroup,
    TooManyGroups {
        max: usize,
    },
    NotAtBase,
    AlreadyMoved,
    AlreadyFought,
    Unreachable,
    /// Nothing to attack there, or not next to the group.
    NoTarget,
    /// The campaign is won or lost.
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationResult {
    Success,
    Aborted,
    Failed,
}

/// The base's diary, newest last. Typed, the UI words it (rule 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LogEntry {
    Founded {
        day: u32,
        region: String,
    },
    Built {
        day: u32,
        facility: Facility,
        level: u8,
        cost: u32,
    },
    Recruited {
        day: u32,
        callsign: String,
        class: UnitClass,
        cost: u32,
    },
    Operation {
        day: u32,
        codename: String,
        outpost: String,
        result: OperationResult,
        verdict: Option<Verdict>,
        /// Reward paid out.
        credits: u32,
        captured: bool,
        reinforced: bool,
    },
    Won {
        day: u32,
    },
    /// A battle on the front map. `place` names the outpost of an assault.
    Battle {
        day: u32,
        group: u32,
        kind: BattleKind,
        place: Option<String>,
        won: bool,
    },
    BaseAttacked {
        day: u32,
        held: bool,
        /// Defences left.
        hp: u8,
    },
    /// The militia took an outpost back.
    Retaken {
        day: u32,
        outpost: String,
    },
    /// An outpost's garrison fought off raiders.
    Held {
        day: u32,
        outpost: String,
    },
    /// A new day and the money that came with it.
    Dawn {
        day: u32,
        income: u32,
    },
    Lost {
        day: u32,
    },
    /// A unit was wiped out in battle and is gone (M10).
    UnitLost {
        day: u32,
        callsign: String,
    },
    /// The player called a battle off: the group pulled back (M10).
    CalledOff {
        day: u32,
        group: u32,
        place: Option<String>,
    },
}

/// An operation the player launched: the mission plus what it needs to
/// settle the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub outpost: u32,
    /// The battle group that attacks, if launched from the front map.
    pub group: Option<u32>,
    pub codename: String,
    pub units: Vec<RosterUnit>,
    pub sortie_cost: u32,
    /// Seed of the simulation (picks where the objective really is).
    pub seed: u64,
    pub mission: Mission,
    /// A commanded battle against this cell (M10) instead of a covert operation.
    pub battle: Option<Cell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Campaign {
    /// `CAMPAIGN_VERSION` when saved.
    pub version: u32,
    pub seed: u64,
    pub difficulty: Difficulty,
    pub region: Region,
    pub day: u32,
    pub credits: u32,
    pub facilities: BTreeMap<Facility, u8>,
    pub roster: Vec<RosterUnit>,
    pub log: Vec<LogEntry>,
    /// Who holds each cell, row by row like the terrain.
    pub owner: Vec<Side>,
    pub groups: Vec<Group>,
    /// Truth: militia bands in the field.
    pub raiders: Vec<Raider>,
    /// Base defences left; at 0 the base falls.
    pub base_hp: u8,
    /// Last id handed to a group or raider.
    pub next_id: u32,
    /// Battles fought, so every battle rolls its own dice.
    pub battles: u32,
}

/// Mixes numbers into one seed (SplitMix64 finaliser).
pub(crate) fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Campaign {
    /// A new campaign on normal difficulty.
    pub fn new(seed: u64) -> Campaign {
        Campaign::start(seed, Difficulty::Normal)
    }

    /// A new campaign: a fresh region, a command post, barracks and two rifle squads.
    pub fn start(seed: u64, difficulty: Difficulty) -> Campaign {
        let region = Region::generate(seed);
        let mut facilities = BTreeMap::new();
        facilities.insert(Facility::CommandPost, 1);
        facilities.insert(Facility::Barracks, 1);
        let mut c = Campaign {
            version: CAMPAIGN_VERSION,
            seed,
            difficulty,
            day: 1,
            credits: difficulty.start_credits(),
            facilities,
            roster: Vec::new(),
            log: vec![LogEntry::Founded {
                day: 1,
                region: region.name.clone(),
            }],
            owner: front::initial_territory(&region),
            groups: Vec::new(),
            raiders: Vec::new(),
            base_hp: difficulty.base_hp(),
            next_id: 0,
            battles: 0,
            region,
        };
        for _ in 0..2 {
            let callsign = c.next_callsign(UnitClass::Rifle);
            c.roster.push(RosterUnit::new(callsign, UnitClass::Rifle));
        }
        c
    }

    pub fn level(&self, facility: Facility) -> u8 {
        self.facilities.get(&facility).copied().unwrap_or(0)
    }

    pub fn slots(&self) -> usize {
        Facility::deploy_slots(self.level(Facility::CommandPost))
    }

    pub fn captured(&self) -> usize {
        self.region.outposts.iter().filter(|o| o.captured).count()
    }

    pub fn won(&self) -> bool {
        self.region.outposts.iter().all(|o| o.captured)
    }

    fn support(&self) -> Support {
        Support {
            radar: self.level(Facility::Radar),
            airstrip: self.level(Facility::Airstrip),
            hospital: self.level(Facility::FieldHospital),
        }
    }

    fn pay(&mut self, cost: u32) -> Result<(), CampaignError> {
        if self.credits < cost {
            return Err(CampaignError::NotEnoughCredits {
                needed: cost,
                have: self.credits,
            });
        }
        self.credits -= cost;
        Ok(())
    }

    pub(crate) fn note(&mut self, entry: LogEntry) {
        self.log.push(entry);
        if self.log.len() > LOG_MAX {
            self.log.remove(0);
        }
    }

    /// Builds a facility or raises it one level.
    pub fn build(&mut self, facility: Facility) -> Result<(), CampaignError> {
        self.check_running()?;
        let level = self.level(facility) + 1;
        let cost = facility.cost(level).ok_or(CampaignError::MaxLevel)?;
        self.pay(cost)?;
        self.facilities.insert(facility, level);
        self.note(LogEntry::Built {
            day: self.day,
            facility,
            level,
            cost,
        });
        Ok(())
    }

    fn next_callsign(&self, class: UnitClass) -> String {
        let taken = |name: &str| self.roster.iter().any(|u| u.callsign == name);
        let names = class.callsigns();
        if let Some(free) = names.iter().find(|n| !taken(n)) {
            return (*free).to_owned();
        }
        (2..)
            .flat_map(|n| names.iter().map(move |name| format!("{name}-{n}")))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    /// Recruits one unit of this class. Returns its callsign.
    pub fn recruit(&mut self, class: UnitClass) -> Result<String, CampaignError> {
        self.check_running()?;
        let (facility, level) = class.requires();
        if self.level(facility) < level {
            return Err(CampaignError::Requires { facility, level });
        }
        self.pay(class.cost())?;
        let callsign = self.next_callsign(class);
        self.roster.push(RosterUnit::new(callsign.clone(), class));
        self.note(LogEntry::Recruited {
            day: self.day,
            callsign: callsign.clone(),
            class,
            cost: class.cost(),
        });
        Ok(callsign)
    }

    /// Checks the deployment and generates the operation. Nothing is paid yet:
    /// that happens when the mission starts (`begin`).
    pub fn prepare(&self, outpost: u32, callsigns: &[String]) -> Result<Operation, CampaignError> {
        let target = self
            .region
            .outpost(outpost)
            .ok_or(CampaignError::UnknownOutpost)?;
        if target.captured {
            return Err(CampaignError::Captured);
        }
        if target.kind == OutpostKind::Stronghold && self.captured() < STRONGHOLD_AFTER {
            return Err(CampaignError::Locked {
                needed: STRONGHOLD_AFTER,
            });
        }
        if callsigns.is_empty() {
            return Err(CampaignError::NoUnits);
        }
        if callsigns.len() > self.slots() {
            return Err(CampaignError::TooManyUnits {
                slots: self.slots(),
            });
        }
        let mut units = Vec::new();
        for callsign in callsigns {
            let unit = self
                .roster
                .iter()
                .find(|u| &u.callsign == callsign)
                .filter(|u| !units.contains(*u))
                .ok_or_else(|| CampaignError::UnknownUnit {
                    callsign: callsign.clone(),
                })?;
            if unit.class == UnitClass::Boat && !target.coastal {
                return Err(CampaignError::NeedsCoast {
                    callsign: callsign.clone(),
                });
            }
            units.push(unit.clone());
        }
        let sortie_cost = units.iter().map(|u| u.class.sortie_cost()).sum();
        if self.credits < sortie_cost {
            return Err(CampaignError::NotEnoughCredits {
                needed: sortie_cost,
                have: self.credits,
            });
        }
        let layout = mix(
            mix(self.seed, u64::from(outpost)),
            u64::from(target.attempts),
        );
        let mission =
            operation::generate(target, &self.region.name, &units, self.support(), layout);
        Ok(Operation {
            outpost,
            group: None,
            codename: operation::codename(layout).to_owned(),
            units,
            sortie_cost,
            seed: mix(layout, 1),
            mission,
            battle: None,
        })
    }

    /// A group next to an outpost attacks it as a played operation.
    pub fn prepare_group(&self, group: u32, outpost: u32) -> Result<Operation, CampaignError> {
        self.check_running()?;
        let g = self.group(group).ok_or(CampaignError::UnknownGroup)?;
        let target = self
            .region
            .outpost(outpost)
            .ok_or(CampaignError::UnknownOutpost)?;
        if g.fought {
            return Err(CampaignError::AlreadyFought);
        }
        let (dx, dy) = (g.cell.x - target.cell.x, g.cell.y - target.cell.y);
        if dx.abs() + dy.abs() != 1 {
            return Err(CampaignError::NoTarget);
        }
        let mut op = self.prepare(outpost, &g.units)?;
        op.group = Some(group);
        Ok(op)
    }

    /// The mission starts: fuel and ammunition are spent, the attempt counts,
    /// the group has acted for today.
    pub fn begin(&mut self, op: &Operation) {
        if op.battle.is_some() {
            self.begin_battle(op);
            return;
        }
        self.credits = self.credits.saturating_sub(op.sortie_cost);
        if let Some(o) = self.region.outpost_mut(op.outpost) {
            o.attempts += 1;
        }
        if let Some(g) = self.groups.iter_mut().find(|g| Some(g.id) == op.group) {
            g.moved = true;
            g.fought = true;
        }
    }

    /// Settles a finished operation. Success captures the outpost, pays by
    /// verdict and moves the group in; a failure lets the enemy reinforce and
    /// the group falls back; an abort changes nothing. The day goes on.
    /// `strengths`: each of `op.units`' fighting strength at the end, in
    /// percent, for a battle (empty: no losses).
    pub fn finish(
        &mut self,
        op: &Operation,
        outcome: &Outcome,
        verdict: Option<Verdict>,
        strengths: &[u32],
    ) {
        if op.battle.is_some() {
            self.apply_losses(&op.units, strengths);
            self.finish_battle(op, outcome, verdict);
            return;
        }
        let result = match outcome {
            Outcome::Success => OperationResult::Success,
            Outcome::Aborted => OperationResult::Aborted,
            Outcome::Failed { .. } => OperationResult::Failed,
        };
        let Some(o) = self.region.outpost_mut(op.outpost) else {
            return;
        };
        let mut credits = 0;
        let (mut captured, mut reinforced) = (false, false);
        match result {
            OperationResult::Success => {
                let pct = match verdict {
                    Some(Verdict::Commendation) => 100,
                    Some(Verdict::Satisfactory) => 75,
                    Some(Verdict::UnderReview) => 40,
                    Some(Verdict::Inquiry) | None => 25,
                };
                credits += o.reward * pct / 100;
                captured = true;
            }
            OperationResult::Failed => {
                o.reinforce();
                reinforced = true;
            }
            OperationResult::Aborted => {}
        }
        let outpost = o.name.clone();
        let cell = o.cell;
        self.credits += credits;
        let day = self.day;
        self.note(LogEntry::Operation {
            day,
            codename: op.codename.clone(),
            outpost,
            result,
            verdict,
            credits,
            captured,
            reinforced,
        });
        let group = self.groups.iter().position(|g| Some(g.id) == op.group);
        if captured {
            self.capture(op.outpost);
            if let Some(i) = group {
                self.groups[i].cell = cell;
            }
        } else if let (OperationResult::Failed, Some(i)) = (result, group) {
            self.retreat(i);
        }
    }

    pub fn view(&self) -> CampaignView {
        let exact = self.level(Facility::Radar) >= 1;
        let locked = self.captured() < STRONGHOLD_AFTER;
        CampaignView {
            seed: self.seed,
            region: self.region.name.clone(),
            day: self.day,
            credits: self.credits,
            width: self.region.width,
            height: self.region.height,
            terrain: self.region.terrain.clone(),
            base: self.region.base,
            slots: self.slots(),
            facilities: Facility::ALL
                .iter()
                .map(|&f| {
                    let level = self.level(f);
                    FacilityView {
                        facility: f,
                        level,
                        max_level: f.max_level(),
                        next_cost: f.cost(level + 1),
                    }
                })
                .collect(),
            recruits: UnitClass::ALL
                .iter()
                .map(|&c| {
                    let (facility, level) = c.requires();
                    RecruitView {
                        class: c,
                        cost: c.cost(),
                        sortie_cost: c.sortie_cost(),
                        requires: facility,
                        requires_level: level,
                        unlocked: self.level(facility) >= level,
                        stats: c.stats(),
                    }
                })
                .collect(),
            roster: self.roster.clone(),
            outposts: self
                .region
                .outposts
                .iter()
                .map(|o| OutpostView {
                    id: o.id,
                    name: o.name.clone(),
                    kind: o.kind,
                    objective: o.objective,
                    cell: o.cell,
                    terrain: o.terrain,
                    coastal: o.coastal,
                    threat_low: if exact { o.strength } else { o.estimate_low },
                    threat_high: if exact {
                        o.strength
                    } else {
                        o.estimate_low + 2
                    },
                    reward: o.reward,
                    status: if o.captured {
                        OutpostStatus::Captured
                    } else if o.kind == OutpostKind::Stronghold && locked {
                        OutpostStatus::Locked
                    } else {
                        OutpostStatus::Hostile
                    },
                    attempts: o.attempts,
                })
                .collect(),
            log: self.log.iter().rev().cloned().collect(),
            captured: self.captured(),
            stronghold_after: STRONGHOLD_AFTER,
            won: self.won(),
            lost: self.lost(),
            difficulty: self.difficulty,
            income: self.income(),
            base_hp: self.base_hp,
            base_hp_max: self.difficulty.base_hp(),
            owner: self.owner.clone(),
            max_groups: self.max_groups(),
            groups: self.group_views(),
            idle: self.idle(),
            raiders: self.raider_views(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutpostStatus {
    Hostile,
    Locked,
    Captured,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FacilityView {
    pub facility: Facility,
    pub level: u8,
    pub max_level: u8,
    /// Price of the next level, `None` at the top.
    pub next_cost: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecruitView {
    pub class: UnitClass,
    pub cost: u32,
    pub sortie_cost: u32,
    pub requires: Facility,
    pub requires_level: u8,
    pub unlocked: bool,
    pub stats: UnitStats,
}

/// An outpost as the player knows it: the strength only as an estimate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutpostView {
    pub id: u32,
    pub name: String,
    pub kind: OutpostKind,
    pub objective: ObjectiveKind,
    pub cell: Cell,
    pub terrain: Terrain,
    pub coastal: bool,
    /// Estimated strength, 1 to 5; equal with a radar.
    pub threat_low: u8,
    pub threat_high: u8,
    pub reward: u32,
    pub status: OutpostStatus,
    pub attempts: u32,
}

/// What the base screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CampaignView {
    pub seed: u64,
    pub region: String,
    pub day: u32,
    pub credits: u32,
    pub width: i32,
    pub height: i32,
    pub terrain: Vec<Terrain>,
    pub base: Cell,
    pub slots: usize,
    pub facilities: Vec<FacilityView>,
    pub recruits: Vec<RecruitView>,
    pub roster: Vec<RosterUnit>,
    pub outposts: Vec<OutpostView>,
    /// Newest first.
    pub log: Vec<LogEntry>,
    pub captured: usize,
    pub stronghold_after: usize,
    pub won: bool,
    pub lost: bool,
    pub difficulty: Difficulty,
    /// What the next dawn brings in.
    pub income: u32,
    pub base_hp: u8,
    pub base_hp_max: u8,
    /// Who holds each cell, row by row.
    pub owner: Vec<Side>,
    pub max_groups: usize,
    pub groups: Vec<GroupView>,
    /// Callsigns of units in no group.
    pub idle: Vec<String>,
    /// Only the raiders someone can see.
    pub raiders: Vec<RaiderView>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debrief::FailReason;

    fn names(c: &Campaign) -> Vec<String> {
        c.roster.iter().map(|u| u.callsign.clone()).collect()
    }

    fn first_open(c: &Campaign) -> u32 {
        c.view()
            .outposts
            .iter()
            .find(|o| o.status == OutpostStatus::Hostile)
            .unwrap()
            .id
    }

    #[test]
    fn a_new_campaign_starts_small() {
        let c = Campaign::new(1);
        assert_eq!(c.credits, START_CREDITS);
        assert_eq!(names(&c), ["Eagle", "Viper"]);
        assert_eq!(c.slots(), 2);
        assert_eq!(c, Campaign::new(1), "deterministic");
    }

    #[test]
    fn building_costs_credits_and_unlocks_units() {
        let mut c = Campaign::new(1);
        assert_eq!(
            c.recruit(UnitClass::Tank),
            Err(CampaignError::Requires {
                facility: Facility::MotorPool,
                level: 2
            })
        );
        c.build(Facility::MotorPool).unwrap();
        assert_eq!(c.credits, START_CREDITS - 350);
        assert_eq!(
            c.recruit(UnitClass::ArmouredCar),
            Err(CampaignError::NotEnoughCredits {
                needed: 260,
                have: START_CREDITS - 350
            })
        );
        c.credits = 10_000;
        assert_eq!(c.recruit(UnitClass::ArmouredCar).as_deref(), Ok("Rhino"));
        c.build(Facility::MotorPool).unwrap();
        assert_eq!(c.build(Facility::MotorPool), Err(CampaignError::MaxLevel));
        assert_eq!(c.recruit(UnitClass::Tank).as_deref(), Ok("Anvil"));
    }

    #[test]
    fn callsigns_run_out_into_numbers() {
        let mut c = Campaign::new(1);
        c.credits = 100_000;
        for _ in 0..5 {
            c.recruit(UnitClass::Rifle).unwrap();
        }
        assert_eq!(names(&c)[6], "Eagle-2");
    }

    #[test]
    fn deployment_is_checked() {
        let mut c = Campaign::new(4);
        let id = first_open(&c);
        let two = names(&c);
        assert_eq!(c.prepare(id, &[]), Err(CampaignError::NoUnits));
        assert_eq!(
            c.prepare(id, &["Nobody".into()]),
            Err(CampaignError::UnknownUnit {
                callsign: "Nobody".into()
            })
        );
        assert!(matches!(
            c.prepare(id, &[two[0].clone(), two[0].clone()]),
            Err(CampaignError::UnknownUnit { .. })
        ));
        c.credits = 10_000;
        c.recruit(UnitClass::Rifle).unwrap();
        assert_eq!(
            c.prepare(id, &names(&c)),
            Err(CampaignError::TooManyUnits { slots: 2 })
        );
        let stronghold = c
            .region
            .outposts
            .iter()
            .find(|o| o.kind == OutpostKind::Stronghold)
            .unwrap()
            .id;
        assert_eq!(
            c.prepare(stronghold, &two),
            Err(CampaignError::Locked { needed: 4 })
        );
        c.build(Facility::Harbour).unwrap();
        let pike = c.recruit(UnitClass::Boat).unwrap();
        if let Some(inland) = c.region.outposts.iter().find(|o| !o.coastal) {
            assert_eq!(
                c.prepare(inland.id, std::slice::from_ref(&pike)),
                Err(CampaignError::NeedsCoast { callsign: pike })
            );
        }
        let op = c.prepare(id, &two).unwrap();
        assert_eq!(op.sortie_cost, 20);
        assert_eq!(op.mission.squads.len(), 2);
        assert_eq!(
            op,
            c.prepare(id, &two).unwrap(),
            "same state, same operation"
        );
    }

    #[test]
    fn results_pay_capture_or_reinforce() {
        let mut c = Campaign::new(9);
        let id = first_open(&c);
        let squads = names(&c);
        let reward = c.region.outpost(id).unwrap().reward;

        let op = c.prepare(id, &squads).unwrap();
        c.begin(&op);
        assert_eq!(c.credits, START_CREDITS - 20);
        let before = c.region.outpost(id).unwrap().strength;
        c.finish(
            &op,
            &Outcome::Failed {
                reason: FailReason::Dawn,
            },
            Some(Verdict::Inquiry),
            &[],
        );
        let o = c.region.outpost(id).unwrap();
        assert_eq!(o.strength, (before + 1).min(5));
        assert!(!o.captured);
        assert_eq!(c.credits, START_CREDITS - 20);
        assert_eq!(c.day, 1, "only end_day moves the clock");

        let op2 = c.prepare(id, &squads).unwrap();
        assert_ne!(op2.mission, op.mission, "a new attempt, a new layout");
        c.begin(&op2);
        let credits = c.credits;
        c.finish(&op2, &Outcome::Success, Some(Verdict::Satisfactory), &[]);
        assert!(c.region.outpost(id).unwrap().captured);
        assert_eq!(c.credits, credits + reward * 75 / 100);
        assert_eq!(c.prepare(id, &squads), Err(CampaignError::Captured));
    }

    #[test]
    fn taking_every_outpost_wins_and_unlocks_the_stronghold() {
        let mut c = Campaign::new(12);
        let squads = names(&c);
        for _ in 0..STRONGHOLD_AFTER {
            let id = first_open(&c);
            let op = c.prepare(id, &squads).unwrap();
            c.begin(&op);
            c.finish(&op, &Outcome::Success, Some(Verdict::Commendation), &[]);
        }
        let view = c.view();
        assert!(
            view.outposts
                .iter()
                .all(|o| o.status != OutpostStatus::Locked)
        );
        while !c.won() {
            let id = first_open(&c);
            let op = c.prepare(id, &squads).unwrap();
            c.begin(&op);
            c.finish(&op, &Outcome::Success, Some(Verdict::Commendation), &[]);
        }
        assert!(matches!(c.log.last(), Some(LogEntry::Won { .. })));
        assert!(c.view().won);
    }

    #[test]
    fn the_view_hides_the_true_strength_until_there_is_a_radar() {
        let mut c = Campaign::new(3);
        let fuzzy = c.view();
        assert!(
            fuzzy
                .outposts
                .iter()
                .all(|o| o.threat_high == o.threat_low + 2)
        );
        c.credits = 1000;
        c.build(Facility::Radar).unwrap();
        let sharp = c.view();
        for (o, truth) in sharp.outposts.iter().zip(&c.region.outposts) {
            assert_eq!(
                (o.threat_low, o.threat_high),
                (truth.strength, truth.strength)
            );
        }
    }

    #[test]
    fn the_campaign_survives_a_save_file() {
        let mut c = Campaign::new(8);
        c.build(Facility::Radar).unwrap();
        let json = serde_json::to_string(&c).unwrap();
        let back: Campaign = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }
}
