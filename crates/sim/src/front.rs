//! The front (M9): the campaign region as a war map. Every land cell belongs
//! to the player, the militia or nobody. Battle groups march cell by cell and
//! attack outposts; militia raiders come out of the outposts, take ground back
//! and go for the base. One turn is one day (`Campaign::end_day`).
//!
//! Battles here are auto-resolved with a simple power comparison. An outpost
//! can also be attacked as a played operation (`Campaign::prepare_group`).
//!
//! Raiders are truth: the view only shows those someone can see.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::campaign::{Campaign, CampaignError, LogEntry, Operation, mix};
use crate::catalog::{Facility, UnitClass};
use crate::debrief::Outcome;
use crate::debrief::Verdict;
use crate::mission::BattleGoal;
use crate::operation::RosterUnit;
use crate::region::{Cell, OutpostKind, Region, STRONGHOLD_AFTER, Terrain};
use crate::skirmish::{self, BattleSetup, FIGHTERS_PER_STRENGTH};

/// Power of one point of outpost strength.
pub const OUTPOST_POWER: u32 = 5;
/// Power of one point of raider strength.
pub const RAIDER_POWER: u32 = 5;
/// The base defends itself with this, plus per command post level, plus
/// every group standing in it.
pub const BASE_POWER: u32 = 12;
pub const BASE_POWER_PER_LEVEL: u32 = 4;
/// A captured outpost keeps a small garrison that fights off raiders.
pub const GARRISON_POWER: u32 = 4;
/// Strength a unit gets back each dawn, percent: at the base (plus per field
/// hospital level) and in the field.
pub const HEAL_AT_BASE: u32 = 15;
pub const HEAL_PER_HOSPITAL: u32 = 10;
pub const HEAL_IN_FIELD: u32 = 5;
/// The base repairs one lost defence every this many days.
pub const REPAIR_EVERY: u32 = 7;
/// Daily income per captured outpost, on top of the mandate.
pub const INCOME_PER_OUTPOST: u32 = 25;
/// No raids in the first days.
pub const RAIDS_FROM_DAY: u32 = 3;
/// An auto-resolved assault pays this share of the outpost's reward.
pub const AUTO_REWARD_PCT: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Player,
    Enemy,
    Neutral,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn start_credits(self) -> u32 {
        match self {
            Difficulty::Easy => 800,
            Difficulty::Normal => 600,
            Difficulty::Hard => 450,
        }
    }

    /// The mandate's daily funding.
    pub fn income(self) -> u32 {
        match self {
            Difficulty::Easy => 70,
            Difficulty::Normal => 50,
            Difficulty::Hard => 40,
        }
    }

    /// A new raider every this many days.
    pub fn raid_every(self) -> u32 {
        match self {
            Difficulty::Easy => 6,
            Difficulty::Normal => 4,
            Difficulty::Hard => 3,
        }
    }

    /// Raiders in the field at most.
    pub fn raid_cap(self) -> usize {
        match self {
            Difficulty::Easy => 2,
            Difficulty::Normal => 3,
            Difficulty::Hard => 4,
        }
    }

    /// Lost base defences before the base falls.
    pub fn base_hp(self) -> u8 {
        match self {
            Difficulty::Easy => 4,
            Difficulty::Normal => 3,
            Difficulty::Hard => 2,
        }
    }

    fn raider_bonus(self) -> u8 {
        match self {
            Difficulty::Hard => 1,
            _ => 0,
        }
    }
}

/// Up to `slots` roster units that march and fight together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: u32,
    /// Callsigns from the roster.
    pub units: Vec<String>,
    pub cell: Cell,
    pub moved: bool,
    pub fought: bool,
}

/// A mobile militia band. Truth: the view only shows what is seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Raider {
    pub id: u32,
    pub cell: Cell,
    /// 1 to 4.
    pub strength: u8,
}

/// Who attacked whom in a battle on the front map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleKind {
    /// A group attacked an outpost.
    Assault,
    /// A group attacked raiders.
    Raid,
    /// Raiders attacked a group.
    Ambush,
}

/// Chance in percent that `attack` beats `defence`, kept between 5 and 95:
/// nothing on the front is certain.
///
/// Squared, because battles in the simulation favour the stronger side more
/// than a plain ratio would (M10): calibrated against `skirmish_balance`.
pub fn chance(attack: u32, defence: u32) -> u8 {
    let (a, d) = (u64::from(attack).pow(2), u64::from(defence).pow(2));
    if a + d == 0 {
        return 50;
    }
    (a * 100 / (a + d)).clamp(5, 95) as u8
}

/// The defender's bonus for the ground, in percent.
pub fn cover_pct(terrain: Terrain) -> u32 {
    match terrain {
        Terrain::Forest | Terrain::Hills => 125,
        Terrain::Mountains => 150,
        _ => 100,
    }
}

fn adjacent(a: Cell, b: Cell) -> bool {
    (a.x - b.x).abs() + (a.y - b.y).abs() == 1
}

/// Distance in cells counting diagonals as one step.
fn chebyshev(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// Breadth-first search: for each cell its distance from `from` and the cell
/// it was reached from. `open` decides which cells may be entered.
fn bfs(region: &Region, from: Cell, open: impl Fn(Cell) -> bool) -> Vec<Option<(u32, Cell)>> {
    let mut seen = vec![None; region.terrain.len()];
    seen[region.index(from)] = Some((0, from));
    let mut queue = VecDeque::from([from]);
    while let Some(cell) = queue.pop_front() {
        let dist = seen[region.index(cell)].map_or(0, |(d, _)| d);
        for next in region.neighbours(cell) {
            if seen[region.index(next)].is_none() && open(next) {
                seen[region.index(next)] = Some((dist + 1, cell));
                queue.push_back(next);
            }
        }
    }
    seen
}

/// The cells from `from` (exclusive) to `to` (inclusive) along the search.
fn path(region: &Region, seen: &[Option<(u32, Cell)>], from: Cell, to: Cell) -> Vec<Cell> {
    let mut out = Vec::new();
    let mut at = to;
    while at != from {
        out.push(at);
        match seen[region.index(at)] {
            Some((_, parent)) => at = parent,
            None => return Vec::new(),
        }
    }
    out.reverse();
    out
}

/// Who holds what at the start: the base area is ours, the ground around the
/// outposts the militia's, the rest is contested.
pub(crate) fn initial_territory(region: &Region) -> Vec<Side> {
    region
        .cells()
        .map(|c| {
            if !region.is_land(c) {
                Side::Neutral
            } else if c.dist2(region.base) <= 8 {
                Side::Player
            } else if region.outposts.iter().any(|o| {
                let reach = if o.kind == OutpostKind::Stronghold {
                    13
                } else {
                    10
                };
                c.dist2(o.cell) <= reach
            }) {
                Side::Enemy
            } else {
                Side::Neutral
            }
        })
        .collect()
}

impl Campaign {
    pub fn owner_at(&self, cell: Cell) -> Side {
        if !self.region.inside(cell) {
            return Side::Neutral;
        }
        self.owner
            .get(self.region.index(cell))
            .copied()
            .unwrap_or(Side::Neutral)
    }

    /// Land changes hands. The base itself is always ours.
    fn set_owner(&mut self, cell: Cell, side: Side) {
        if self.region.is_land(cell) && cell != self.region.base {
            let i = self.region.index(cell);
            if let Some(o) = self.owner.get_mut(i) {
                *o = side;
            }
        }
    }

    /// Flips every land cell within `radius2` of `centre` from `from` to `to`.
    fn flip_area(&mut self, centre: Cell, radius2: i32, from: Side, to: Side) {
        let cells: Vec<Cell> = self
            .region
            .cells()
            .filter(|&c| c.dist2(centre) <= radius2 && self.owner_at(c) == from)
            .collect();
        for c in cells {
            self.set_owner(c, to);
        }
    }

    pub fn lost(&self) -> bool {
        self.base_hp == 0
    }

    pub fn over(&self) -> bool {
        self.won() || self.lost()
    }

    pub(crate) fn check_running(&self) -> Result<(), CampaignError> {
        if self.over() {
            Err(CampaignError::Over)
        } else {
            Ok(())
        }
    }

    /// Groups the command post can lead at once.
    pub fn max_groups(&self) -> usize {
        usize::from(self.level(Facility::CommandPost)) + 1
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    fn group_index(&self, id: u32) -> Result<usize, CampaignError> {
        self.groups
            .iter()
            .position(|g| g.id == id)
            .ok_or(CampaignError::UnknownGroup)
    }

    pub(crate) fn group_units(&self, group: &Group) -> Vec<RosterUnit> {
        group
            .units
            .iter()
            .filter_map(|c| self.roster.iter().find(|u| &u.callsign == c))
            .cloned()
            .collect()
    }

    fn group_classes(&self, group: &Group) -> Vec<UnitClass> {
        self.group_units(group).iter().map(|u| u.class).collect()
    }

    /// Firepower of the group as it stands, losses counted.
    pub fn group_power(&self, group: &Group) -> u32 {
        self.group_units(group)
            .iter()
            .map(|u| (u.class.power() * u32::from(u.strength)).div_ceil(100))
            .sum()
    }

    pub fn group_moves(&self, group: &Group) -> u32 {
        self.group_classes(group)
            .iter()
            .map(|c| c.moves())
            .min()
            .unwrap_or(0)
    }

    fn group_sortie_cost(&self, group: &Group) -> u32 {
        self.group_classes(group)
            .iter()
            .map(|c| c.sortie_cost())
            .sum()
    }

    /// How far a group sees: recon units look one cell further, so does a radar.
    fn group_sight(&self, group: &Group) -> i32 {
        let recon = self.group_classes(group).contains(&UnitClass::Recon);
        2 + i32::from(recon) + i32::from(self.level(Facility::Radar))
    }

    /// The group standing on this cell (outside the base, at most one).
    fn group_at(&self, cell: Cell) -> Option<usize> {
        self.groups.iter().position(|g| g.cell == cell)
    }

    fn raider_at(&self, cell: Cell) -> Option<usize> {
        self.raiders.iter().position(|r| r.cell == cell)
    }

    fn hostile_outpost_at(&self, cell: Cell) -> Option<u32> {
        self.region
            .outposts
            .iter()
            .find(|o| o.cell == cell && !o.captured)
            .map(|o| o.id)
    }

    /// Roster units in no group: they stay at the base.
    pub fn idle(&self) -> Vec<String> {
        self.roster
            .iter()
            .filter(|u| !self.groups.iter().any(|g| g.units.contains(&u.callsign)))
            .map(|u| u.callsign.clone())
            .collect()
    }

    fn next_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// A deterministic roll from 0 to 99, a new one for every battle.
    /// A fresh seed for the next battle.
    fn battle_seed(&mut self) -> u64 {
        self.battles += 1;
        mix(mix(self.seed, u64::from(self.day)), u64::from(self.battles))
    }

    /// What a battle at `cell` is made of (M10).
    pub(crate) fn battle_setup(
        &mut self,
        goal: BattleGoal,
        units: Vec<RosterUnit>,
        strength: u8,
        cell: Cell,
    ) -> BattleSetup {
        let outpost = (goal == BattleGoal::Take)
            .then(|| self.hostile_outpost_at(cell))
            .flatten()
            .and_then(|o| self.region.outpost(o))
            .map(|o| o.name.clone());
        BattleSetup {
            goal,
            units,
            fighters: u32::from(strength) * FIGHTERS_PER_STRENGTH,
            terrain: self.region.at(cell),
            outpost,
            region: self.region.name.clone(),
            seed: self.battle_seed(),
        }
    }

    /// Fights a battle out in the simulation, without the player (M10).
    /// Returns whether our side won.
    fn fight(
        &mut self,
        goal: BattleGoal,
        units: Vec<RosterUnit>,
        strength: u8,
        cell: Cell,
    ) -> bool {
        let setup = self.battle_setup(goal, units, strength, cell);
        let result = skirmish::auto_resolve(&setup);
        self.apply_losses(&setup.units, &result.strengths);
        result.outcome == Outcome::Success
    }

    /// Writes battle losses back to the roster (`strengths` in the order of
    /// `units`, percent): they stay until healed. A unit at 0 is gone; a
    /// group left empty disbands. Units not on the roster (a garrison) are
    /// ignored.
    pub(crate) fn apply_losses(&mut self, units: &[RosterUnit], strengths: &[u32]) {
        for (unit, &strength) in units.iter().zip(strengths) {
            let Some(i) = self.roster.iter().position(|u| u.callsign == unit.callsign) else {
                continue;
            };
            if strength == 0 {
                let callsign = self.roster.remove(i).callsign;
                for g in &mut self.groups {
                    g.units.retain(|c| *c != callsign);
                }
                self.note(LogEntry::UnitLost {
                    day: self.day,
                    callsign,
                });
            } else {
                self.roster[i].strength = strength.min(100) as u8;
            }
        }
        self.groups.retain(|g| !g.units.is_empty());
    }

    /// Units heal at dawn: quickly at the base (more with a field hospital),
    /// slowly in the field.
    fn heal(&mut self) {
        let at_base =
            HEAL_AT_BASE + HEAL_PER_HOSPITAL * u32::from(self.level(Facility::FieldHospital));
        let base = self.region.base;
        for i in 0..self.roster.len() {
            let callsign = &self.roster[i].callsign;
            let in_field = self
                .groups
                .iter()
                .any(|g| g.cell != base && g.units.contains(callsign));
            let gain = if in_field { HEAL_IN_FIELD } else { at_base };
            let u = &mut self.roster[i];
            u.strength = (u32::from(u.strength) + gain).min(100) as u8;
        }
    }

    /// Forms a group at the base from idle units.
    pub fn form_group(&mut self, callsigns: &[String]) -> Result<u32, CampaignError> {
        self.check_running()?;
        if callsigns.is_empty() {
            return Err(CampaignError::NoUnits);
        }
        if callsigns.len() > self.slots() {
            return Err(CampaignError::TooManyUnits {
                slots: self.slots(),
            });
        }
        if self.groups.len() >= self.max_groups() {
            return Err(CampaignError::TooManyGroups {
                max: self.max_groups(),
            });
        }
        let idle = self.idle();
        let mut units: Vec<String> = Vec::new();
        for c in callsigns {
            if !idle.contains(c) || units.contains(c) {
                return Err(CampaignError::UnknownUnit {
                    callsign: c.clone(),
                });
            }
            units.push(c.clone());
        }
        let id = self.next_id();
        self.groups.push(Group {
            id,
            units,
            cell: self.region.base,
            moved: false,
            fought: false,
        });
        Ok(id)
    }

    /// Sends a group's units back to the barracks. Only at the base.
    pub fn disband_group(&mut self, id: u32) -> Result<(), CampaignError> {
        self.check_running()?;
        let i = self.group_index(id)?;
        if self.groups[i].cell != self.region.base {
            return Err(CampaignError::NotAtBase);
        }
        self.groups.remove(i);
        Ok(())
    }

    /// Where a group may march: over land, around raiders and hostile outposts.
    fn march_search(&self, group: &Group) -> Vec<Option<(u32, Cell)>> {
        bfs(&self.region, group.cell, |c| {
            self.region.is_land(c)
                && self.raider_at(c).is_none()
                && self.hostile_outpost_at(c).is_none()
        })
    }

    /// The cells a group can end its march on today.
    pub fn reach(&self, group: &Group) -> Vec<Cell> {
        if group.moved {
            return Vec::new();
        }
        let moves = self.group_moves(group);
        let seen = self.march_search(group);
        self.region
            .cells()
            .filter(|&c| {
                c != group.cell
                    && seen[self.region.index(c)].is_some_and(|(d, _)| d <= moves)
                    && (c == self.region.base || self.group_at(c).is_none())
            })
            .collect()
    }

    /// Marches a group. Every cell on the way becomes ours.
    pub fn move_group(&mut self, id: u32, to: Cell) -> Result<(), CampaignError> {
        self.check_running()?;
        let i = self.group_index(id)?;
        let group = self.groups[i].clone();
        if group.moved {
            return Err(CampaignError::AlreadyMoved);
        }
        if !self.reach(&group).contains(&to) {
            return Err(CampaignError::Unreachable);
        }
        let seen = self.march_search(&group);
        for c in path(&self.region, &seen, group.cell, to) {
            self.set_owner(c, Side::Player);
        }
        let g = &mut self.groups[i];
        g.cell = to;
        g.moved = true;
        Ok(())
    }

    /// The raider band or hostile outpost a group could attack on this cell.
    fn check_target(&self, group: &Group, target: Cell) -> Result<(), CampaignError> {
        if group.fought {
            return Err(CampaignError::AlreadyFought);
        }
        if !adjacent(group.cell, target) {
            return Err(CampaignError::NoTarget);
        }
        if let Some(id) = self.hostile_outpost_at(target) {
            let o = self
                .region
                .outpost(id)
                .ok_or(CampaignError::UnknownOutpost)?;
            if o.kind == OutpostKind::Stronghold && self.captured() < STRONGHOLD_AFTER {
                return Err(CampaignError::Locked {
                    needed: STRONGHOLD_AFTER,
                });
            }
            return Ok(());
        }
        if self.raider_at(target).is_some() && self.visible(target) {
            return Ok(());
        }
        Err(CampaignError::NoTarget)
    }

    /// Checks an attack and what it costs. Returns the group's index.
    fn check_attack(&self, id: u32, target: Cell) -> Result<(usize, u32), CampaignError> {
        self.check_running()?;
        let i = self.group_index(id)?;
        let group = &self.groups[i];
        self.check_target(group, target)?;
        let cost = self.group_sortie_cost(group);
        if self.credits < cost {
            return Err(CampaignError::NotEnoughCredits {
                needed: cost,
                have: self.credits,
            });
        }
        Ok((i, cost))
    }

    /// Attacks a neighbouring outpost or raider band, auto-resolved in the
    /// simulation. Costs the group's fuel and ammunition. Returns whether the
    /// attack won.
    pub fn attack(&mut self, id: u32, target: Cell) -> Result<bool, CampaignError> {
        let (i, cost) = self.check_attack(id, target)?;
        self.credits -= cost;
        let (strength, _, _) = self.enemy_at(target)?;
        let units = self.group_units(&self.groups[i].clone());
        let won = self.fight(BattleGoal::Take, units, strength, target);
        self.settle_attack(id, target, won, AUTO_REWARD_PCT)?;
        Ok(won)
    }

    /// A battle the player commands (M10): the group takes the neighbouring
    /// cell, or holds its own ground against a raider band when it stands on
    /// the base or a captured outpost. Nothing is paid or rolled yet.
    pub fn prepare_battle(&self, id: u32, target: Cell) -> Result<Operation, CampaignError> {
        let (i, cost) = self.check_attack(id, target)?;
        let group = &self.groups[i];
        let (strength, place, _) = self.enemy_at(target)?;
        let goal = self.battle_goal(group, target);
        // The terrain of the ground fought over.
        let ground = if goal == BattleGoal::Hold {
            group.cell
        } else {
            target
        };
        let seed = mix(
            mix(self.seed, u64::from(self.day)),
            u64::from(self.battles + 1),
        );
        let setup = BattleSetup {
            goal,
            units: self.group_units(group),
            fighters: u32::from(strength) * FIGHTERS_PER_STRENGTH,
            terrain: self.region.at(ground),
            outpost: place,
            region: self.region.name.clone(),
            seed,
        };
        Ok(Operation {
            outpost: self.hostile_outpost_at(target).unwrap_or(0),
            group: Some(id),
            codename: crate::operation::codename(seed).to_owned(),
            units: setup.units.clone(),
            sortie_cost: cost,
            seed,
            mission: skirmish::generate(&setup),
            battle: Some(target),
        })
    }

    /// Take the target, or hold: a raider band next to a group on the base or
    /// a captured outpost is met there.
    fn battle_goal(&self, group: &Group, target: Cell) -> BattleGoal {
        let ours = group.cell == self.region.base
            || self
                .region
                .outposts
                .iter()
                .any(|o| o.captured && o.cell == group.cell);
        if ours && self.hostile_outpost_at(target).is_none() {
            BattleGoal::Hold
        } else {
            BattleGoal::Take
        }
    }

    /// A commanded battle starts: paid, counted, the group has acted.
    pub(crate) fn begin_battle(&mut self, op: &Operation) {
        self.credits = self.credits.saturating_sub(op.sortie_cost);
        self.battles += 1;
        if let Some(g) = self.groups.iter_mut().find(|g| Some(g.id) == op.group) {
            g.moved = true;
            g.fought = true;
        }
    }

    /// A commanded battle is over. A won outpost pays by the verdict, but never
    /// less than an auto-resolved one.
    /// Called off, the group just pulls back: nothing is won or lost.
    pub(crate) fn finish_battle(
        &mut self,
        op: &Operation,
        outcome: &Outcome,
        verdict: Option<Verdict>,
    ) {
        let (Some(target), Some(id)) = (op.battle, op.group) else {
            return;
        };
        if *outcome == Outcome::Aborted {
            let place = self.enemy_at(target).ok().and_then(|(_, place, _)| place);
            self.note(LogEntry::CalledOff {
                day: self.day,
                group: id,
                place,
            });
            // The group may be gone: every unit in it fell.
            if let Ok(i) = self.group_index(id)
                && self.battle_goal(&self.groups[i], target) == BattleGoal::Take
            {
                self.retreat(i);
            }
            return;
        }
        let won = *outcome == Outcome::Success;
        let pct = match verdict {
            Some(Verdict::Commendation) => 100,
            Some(Verdict::Satisfactory) => 80,
            _ => AUTO_REWARD_PCT,
        };
        // The target may be gone (a raider that moved on cannot): ignore errors.
        let _ = self.settle_attack(id, target, won, pct);
    }

    /// Logs an attack and applies its result: a win takes the cell (and the
    /// outpost, paying `reward_pct` of its reward), a loss reinforces the
    /// outpost and the group falls back.
    fn settle_attack(
        &mut self,
        id: u32,
        target: Cell,
        won: bool,
        reward_pct: u32,
    ) -> Result<(), CampaignError> {
        let (_, place, kind) = self.enemy_at(target)?;
        // Gone if every unit in it fell.
        let i = self.group_index(id).ok();
        if let Some(i) = i {
            let g = &mut self.groups[i];
            g.moved = true;
            g.fought = true;
        }
        self.note(LogEntry::Battle {
            day: self.day,
            group: id,
            kind,
            place,
            won,
        });
        if won {
            if let Some(oid) = self.hostile_outpost_at(target) {
                let reward = self
                    .region
                    .outpost(oid)
                    .map_or(0, |o| o.reward * reward_pct / 100);
                self.credits += reward;
                self.capture(oid);
            } else if let Some(r) = self.raider_at(target) {
                self.raiders.remove(r);
            }
            if let Some(i) = i {
                self.groups[i].cell = target;
            }
            self.set_owner(target, Side::Player);
        } else {
            if let Some(oid) = self.hostile_outpost_at(target)
                && let Some(o) = self.region.outpost_mut(oid)
            {
                o.reinforce();
            }
            if let Some(i) = i {
                self.retreat(i);
            }
        }
        Ok(())
    }

    /// The enemy at a target cell: its strength, the outpost's name, the kind
    /// of battle.
    pub(crate) fn enemy_at(
        &self,
        target: Cell,
    ) -> Result<(u8, Option<String>, BattleKind), CampaignError> {
        if let Some(oid) = self.hostile_outpost_at(target) {
            let o = self
                .region
                .outpost(oid)
                .ok_or(CampaignError::UnknownOutpost)?;
            Ok((o.strength, Some(o.name.clone()), BattleKind::Assault))
        } else {
            let r = self.raider_at(target).ok_or(CampaignError::NoTarget)?;
            Ok((self.raiders[r].strength, None, BattleKind::Raid))
        }
    }

    /// An outpost falls to us: the ground around it follows.
    pub(crate) fn capture(&mut self, outpost: u32) {
        let Some(o) = self.region.outpost_mut(outpost) else {
            return;
        };
        o.captured = true;
        let cell = o.cell;
        self.set_owner(cell, Side::Player);
        self.flip_area(cell, 5, Side::Enemy, Side::Player);
        if self.won() {
            self.note(LogEntry::Won { day: self.day });
        }
    }

    /// A beaten group falls back one cell towards the base, if it can.
    pub(crate) fn retreat(&mut self, i: usize) {
        let from = self.groups[i].cell;
        let base = self.region.base;
        let step = self
            .region
            .neighbours(from)
            .filter(|&c| {
                self.region.is_land(c)
                    && c.dist2(base) < from.dist2(base)
                    && self.raider_at(c).is_none()
                    && self.hostile_outpost_at(c).is_none()
                    && (c == base || self.group_at(c).is_none())
            })
            .min_by_key(|&c| (c.dist2(base), c.y, c.x));
        if let Some(c) = step {
            self.groups[i].cell = c;
        }
    }

    fn base_power(&self) -> u32 {
        let garrison: u32 = self
            .groups
            .iter()
            .filter(|g| g.cell == self.region.base)
            .map(|g| self.group_power(g))
            .sum();
        BASE_POWER + BASE_POWER_PER_LEVEL * u32::from(self.level(Facility::CommandPost)) + garrison
    }

    /// Income at dawn: the mandate plus every captured outpost.
    pub fn income(&self) -> u32 {
        self.difficulty.income() + INCOME_PER_OUTPOST * self.captured() as u32
    }

    /// The day ends: the militia moves, raiders fight, new ones come out,
    /// the money comes in and every group may act again.
    pub fn end_day(&mut self) -> Result<(), CampaignError> {
        self.check_running()?;
        self.move_raiders();
        if self.lost() {
            self.note(LogEntry::Lost { day: self.day });
            return Ok(());
        }
        self.spawn_raider();
        if self.day % REPAIR_EVERY == 0 {
            self.base_hp = (self.base_hp + 1).min(self.difficulty.base_hp());
        }
        self.heal();
        let income = self.income();
        self.credits += income;
        self.day += 1;
        for g in &mut self.groups {
            g.moved = false;
            g.fought = false;
        }
        self.note(LogEntry::Dawn {
            day: self.day,
            income,
        });
        Ok(())
    }

    /// Every raider takes one step towards the nearest thing of ours it can
    /// take: an unguarded captured outpost or the base. A group in the way
    /// is attacked.
    fn move_raiders(&mut self) {
        let ids: Vec<u32> = self.raiders.iter().map(|r| r.id).collect();
        for id in ids {
            if self.lost() {
                return;
            }
            let Some(ri) = self.raiders.iter().position(|r| r.id == id) else {
                continue;
            };
            let raider = self.raiders[ri].clone();
            let base = self.region.base;
            let seen = bfs(&self.region, raider.cell, |c| {
                self.region.is_land(c) && self.raider_at(c).is_none()
            });
            let mut targets: Vec<Cell> = self
                .region
                .outposts
                .iter()
                .filter(|o| o.captured && self.group_at(o.cell).is_none())
                .map(|o| o.cell)
                .collect();
            targets.push(base);
            let Some(goal) = targets
                .into_iter()
                .filter_map(|c| seen[self.region.index(c)].map(|(d, _)| (d, c)))
                .min_by_key(|&(d, c)| (d, c.y, c.x))
                .map(|(_, c)| c)
            else {
                continue;
            };
            let Some(&step) = path(&self.region, &seen, raider.cell, goal).first() else {
                continue;
            };
            if step == base {
                let guard = skirmish::garrison(self.base_power());
                let held = self.fight(BattleGoal::Hold, guard, raider.strength, step);
                if !held {
                    self.base_hp = self.base_hp.saturating_sub(1);
                }
                self.raiders.remove(ri);
                self.note(LogEntry::BaseAttacked {
                    day: self.day,
                    held,
                    hp: self.base_hp,
                });
            } else if let Some(gi) = self.group_at(step) {
                let group = self.groups[gi].clone();
                let units = self.group_units(&group);
                let held = self.fight(BattleGoal::Hold, units, raider.strength, step);
                self.note(LogEntry::Battle {
                    day: self.day,
                    group: group.id,
                    kind: BattleKind::Ambush,
                    place: None,
                    won: held,
                });
                if held {
                    self.raiders.remove(ri);
                } else if let Ok(gi) = self.group_index(group.id) {
                    self.retreat(gi);
                }
            } else if let Some(oi) = self
                .region
                .outposts
                .iter()
                .position(|o| o.cell == step && o.captured)
            {
                let cover = cover_pct(self.region.at(step));
                let guard = skirmish::garrison(GARRISON_POWER * cover / 100);
                let held = self.fight(BattleGoal::Hold, guard, raider.strength, step);
                self.raiders.remove(ri);
                let o = &mut self.region.outposts[oi];
                let name = o.name.clone();
                if held {
                    self.note(LogEntry::Held {
                        day: self.day,
                        outpost: name,
                    });
                } else {
                    o.captured = false;
                    o.strength = raider.strength.max(1);
                    o.estimate_low = o
                        .estimate_low
                        .clamp(o.strength.saturating_sub(2).max(1), o.strength);
                    self.set_owner(step, Side::Enemy);
                    self.flip_area(step, 2, Side::Player, Side::Enemy);
                    self.note(LogEntry::Retaken {
                        day: self.day,
                        outpost: name,
                    });
                }
            } else {
                self.raiders[ri].cell = step;
                self.set_owner(step, Side::Enemy);
            }
        }
    }

    /// Now and then an outpost sends out a new band.
    fn spawn_raider(&mut self) {
        let d = self.difficulty;
        if self.day < RAIDS_FROM_DAY
            || self.day % d.raid_every() != 0
            || self.raiders.len() >= d.raid_cap()
        {
            return;
        }
        let open: Vec<(Cell, u8)> = self
            .region
            .outposts
            .iter()
            .filter(|o| !o.captured)
            .map(|o| (o.cell, o.strength))
            .collect();
        if open.is_empty() {
            return;
        }
        let pick = (mix(mix(self.seed, u64::from(self.day)), 0xBAD) % open.len() as u64) as usize;
        let (home, strength) = open[pick];
        let Some(cell) = self.region.neighbours(home).find(|&c| {
            self.region.is_land(c)
                && c != self.region.base
                && self.raider_at(c).is_none()
                && self.group_at(c).is_none()
                && self.hostile_outpost_at(c).is_none()
                && !self.region.outposts.iter().any(|o| o.cell == c)
        }) else {
            return;
        };
        let id = self.next_id();
        self.raiders.push(Raider {
            id,
            cell,
            strength: (1 + strength / 2 + d.raider_bonus()).min(4),
        });
        self.set_owner(cell, Side::Enemy);
    }

    /// Whether anyone of ours can see this cell.
    pub fn visible(&self, cell: Cell) -> bool {
        let radar = i32::from(self.level(Facility::Radar));
        chebyshev(cell, self.region.base) <= 2 + radar
            || self
                .groups
                .iter()
                .any(|g| chebyshev(cell, g.cell) <= self.group_sight(g))
            || self
                .region
                .outposts
                .iter()
                .any(|o| o.captured && chebyshev(cell, o.cell) <= 1 + radar)
    }

    /// The odds a group would have against this target, as far as we know:
    /// the range spans the strength estimate.
    fn odds(&self, group: &Group, target: Cell) -> (u8, u8) {
        let power = self.group_power(group);
        let cover = cover_pct(self.region.at(target));
        let exact = self.level(Facility::Radar) >= 1;
        let (low, high, unit) = if let Some(o) = self
            .hostile_outpost_at(target)
            .and_then(|id| self.region.outpost(id))
        {
            if exact {
                (o.strength, o.strength, OUTPOST_POWER)
            } else {
                (o.estimate_low, o.estimate_low + 2, OUTPOST_POWER)
            }
        } else if let Some(r) = self.raider_at(target).map(|i| &self.raiders[i]) {
            if exact {
                (r.strength, r.strength, RAIDER_POWER)
            } else {
                (1, 4, RAIDER_POWER)
            }
        } else {
            (0, 0, 0)
        };
        let against = |s: u8| u32::from(s) * unit * cover / 100;
        (chance(power, against(high)), chance(power, against(low)))
    }

    pub(crate) fn group_views(&self) -> Vec<GroupView> {
        self.groups
            .iter()
            .map(|g| {
                let targets = if g.fought {
                    Vec::new()
                } else {
                    self.region
                        .neighbours(g.cell)
                        .filter(|&c| self.check_target(g, c).is_ok())
                        .map(|c| {
                            let (chance_low, chance_high) = self.odds(g, c);
                            TargetView {
                                cell: c,
                                outpost: self.hostile_outpost_at(c),
                                chance_low,
                                chance_high,
                                hold: self.battle_goal(g, c) == BattleGoal::Hold,
                            }
                        })
                        .collect()
                };
                GroupView {
                    id: g.id,
                    units: self.group_units(g),
                    cell: g.cell,
                    power: self.group_power(g),
                    moves: self.group_moves(g),
                    sortie_cost: self.group_sortie_cost(g),
                    moved: g.moved,
                    fought: g.fought,
                    at_base: g.cell == self.region.base,
                    reach: self.reach(g),
                    targets,
                }
            })
            .collect()
    }

    pub(crate) fn raider_views(&self) -> Vec<RaiderView> {
        let exact = self.level(Facility::Radar) >= 1;
        self.raiders
            .iter()
            .filter(|r| self.visible(r.cell))
            .map(|r| RaiderView {
                cell: r.cell,
                strength: exact.then_some(r.strength),
            })
            .collect()
    }
}

/// Something a group can attack from where it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetView {
    pub cell: Cell,
    /// Set for an outpost: it can also be attacked as a played operation.
    pub outpost: Option<u32>,
    /// Chance to win in percent, from the strength estimate.
    pub chance_low: u8,
    pub chance_high: u8,
    /// Commanded, this is a battle to hold the group's ground (M10), not to
    /// take the target.
    pub hold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupView {
    pub id: u32,
    pub units: Vec<RosterUnit>,
    pub cell: Cell,
    pub power: u32,
    pub moves: u32,
    pub sortie_cost: u32,
    pub moved: bool,
    pub fought: bool,
    pub at_base: bool,
    /// Where it can march today.
    pub reach: Vec<Cell>,
    pub targets: Vec<TargetView>,
}

/// A raider band someone can see. Its strength only with a radar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RaiderView {
    pub cell: Cell,
    pub strength: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debrief::{Outcome, Verdict};

    fn rifles(c: &Campaign) -> Vec<String> {
        c.roster.iter().map(|u| u.callsign.clone()).collect()
    }

    /// A free land cell next to the first outpost, from where it can be attacked.
    fn beside_first_outpost(c: &Campaign) -> (u32, Cell) {
        let o = &c.region.outposts[0];
        let cell = c
            .region
            .neighbours(o.cell)
            .find(|&n| c.region.is_land(n) && c.hostile_outpost_at(n).is_none())
            .expect("land next to the outpost");
        (o.id, cell)
    }

    #[test]
    fn the_map_starts_with_our_base_and_their_outposts() {
        for seed in 0..20 {
            let c = Campaign::new(seed);
            assert_eq!(c.owner.len(), c.region.terrain.len());
            assert_eq!(c.owner_at(c.region.base), Side::Player);
            for o in &c.region.outposts {
                assert_eq!(c.owner_at(o.cell), Side::Enemy, "seed {seed}");
            }
            for cell in c.region.cells() {
                if !c.region.is_land(cell) {
                    assert_eq!(c.owner_at(cell), Side::Neutral);
                }
            }
        }
    }

    #[test]
    fn groups_are_formed_from_idle_units_within_the_limits() {
        let mut c = Campaign::new(2);
        c.credits = 10_000;
        for _ in 0..4 {
            c.recruit(UnitClass::Rifle).unwrap();
        }
        let all = rifles(&c);
        assert_eq!(
            c.form_group(&all[..3]),
            Err(CampaignError::TooManyUnits { slots: 2 })
        );
        let a = c.form_group(&all[..2]).unwrap();
        assert_eq!(c.idle(), all[2..].to_vec());
        assert!(matches!(
            c.form_group(&all[1..3]),
            Err(CampaignError::UnknownUnit { .. })
        ));
        c.form_group(&all[2..4]).unwrap();
        assert_eq!(
            c.form_group(&all[4..5]),
            Err(CampaignError::TooManyGroups { max: 2 })
        );
        c.disband_group(a).unwrap();
        assert_eq!(c.idle().len(), 4);
        assert_eq!(c.disband_group(a), Err(CampaignError::UnknownGroup));
    }

    #[test]
    fn a_group_marches_at_its_slowest_pace_and_takes_the_ground() {
        let mut c = Campaign::new(5);
        let id = c.form_group(&rifles(&c)).unwrap();
        let g = c.group(id).unwrap().clone();
        assert_eq!(c.group_moves(&g), 2);
        let reach = c.reach(&g);
        assert!(!reach.is_empty());
        let far = c
            .region
            .cells()
            .find(|&x| c.region.is_land(x) && x.dist2(c.region.base) > 50)
            .unwrap();
        assert_eq!(c.move_group(id, far), Err(CampaignError::Unreachable));
        let to = *reach
            .iter()
            .max_by_key(|x| (x.dist2(c.region.base), x.y, x.x))
            .unwrap();
        c.move_group(id, to).unwrap();
        assert_eq!(c.owner_at(to), Side::Player);
        assert_eq!(c.group(id).unwrap().cell, to);
        assert_eq!(
            c.move_group(id, c.region.base),
            Err(CampaignError::AlreadyMoved)
        );
        c.end_day().unwrap();
        assert!(!c.group(id).unwrap().moved, "a new day, a new march");
    }

    #[test]
    fn nobody_marches_into_an_outpost() {
        let mut c = Campaign::new(5);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (_, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let g = c.group(id).unwrap().clone();
        for cell in c.reach(&g) {
            assert!(c.hostile_outpost_at(cell).is_none());
        }
    }

    #[test]
    fn an_auto_assault_captures_or_reinforces_and_is_deterministic() {
        let mut won_once = false;
        let mut lost_once = false;
        for battles in 0..40 {
            let mut c = Campaign::new(7);
            let id = c.form_group(&rifles(&c)).unwrap();
            let (outpost, beside) = beside_first_outpost(&c);
            c.groups[0].cell = beside;
            c.battles = battles;
            let target = c.region.outpost(outpost).unwrap().clone();
            let credits = c.credits;
            let twin = c.clone();
            let won = c.attack(id, target.cell).unwrap();
            let mut again = twin;
            assert_eq!(
                again.attack(id, target.cell),
                Ok(won),
                "same state, same battle"
            );
            let o = c.region.outpost(outpost).unwrap();
            let g = c.group(id).unwrap();
            assert!(g.fought);
            if won {
                won_once = true;
                assert!(o.captured);
                assert_eq!(g.cell, target.cell, "the group moves in");
                assert_eq!(
                    c.credits,
                    credits - 20 + target.reward * AUTO_REWARD_PCT / 100
                );
                assert!(
                    c.region
                        .cells()
                        .filter(|x| x.dist2(o.cell) <= 5)
                        .all(|x| c.owner_at(x) != Side::Enemy)
                );
            } else {
                lost_once = true;
                assert!(!o.captured);
                assert_eq!(o.strength, (target.strength + 1).min(5));
                assert_eq!(c.credits, credits - 20);
                assert!(g.cell.dist2(c.region.base) <= beside.dist2(c.region.base));
            }
            assert_eq!(c.attack(id, target.cell), Err(CampaignError::AlreadyFought));
        }
        assert!(won_once && lost_once, "no battle is certain");
    }

    #[test]
    fn attacks_need_a_neighbouring_target() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let far = c.region.outposts[3].cell;
        assert_eq!(c.attack(id, far), Err(CampaignError::NoTarget));
        let stronghold = c
            .region
            .outposts
            .iter()
            .find(|o| o.kind == OutpostKind::Stronghold)
            .unwrap()
            .cell;
        let beside = c
            .region
            .neighbours(stronghold)
            .find(|&n| c.region.is_land(n))
            .unwrap();
        c.groups[0].cell = beside;
        assert_eq!(
            c.attack(id, stronghold),
            Err(CampaignError::Locked {
                needed: STRONGHOLD_AFTER
            })
        );
    }

    #[test]
    fn the_odds_are_shown_as_a_range_until_there_is_a_radar() {
        let mut c = Campaign::new(7);
        c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let view = c.view();
        let t = &view.groups[0].targets[0];
        assert_eq!(t.outpost, Some(outpost));
        assert!(t.chance_low < t.chance_high);
        c.credits = 1_000;
        c.build(Facility::Radar).unwrap();
        let t = c.view().groups[0].targets[0].clone();
        assert_eq!(t.chance_low, t.chance_high);
    }

    #[test]
    fn dawn_brings_money_and_a_new_day() {
        let mut c = Campaign::new(3);
        let credits = c.credits;
        c.end_day().unwrap();
        assert_eq!(c.day, 2);
        assert_eq!(c.credits, credits + Difficulty::Normal.income());
        c.region.outposts[0].captured = true;
        assert_eq!(c.income(), Difficulty::Normal.income() + INCOME_PER_OUTPOST);
    }

    #[test]
    fn raiders_come_out_march_on_the_base_and_take_ground() {
        let mut c = Campaign::new(11);
        while c.raiders.is_empty() {
            c.end_day().unwrap();
            assert!(c.day < 10, "the militia stays home");
        }
        assert!(c.day > RAIDS_FROM_DAY);
        let r = c.raiders[0].clone();
        let from_base = bfs(&c.region, c.region.base, |x| c.region.is_land(x));
        let region = c.region.clone();
        let dist = |x: Cell| from_base[region.index(x)].map(|(d, _)| d);
        c.end_day().unwrap();
        let moved = c.raiders.iter().find(|x| x.id == r.id).unwrap();
        assert!(dist(moved.cell) < dist(r.cell), "closer to the base");
        assert_eq!(c.owner_at(moved.cell), Side::Enemy);
    }

    #[test]
    fn raiders_retake_an_unguarded_outpost() {
        let mut c = Campaign::new(11);
        let o = c.region.outposts[0].clone();
        c.capture(o.id);
        let next = c
            .region
            .neighbours(o.cell)
            .find(|&n| c.region.is_land(n) && c.hostile_outpost_at(n).is_none())
            .unwrap();
        c.raiders.push(Raider {
            id: 99,
            cell: next,
            strength: 6,
        });
        c.end_day().unwrap();
        let back = c.region.outpost(o.id).unwrap();
        assert!(!back.captured);
        assert_eq!(back.strength, 6);
        assert_eq!(c.owner_at(o.cell), Side::Enemy);
        assert!(matches!(
            c.log.iter().rev().nth(1),
            Some(LogEntry::Retaken { .. })
        ));
    }

    #[test]
    fn a_group_in_the_way_is_attacked() {
        let mut c = Campaign::new(11);
        let id = c.form_group(&rifles(&c)).unwrap();
        let base = c.region.base;
        let from_base = bfs(&c.region, base, |x| c.region.is_land(x));
        let start = c
            .region
            .cells()
            .find(|&x| {
                from_base[c.region.index(x)].is_some_and(|(d, _)| d == 4)
                    && c.hostile_outpost_at(x).is_none()
            })
            .unwrap();
        // The raider's first step on its way to the base: the group stands there.
        let seen = bfs(&c.region, start, |x| c.region.is_land(x));
        let step = path(&c.region, &seen, start, base)[0];
        c.groups[0].cell = step;
        c.raiders.push(Raider {
            id: 99,
            cell: start,
            strength: 1,
        });
        c.end_day().unwrap();
        assert!(c.log.iter().any(|e| matches!(
            e,
            LogEntry::Battle {
                kind: BattleKind::Ambush,
                group,
                ..
            } if *group == id
        )));
    }

    #[test]
    fn the_base_falls_when_its_defences_run_out() {
        let mut c = Campaign::start(4, Difficulty::Hard);
        let base = c.region.base;
        let mut rounds = 0;
        while !c.lost() {
            let next = c
                .region
                .neighbours(base)
                .find(|&n| c.region.is_land(n))
                .unwrap();
            c.raiders = vec![Raider {
                id: 1000 + rounds,
                cell: next,
                strength: 4,
            }];
            c.end_day().unwrap();
            rounds += 1;
            assert!(rounds < 200);
        }
        assert_eq!(c.base_hp, 0);
        assert!(matches!(c.log.last(), Some(LogEntry::Lost { .. })));
        assert_eq!(c.end_day(), Err(CampaignError::Over));
        assert_eq!(c.build(Facility::Radar), Err(CampaignError::Over));
        assert!(c.view().lost);
    }

    #[test]
    fn far_raiders_stay_hidden_and_their_strength_needs_a_radar() {
        let mut c = Campaign::new(6);
        let far = c.region.outposts[5].cell;
        let near = c
            .region
            .neighbours(c.region.base)
            .find(|&n| c.region.is_land(n))
            .unwrap();
        c.raiders = vec![
            Raider {
                id: 1,
                cell: far,
                strength: 3,
            },
            Raider {
                id: 2,
                cell: near,
                strength: 3,
            },
        ];
        let seen = c.view().raiders;
        assert_eq!(
            seen,
            vec![RaiderView {
                cell: near,
                strength: None
            }]
        );
        c.credits = 1_000;
        c.build(Facility::Radar).unwrap();
        assert_eq!(c.view().raiders[0].strength, Some(3));
    }

    #[test]
    fn a_played_operation_moves_the_group_in() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        assert_eq!(c.prepare_group(id, outpost), Err(CampaignError::NoTarget));
        c.groups[0].cell = beside;
        let op = c.prepare_group(id, outpost).unwrap();
        assert_eq!(op.group, Some(id));
        c.begin(&op);
        assert!(c.group(id).unwrap().fought);
        c.finish(&op, &Outcome::Success, Some(Verdict::Commendation), &[]);
        let cell = c.region.outpost(outpost).unwrap().cell;
        assert_eq!(c.group(id).unwrap().cell, cell);
        assert_eq!(c.owner_at(cell), Side::Player);
    }

    #[test]
    fn a_commanded_assault_is_a_take_battle_paid_when_it_starts() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let target = c.region.outpost(outpost).unwrap().clone();
        let credits = c.credits;
        let op = c.prepare_battle(id, target.cell).unwrap();
        assert_eq!(op.battle, Some(target.cell));
        let battle = op.mission.battle.as_ref().unwrap();
        assert_eq!(battle.goal, BattleGoal::Take);
        assert_eq!(
            op.mission.enemies.iter().map(|e| e.strength).sum::<u32>(),
            u32::from(target.strength) * FIGHTERS_PER_STRENGTH
        );
        assert_eq!(c.credits, credits, "nothing paid before the start");
        c.begin(&op);
        assert_eq!(c.credits, credits - op.sortie_cost);
        assert!(c.group(id).unwrap().fought);
        c.finish(&op, &Outcome::Success, Some(Verdict::Commendation), &[]);
        assert!(c.region.outpost(outpost).unwrap().captured);
        assert_eq!(c.group(id).unwrap().cell, target.cell);
        assert_eq!(c.credits, credits - op.sortie_cost + target.reward);
    }

    #[test]
    fn a_lost_commanded_battle_reinforces_and_falls_back() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let target = c.region.outpost(outpost).unwrap().clone();
        let op = c.prepare_battle(id, target.cell).unwrap();
        c.begin(&op);
        c.finish(
            &op,
            &Outcome::Failed {
                reason: crate::debrief::FailReason::Overrun,
            },
            None,
            &[],
        );
        let o = c.region.outpost(outpost).unwrap();
        assert!(!o.captured);
        assert_eq!(o.strength, (target.strength + 1).min(5));
        assert!(matches!(
            c.log.last(),
            Some(LogEntry::Battle { won: false, .. })
        ));
    }

    #[test]
    fn a_group_at_the_base_holds_it_against_a_raider_band() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let next = c
            .region
            .neighbours(c.region.base)
            .find(|&n| c.region.is_land(n))
            .unwrap();
        c.raiders.push(Raider {
            id: 50,
            cell: next,
            strength: 2,
        });
        let op = c.prepare_battle(id, next).unwrap();
        assert_eq!(op.mission.battle.as_ref().unwrap().goal, BattleGoal::Hold);
        c.begin(&op);
        c.finish(&op, &Outcome::Success, None, &[]);
        assert!(c.raider_at(next).is_none(), "the band is beaten");
    }

    #[test]
    fn auto_and_commanded_battles_share_the_seed() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (_, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let target = c.region.outposts[0].cell;
        let op = c.prepare_battle(id, target).unwrap();
        let (strength, _, _) = c.enemy_at(target).unwrap();
        let setup = c.battle_setup(
            BattleGoal::Take,
            c.group_units(&c.groups[0].clone()),
            strength,
            target,
        );
        assert_eq!(setup.seed, op.seed);
    }

    #[test]
    fn calling_a_battle_off_changes_nothing_but_the_groups_place() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let target = c.region.outpost(outpost).unwrap().clone();
        let op = c.prepare_battle(id, target.cell).unwrap();
        c.begin(&op);
        c.finish(&op, &Outcome::Aborted, None, &[]);
        let o = c.region.outpost(outpost).unwrap();
        assert_eq!(o.strength, target.strength, "not reinforced");
        assert!(!o.captured);
        assert!(matches!(c.log.last(), Some(LogEntry::CalledOff { .. })));
        assert!(
            !c.log.iter().any(|e| matches!(e, LogEntry::Battle { .. })),
            "no lost battle on the record"
        );
    }

    #[test]
    fn losses_stay_with_the_units_and_cut_the_groups_power() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&rifles(&c)).unwrap();
        let (outpost, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        let full = c.group_power(&c.groups[0]);
        let target = c.region.outpost(outpost).unwrap().cell;
        let op = c.prepare_battle(id, target).unwrap();
        c.begin(&op);
        c.finish(&op, &Outcome::Success, None, &[50, 80]);
        let strengths: Vec<u8> = c.roster.iter().map(|u| u.strength).collect();
        assert_eq!(strengths, vec![50, 80]);
        assert!(c.group_power(&c.groups[0]) < full);
        // The next battle starts with what is left.
        let squads =
            skirmish::generate(&c.battle_setup(BattleGoal::Take, c.roster.clone(), 1, target))
                .squads;
        assert_eq!(squads[0].strength_pct, 50);
    }

    #[test]
    fn a_unit_wiped_out_is_gone_and_an_empty_group_disbands() {
        let mut c = Campaign::new(7);
        let first = c.roster[0].callsign.clone();
        let id = c.form_group(std::slice::from_ref(&first)).unwrap();
        let units = c.roster.clone();
        c.apply_losses(&units, &[0, 60]);
        assert!(c.roster.iter().all(|u| u.callsign != first));
        assert!(c.group(id).is_none());
        assert!(
            c.log
                .iter()
                .any(|e| matches!(e, LogEntry::UnitLost { callsign, .. } if *callsign == first))
        );
        assert_eq!(c.roster[0].strength, 60);
    }

    #[test]
    fn units_heal_faster_at_the_base_and_with_a_hospital() {
        let mut c = Campaign::new(7);
        let id = c.form_group(&[c.roster[0].callsign.clone()]).unwrap();
        let (_, beside) = beside_first_outpost(&c);
        c.groups[0].cell = beside;
        c.raiders.clear();
        for u in &mut c.roster {
            u.strength = 50;
        }
        c.heal();
        assert_eq!(
            c.roster[0].strength as u32,
            50 + HEAL_IN_FIELD,
            "in the field"
        );
        assert_eq!(
            c.roster[1].strength as u32,
            50 + HEAL_AT_BASE,
            "at the base"
        );
        c.facilities.insert(Facility::FieldHospital, 1);
        c.heal();
        assert_eq!(
            c.roster[1].strength as u32,
            50 + 2 * HEAL_AT_BASE + HEAL_PER_HOSPITAL
        );
        for _ in 0..20 {
            c.heal();
        }
        assert!(c.roster.iter().all(|u| u.strength == 100));
        assert!(c.group(id).is_some());
    }

    #[test]
    fn difficulty_sets_money_and_defences() {
        let easy = Campaign::start(1, Difficulty::Easy);
        let hard = Campaign::start(1, Difficulty::Hard);
        assert!(easy.credits > hard.credits);
        assert!(easy.base_hp > hard.base_hp);
        assert_eq!(easy.region, hard.region, "same seed, same map");
    }

    /// A simple commander: everyone in one group, marching on the nearest
    /// open outpost and attacking it. Plays a whole campaign without panics,
    /// and twice the same way.
    #[test]
    fn a_whole_campaign_plays_out_the_same_way_twice() {
        fn play(seed: u64) -> Campaign {
            let mut c = Campaign::new(seed);
            let id = c.form_group(&rifles(&c)).unwrap();
            for _ in 0..80 {
                if c.over() {
                    break;
                }
                if c.group(id).is_none() {
                    break;
                }
                let view = c.view();
                let g = view.groups.iter().find(|g| g.id == id).unwrap().clone();
                if let Some(t) = g.targets.first() {
                    let _ = c.attack(id, t.cell);
                } else if let Some(o) = c
                    .region
                    .outposts
                    .iter()
                    .filter(|o| !o.captured && o.kind != OutpostKind::Stronghold)
                    .min_by_key(|o| o.cell.dist2(g.cell))
                {
                    let goal = o.cell;
                    if let Some(&to) = g.reach.iter().min_by_key(|x| (x.dist2(goal), x.y, x.x)) {
                        c.move_group(id, to).unwrap();
                    }
                }
                c.end_day().unwrap();
            }
            c
        }
        for seed in 0..6 {
            let a = play(seed);
            assert_eq!(a, play(seed));
            assert!(a.day > 1);
        }
    }
}

/// How a simple commander fares: `cargo test -p sim --lib front_balance -- --ignored --nocapture`.
#[cfg(test)]
mod balance {
    use super::*;

    fn commander(seed: u64, difficulty: Difficulty) -> Campaign {
        let mut c = Campaign::start(seed, difficulty);
        for _ in 0..120 {
            if c.over() {
                break;
            }
            // Spend: tanks once possible, else rifles; then form groups.
            if c.level(Facility::MotorPool) < 2 && c.credits >= 900 {
                let _ = c.build(Facility::MotorPool);
                let _ = c.build(Facility::MotorPool);
            }
            if c.level(Facility::CommandPost) < 3 && c.credits >= 700 {
                let _ = c.build(Facility::CommandPost);
            }
            let class = if c.level(Facility::MotorPool) >= 2 {
                UnitClass::Tank
            } else {
                UnitClass::Rifle
            };
            if c.credits >= class.cost() + 150
                && c.roster.len() < 12
                && (class == UnitClass::Tank || c.roster.len() < 6)
            {
                let _ = c.recruit(class);
            }
            let idle = c.idle();
            if idle.len() >= c.slots() || (idle.len() >= 2 && c.groups.is_empty()) {
                let n = c.slots().min(idle.len());
                let _ = c.form_group(&idle[..n]);
            }
            for g in c.view().groups {
                if let Some(t) = g.targets.iter().max_by_key(|t| t.chance_low) {
                    if t.chance_low + t.chance_high >= 90 || t.outpost.is_none() {
                        let _ = c.attack(g.id, t.cell);
                        continue;
                    }
                }
                let goal = c
                    .region
                    .outposts
                    .iter()
                    .filter(|o| !o.captured)
                    .filter(|o| {
                        o.kind != OutpostKind::Stronghold || c.captured() >= STRONGHOLD_AFTER
                    })
                    .min_by_key(|o| o.cell.dist2(g.cell))
                    .map(|o| o.cell);
                if let (Some(goal), true) = (goal, g.power >= 8) {
                    let seen = bfs(&c.region, goal, |x| c.region.is_land(x));
                    let d = |x: &Cell| seen[c.region.index(*x)].map_or(u32::MAX, |(d, _)| d);
                    if let Some(to) = g.reach.iter().min_by_key(|x| (d(x), x.y, x.x)) {
                        if d(to) < d(&g.cell) {
                            let _ = c.move_group(g.id, *to);
                        }
                    }
                }
            }
            let _ = c.end_day();
        }
        c
    }

    #[test]
    #[ignore]
    fn front_balance() {
        for d in Difficulty::ALL {
            let (mut won, mut lost, mut days, mut captured) = (0, 0, 0, 0);
            for seed in 0..30 {
                let c = commander(seed, d);
                won += usize::from(c.won());
                lost += usize::from(c.lost());
                days += c.day;
                captured += c.captured();
            }
            eprintln!(
                "{d:?}: won {won}/30, lost {lost}/30, avg day {}, avg captured {:.1}",
                days / 30,
                captured as f64 / 30.0
            );
        }
    }
}
