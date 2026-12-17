//! Settings and progress (M6), kept in one JSON file in the app's data folder.
//! No save games for missions: a mission always starts from the briefing.
//! The campaign (M8) is kept between operations. A campaign saved by an
//! older version is dropped (it starts over), the settings stay.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use sim::{CAMPAIGN_VERSION, Campaign, Verdict};

/// File name inside the app data folder.
pub const FILE: &str = "save.json";

/// What the player set in the settings menu. Missing fields (an older file)
/// take their default (`#[serde(default)]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sound: bool,
    /// 0 to 100.
    pub volume: u8,
    /// Short "what to do here" lines on the screens before the mission.
    pub hints: bool,
    /// Game speed a mission starts with (1, 2 or 4).
    pub start_speed: u8,
    pub fullscreen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound: true,
            volume: 70,
            hints: true,
            start_speed: 1,
            fullscreen: true,
        }
    }
}

impl Settings {
    /// Keeps values in range, whatever the file or the UI says.
    pub fn clamped(mut self, speeds: &[u8]) -> Self {
        self.volume = self.volume.min(100);
        if !speeds.contains(&self.start_speed) {
            self.start_speed = 1;
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MissionRecord {
    /// Missions started (from the briefing).
    pub attempts: u32,
    pub best: Option<Verdict>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub intro_seen: bool,
    pub training_done: bool,
    /// By mission id.
    pub missions: BTreeMap<String, MissionRecord>,
}

impl Progress {
    pub fn started(&mut self, mission: &str) {
        self.missions
            .entry(mission.to_owned())
            .or_default()
            .attempts += 1;
    }

    /// A mission ended with this verdict. Keeps the best one.
    pub fn finished(&mut self, mission: &str, verdict: Verdict, training: bool) {
        let record = self.missions.entry(mission.to_owned()).or_default();
        record.best = record.best.max(Some(verdict));
        if training {
            self.training_done = true;
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveFile {
    pub settings: Settings,
    pub progress: Progress,
    /// The running campaign (M8), if one was started.
    #[serde(deserialize_with = "current_campaign")]
    pub campaign: Option<Campaign>,
}

/// Reads the saved campaign, or nothing if it is from an older version or
/// broken: then only the campaign starts over, not the whole save file.
fn current_campaign<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Campaign>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Campaign>(value)
        .ok()
        .filter(|c| c.version == CAMPAIGN_VERSION))
}

/// The save file and where it lives. `path` is `None` when there is no data
/// folder: then nothing is written and the game still runs.
#[derive(Debug, Clone)]
pub struct Store {
    pub path: Option<PathBuf>,
    pub data: SaveFile,
}

impl Store {
    /// Reads the file in `dir`. A missing, broken or foreign file gives the
    /// defaults: no error in the player's face.
    pub fn load(dir: Option<&Path>, speeds: &[u8]) -> Self {
        let path = dir.map(|d| d.join(FILE));
        let mut data: SaveFile = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        data.settings = data.settings.clamped(speeds);
        Self { path, data }
    }

    /// Writes the file, creating the folder if needed.
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let json = serde_json::to_string_pretty(&self.data).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEEDS: [u8; 3] = [1, 2, 4];

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fog-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_gives_defaults_and_save_creates_it() {
        let dir = temp_dir("missing");
        let mut store = Store::load(Some(&dir), &SPEEDS);
        assert_eq!(store.data, SaveFile::default());
        store.data.progress.intro_seen = true;
        store.data.settings.volume = 30;
        store.save().unwrap();
        let again = Store::load(Some(&dir), &SPEEDS);
        assert_eq!(again.data, store.data);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_or_old_files_never_stop_the_game() {
        let dir = temp_dir("broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "{ not json").unwrap();
        assert_eq!(Store::load(Some(&dir), &SPEEDS).data, SaveFile::default());
        // An older file without some fields, and values out of range.
        std::fs::write(
            dir.join(FILE),
            r#"{"settings":{"volume":250,"start_speed":3},"progress":{"intro_seen":true}}"#,
        )
        .unwrap();
        let data = Store::load(Some(&dir), &SPEEDS).data;
        assert_eq!(data.settings.volume, 100);
        assert_eq!(data.settings.start_speed, 1);
        assert!(data.settings.sound, "missing field takes its default");
        assert!(data.progress.intro_seen);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_campaign_starts_over_but_the_settings_stay() {
        let json = r#"{"settings":{"sound":false},"campaign":{"seed":1,"day":3}}"#;
        let data: SaveFile = serde_json::from_str(json).unwrap();
        assert!(data.campaign.is_none());
        assert!(!data.settings.sound);
        let current = SaveFile {
            campaign: Some(Campaign::new(4)),
            ..SaveFile::default()
        };
        let back: SaveFile =
            serde_json::from_str(&serde_json::to_string(&current).unwrap()).unwrap();
        assert_eq!(back, current);
    }

    #[test]
    fn no_data_folder_means_nothing_is_written() {
        let store = Store::load(None, &SPEEDS);
        assert_eq!(store.save(), Ok(()));
    }

    #[test]
    fn progress_counts_attempts_and_keeps_the_best_verdict() {
        let mut p = Progress::default();
        p.started("nightlight");
        p.finished("nightlight", Verdict::Satisfactory, false);
        p.started("nightlight");
        p.finished("nightlight", Verdict::Inquiry, false);
        let record = &p.missions["nightlight"];
        assert_eq!(record.attempts, 2);
        assert_eq!(record.best, Some(Verdict::Satisfactory));
        assert!(!p.training_done);
        p.finished("training", Verdict::UnderReview, true);
        assert!(p.training_done);
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains(r#""best":"satisfactory""#));
    }
}
