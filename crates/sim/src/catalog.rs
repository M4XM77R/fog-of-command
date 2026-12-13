//! What the base can build and recruit (M8): unit classes and facilities with
//! their prices and numbers. The campaign and the operation generator read
//! everything from here, so balancing happens in one place.

use serde::{Deserialize, Serialize};

/// A kind of unit the player can recruit. In an operation each one is a squad
/// with its own speed, sight and noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitClass {
    /// Infantry on foot: the all-rounder.
    Rifle,
    /// Small, quiet, sees far. Weak in a takedown.
    Recon,
    /// Fast on wheels, but heard from afar.
    ArmouredCar,
    /// Slow-ish, very loud, wins almost every takedown.
    Tank,
    /// Infantry flown in by helicopter: starts close to the target.
    AirAssault,
    /// Comes in from the water: starts at a landing spot (coastal targets only).
    Boat,
}

/// Facilities of the base. Each has levels; level 0 means not built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Facility {
    /// How many units go out on one operation.
    CommandPost,
    /// Rifle squads; level 2 trains recon teams.
    Barracks,
    /// Armoured cars; level 2 keeps tanks.
    MotorPool,
    /// Air assault teams.
    Helipad,
    /// Boat teams.
    Harbour,
    /// A recon aircraft (the drone "Hawk") on every operation; level 2 sees further.
    Airstrip,
    /// More recon points, a clearer radio, and exact threat estimates.
    Radar,
    /// Squads take less stress.
    FieldHospital,
}

/// Numbers of one unit class as a squad in an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UnitStats {
    pub speed_mm_per_s: i64,
    pub jitter_mm_per_s: i64,
    pub spot_range_m: i64,
    /// Stress taken, in percent (lower: more experienced).
    pub stress_factor_pct: u32,
    /// How easy to notice, in percent of the enemy's detection range.
    pub signature_pct: u32,
    pub subdue_bonus_pct: i64,
}

impl UnitClass {
    pub const ALL: [UnitClass; 6] = [
        UnitClass::Rifle,
        UnitClass::Recon,
        UnitClass::ArmouredCar,
        UnitClass::Tank,
        UnitClass::AirAssault,
        UnitClass::Boat,
    ];

    pub fn stats(self) -> UnitStats {
        let s = |speed, spot, stress, signature, bonus| UnitStats {
            speed_mm_per_s: speed,
            jitter_mm_per_s: speed / 5,
            spot_range_m: spot,
            stress_factor_pct: stress,
            signature_pct: signature,
            subdue_bonus_pct: bonus,
        };
        match self {
            UnitClass::Rifle => s(1400, 50, 100, 100, 0),
            UnitClass::Recon => s(1500, 85, 85, 60, -10),
            UnitClass::ArmouredCar => s(3500, 60, 70, 220, 20),
            UnitClass::Tank => s(2200, 70, 50, 350, 40),
            UnitClass::AirAssault => s(1500, 55, 80, 110, 10),
            UnitClass::Boat => s(1400, 55, 90, 90, 0),
        }
    }

    /// Price to recruit one.
    pub fn cost(self) -> u32 {
        match self {
            UnitClass::Rifle => 120,
            UnitClass::Recon => 180,
            UnitClass::ArmouredCar => 260,
            UnitClass::Tank => 450,
            UnitClass::AirAssault => 340,
            UnitClass::Boat => 220,
        }
    }

    /// Fuel and ammunition for one operation.
    pub fn sortie_cost(self) -> u32 {
        match self {
            UnitClass::Rifle => 10,
            UnitClass::Recon => 15,
            UnitClass::ArmouredCar => 40,
            UnitClass::Tank => 70,
            UnitClass::AirAssault => 60,
            UnitClass::Boat => 30,
        }
    }

    /// Fighting power in an auto-resolved battle on the front map (M9).
    pub fn power(self) -> u32 {
        match self {
            UnitClass::Rifle => 4,
            UnitClass::Recon => 3,
            UnitClass::ArmouredCar => 6,
            UnitClass::Tank => 10,
            UnitClass::AirAssault => 6,
            UnitClass::Boat => 4,
        }
    }

    /// Cells per day on the front map. A group moves at its slowest unit's pace.
    pub fn moves(self) -> u32 {
        match self {
            UnitClass::Rifle | UnitClass::Boat | UnitClass::Tank => 2,
            UnitClass::Recon | UnitClass::ArmouredCar => 3,
            UnitClass::AirAssault => 4,
        }
    }

    /// The facility and level that unlock it.
    pub fn requires(self) -> (Facility, u8) {
        match self {
            UnitClass::Rifle => (Facility::Barracks, 1),
            UnitClass::Recon => (Facility::Barracks, 2),
            UnitClass::ArmouredCar => (Facility::MotorPool, 1),
            UnitClass::Tank => (Facility::MotorPool, 2),
            UnitClass::AirAssault => (Facility::Helipad, 1),
            UnitClass::Boat => (Facility::Harbour, 1),
        }
    }

    /// Callsigns handed out in this order; after that `<name>-2`, `<name>-3`, ...
    /// "Hawk" (the drone) and "Owl" (the post) are taken.
    pub fn callsigns(self) -> &'static [&'static str] {
        match self {
            UnitClass::Rifle => &["Eagle", "Viper", "Fox", "Lynx", "Badger", "Heron"],
            UnitClass::Recon => &["Shade", "Wren", "Ghost"],
            UnitClass::ArmouredCar => &["Rhino", "Bison", "Boar"],
            UnitClass::Tank => &["Anvil", "Hammer"],
            UnitClass::AirAssault => &["Raven", "Kite", "Falcon"],
            UnitClass::Boat => &["Pike", "Marlin", "Otter"],
        }
    }
}

impl Facility {
    pub const ALL: [Facility; 8] = [
        Facility::CommandPost,
        Facility::Barracks,
        Facility::MotorPool,
        Facility::Helipad,
        Facility::Harbour,
        Facility::Airstrip,
        Facility::Radar,
        Facility::FieldHospital,
    ];

    pub fn max_level(self) -> u8 {
        match self {
            Facility::CommandPost => 3,
            Facility::Barracks | Facility::MotorPool | Facility::Airstrip | Facility::Radar => 2,
            Facility::Helipad | Facility::Harbour | Facility::FieldHospital => 1,
        }
    }

    /// Price to reach `level` (1 = build). `None` beyond the last level.
    pub fn cost(self, level: u8) -> Option<u32> {
        if level == 0 || level > self.max_level() {
            return None;
        }
        Some(match (self, level) {
            (Facility::CommandPost, 1) => 0,
            (Facility::CommandPost, 2) => 300,
            (Facility::CommandPost, _) => 600,
            (Facility::Barracks, 1) => 0,
            (Facility::Barracks, _) => 250,
            (Facility::MotorPool, 1) => 350,
            (Facility::MotorPool, _) => 300,
            (Facility::Helipad, _) => 400,
            (Facility::Harbour, _) => 280,
            (Facility::Airstrip, 1) => 450,
            (Facility::Airstrip, _) => 350,
            (Facility::Radar, 1) => 300,
            (Facility::Radar, _) => 350,
            (Facility::FieldHospital, _) => 250,
        })
    }

    /// Units that may go out on one operation, by command post level.
    pub fn deploy_slots(command_post: u8) -> usize {
        usize::from(command_post.clamp(1, 3)) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_is_unlocked_by_an_existing_level() {
        for class in UnitClass::ALL {
            let (facility, level) = class.requires();
            assert!(facility.cost(level).is_some(), "{class:?}");
            assert!(!class.callsigns().is_empty());
        }
    }

    #[test]
    fn callsigns_are_unique_and_leave_drone_and_post_alone() {
        let mut all: Vec<&str> = UnitClass::ALL
            .iter()
            .flat_map(|c| c.callsigns().iter().copied())
            .collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
        assert!(!all.contains(&"Hawk") && !all.contains(&"Owl"));
    }

    #[test]
    fn levels_have_prices_up_to_the_maximum() {
        for f in Facility::ALL {
            assert_eq!(f.cost(0), None);
            for level in 1..=f.max_level() {
                assert!(f.cost(level).is_some(), "{f:?} {level}");
            }
            assert_eq!(f.cost(f.max_level() + 1), None);
        }
        assert_eq!(Facility::deploy_slots(1), 2);
        assert_eq!(Facility::deploy_slots(3), 4);
    }

    #[test]
    fn loud_units_are_strong_and_quiet_ones_are_weak() {
        let tank = UnitClass::Tank.stats();
        let recon = UnitClass::Recon.stats();
        assert!(tank.signature_pct > recon.signature_pct);
        assert!(tank.subdue_bonus_pct > recon.subdue_bonus_pct);
        assert!(recon.spot_range_m > UnitClass::Rifle.stats().spot_range_m);
    }
}
