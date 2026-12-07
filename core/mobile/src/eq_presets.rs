// SPDX-License-Identifier: GPL-3.0-or-later

//! Persisted Equalizer presets (user-saved curves, Default curve, and per-track Auto-load curves),
//! providing full parity with Android's Winamp 2.x `PRESETS` (`Load` / `Save` / `Delete`) menu.

use std::path::{Path, PathBuf};

use alpaca_player::EQ_PRESETS;
use serde::{Deserialize, Serialize};

use crate::skin_host::EqPresetVm;

const FILE_NAME: &str = "eq_presets.json";

/// One user-saved or default 10-band EQ curve on Winamp's `0..=255` scale (`128` = 0 dB).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedEqPreset {
    /// Listener-chosen preset name.
    pub name: String,
    /// Preamp slider value (`0..=255`, `128` = 0 dB).
    pub preamp: i32,
    /// Ten EQ band values (`0..=255`, `128` = 0 dB).
    pub bands: [i32; 10],
}

/// One per-track auto-load EQ curve keyed by track location.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoEqPreset {
    /// Normalized track location key.
    pub key: String,
    /// Display name shown in Delete -> Auto-load preset.
    pub name: String,
    /// Preamp slider value (`0..=255`, `128` = 0 dB).
    pub preamp: i32,
    /// Ten EQ band values (`0..=255`, `128` = 0 dB).
    pub bands: [i32; 10],
}

/// Complete snapshot returned to shared UI when opening the Equalizer `PRESETS` menu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EqPresetMenuStateVm {
    /// Seventeen Winamp factory presets.
    pub factory: Vec<EqPresetVm>,
    /// Listener-saved named presets.
    pub user: Vec<SavedEqPreset>,
    /// Per-track auto-load presets.
    pub auto_presets: Vec<AutoEqPreset>,
    /// Whether a custom `Default` curve has been saved.
    pub has_default: bool,
    /// Current loaded track location key, if any.
    pub current_track_key: Option<String>,
    /// Current loaded track display name, if any.
    pub current_track_name: Option<String>,
    /// Whether the current track has a saved auto-load preset.
    pub has_current_auto: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DiskData {
    #[serde(default)]
    user_presets: Vec<SavedEqPreset>,
    #[serde(default)]
    default_preset: Option<SavedEqPreset>,
    #[serde(default)]
    auto_presets: Vec<AutoEqPreset>,
}

/// Persistent store for user, default, and per-track auto-load EQ presets (`eq_presets.json`).
pub(crate) struct EqPresetStore {
    path: PathBuf,
    data: DiskData,
}

impl EqPresetStore {
    /// Loads existing presets from `data_dir/eq_presets.json` or initializes an empty store.
    pub(crate) fn open(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE_NAME);
        let data = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<DiskData>(&s).ok())
            .unwrap_or_default();
        Self { path, data }
    }

    fn persist(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = std::fs::write(&self.path, json);
        }
    }

    /// Builds the serializable menu state for the currently loaded track `(key, display_name)`.
    pub(crate) fn menu_state(
        &self,
        current_track_key: Option<String>,
        current_track_name: Option<String>,
    ) -> EqPresetMenuStateVm {
        let factory = EQ_PRESETS
            .iter()
            .enumerate()
            .map(|(index, (name, _, _))| EqPresetVm {
                index,
                name: (*name).to_string(),
            })
            .collect();
        let has_current_auto = current_track_key
            .as_deref()
            .is_some_and(|k| self.auto_for(k).is_some());
        EqPresetMenuStateVm {
            factory,
            user: self.data.user_presets.clone(),
            auto_presets: self.data.auto_presets.clone(),
            has_default: self.data.default_preset.is_some(),
            current_track_key,
            current_track_name,
            has_current_auto,
        }
    }

    /// Saves or overwrites a named user preset.
    pub(crate) fn save_user(&mut self, name: &str, preamp: i32, bands: [i32; 10]) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let preset = SavedEqPreset {
            name: trimmed.to_string(),
            preamp: preamp.clamp(0, 255),
            bands: bands.map(|b| b.clamp(0, 255)),
        };
        if let Some(slot) = self
            .data
            .user_presets
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(trimmed))
        {
            *slot = preset;
        } else {
            self.data.user_presets.push(preset);
            self.data
                .user_presets
                .sort_by_key(|a| a.name.to_lowercase());
        }
        self.persist();
    }

    /// Deletes user presets matching any name in `names`.
    pub(crate) fn delete_users(&mut self, names: &[String]) {
        if names.is_empty() {
            return;
        }
        self.data
            .user_presets
            .retain(|p| !names.iter().any(|n| n.eq_ignore_ascii_case(&p.name)));
        self.persist();
    }

    /// Saves the custom `Default` curve.
    pub(crate) fn save_default(&mut self, preamp: i32, bands: [i32; 10]) {
        self.data.default_preset = Some(SavedEqPreset {
            name: "Default".to_string(),
            preamp: preamp.clamp(0, 255),
            bands: bands.map(|b| b.clamp(0, 255)),
        });
        self.persist();
    }

    /// Returns the saved `Default` curve, or Flat (`128`, `[128; 10]`) if none saved.
    pub(crate) fn default_curve(&self) -> (i32, [i32; 10]) {
        self.data
            .default_preset
            .as_ref()
            .map_or((128, [128; 10]), |p| (p.preamp, p.bands))
    }

    /// Saves or overwrites the per-track auto-load preset for `key`.
    pub(crate) fn save_auto(&mut self, key: &str, name: &str, preamp: i32, bands: [i32; 10]) {
        let key_trimmed = key.trim();
        let name_trimmed = name.trim();
        if key_trimmed.is_empty() || name_trimmed.is_empty() {
            return;
        }
        let entry = AutoEqPreset {
            key: key_trimmed.to_string(),
            name: name_trimmed.to_string(),
            preamp: preamp.clamp(0, 255),
            bands: bands.map(|b| b.clamp(0, 255)),
        };
        if let Some(slot) = self
            .data
            .auto_presets
            .iter_mut()
            .find(|p| p.key == key_trimmed)
        {
            *slot = entry;
        } else {
            self.data.auto_presets.push(entry);
            self.data
                .auto_presets
                .sort_by_key(|a| a.name.to_lowercase());
        }
        self.persist();
    }

    /// Deletes auto-load presets matching any track key in `keys`.
    pub(crate) fn delete_autos(&mut self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        self.data
            .auto_presets
            .retain(|p| !keys.iter().any(|k| k == &p.key));
        self.persist();
    }

    /// Looks up a user preset by name.
    pub(crate) fn user_by_name(&self, name: &str) -> Option<&SavedEqPreset> {
        self.data
            .user_presets
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Looks up a per-track auto-load preset by normalized track key.
    pub(crate) fn auto_for(&self, key: &str) -> Option<&AutoEqPreset> {
        self.data.auto_presets.iter().find(|p| p.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_deletes_user_default_and_auto_presets() {
        let dir = alpaca_scratch::folder("mobile-eq-presets");
        let bands = [180, 170, 160, 150, 140, 128, 118, 108, 120, 130];
        {
            let mut store = EqPresetStore::open(&dir);
            assert_eq!(store.default_curve(), (128, [128; 10]));

            store.save_user("Warm Synth", 136, bands);
            store.save_default(140, bands);
            store.save_auto("synth:sw-1", "Night Drive - Midnight Freeway", 142, bands);

            let vm = store.menu_state(
                Some("synth:sw-1".into()),
                Some("Night Drive - Midnight Freeway".into()),
            );
            assert_eq!(vm.factory.len(), 17);
            assert_eq!(vm.user.len(), 1);
            assert!(vm.has_default);
            assert!(vm.has_current_auto);
        }

        // Persists across restarts
        let mut reopened = EqPresetStore::open(&dir);
        assert_eq!(reopened.default_curve(), (140, bands));
        assert!(reopened.user_by_name("warm synth").is_some());
        assert!(reopened.auto_for("synth:sw-1").is_some());

        reopened.delete_users(&["Warm Synth".into()]);
        reopened.delete_autos(&["synth:sw-1".into()]);
        let vm = reopened.menu_state(Some("synth:sw-1".into()), None);
        assert!(vm.user.is_empty());
        assert!(vm.auto_presets.is_empty());
        assert!(!vm.has_current_auto);
    }
}
