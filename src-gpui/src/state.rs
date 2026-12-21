use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::autostart;
use crate::backup::{
    current_utc_iso8601, BackupImportSummary, CustomPeqBackup, UserBackup, BACKUP_SCHEMA_VERSION,
};
use crate::error::HidError;
use crate::game_detector::{
    default_game_rules, get_foreground_exe_name, list_running_exe_names,
    load_game_mode_config_from, save_game_mode_config_to, GameModeConfig, GameModeStatusDto,
    GamePresetTarget, GameWatcherState,
};
use crate::hid::{DeviceStatusDto, HidDeviceDto, HidManager, InputReportEventPayload};
use crate::i18n::{detect_system_language, Language};
use crate::icon::{
    load_saved_icon_from, render_default_moondrop_icon, reset_saved_icon_in, save_icon_to,
    RgbaImage,
};
use crate::paths::app_data_dir;
use crate::peq::{PeqBand, RAYS_PEQ_INDEX};
use crate::saved_presets::{
    find_official_game_preset, load_saved_presets_from, official_game_presets,
    save_saved_presets_to, SavedPreset, SavedPresetsStore,
};

/// Static catalog entry describing a MOONDROP hardware EQ preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetMeta {
    pub index: u8,
    pub title: &'static str,
    pub short_name: &'static str,
    pub subtitle: &'static str,
    pub accent_hex: u32,
}

/// Ordered preset catalog matching the tray quick-switch UI (`0, 3, 4, 1, 2`).
pub const PRESETS: &[PresetMeta] = &[
    PresetMeta {
        index: 0,
        title: "Default Tuning",
        short_name: "Default",
        subtitle: "MOONDROP Reference",
        accent_hex: 0xe67e22,
    },
    PresetMeta {
        index: 3,
        title: "FPS Footsteps I",
        short_name: "FPS 1",
        subtitle: "CS2 / Valorant / R6",
        accent_hex: 0xff6b6b,
    },
    PresetMeta {
        index: 4,
        title: "FPS Tactical II",
        short_name: "FPS 2",
        subtitle: "Apex / Overwatch / CoD",
        accent_hex: 0xfeca57,
    },
    PresetMeta {
        index: 1,
        title: "Music & Rhythm",
        short_name: "Music",
        subtitle: "osu! / Rhythm Game",
        accent_hex: 0x48dbfb,
    },
    PresetMeta {
        index: 2,
        title: "Triple-A Cinema",
        short_name: "3A Cinema",
        subtitle: "Cyberpunk / Elden Ring / Wukong",
        accent_hex: 0xa29bfe,
    },
];

/// Returns the short display label for a hardware EQ preset index.
pub fn preset_short_name(index: u8) -> &'static str {
    match index {
        0 => "Default",
        1 => "Music",
        2 => "3A Cinema",
        3 => "FPS 1",
        4 => "FPS 2",
        7 => "Custom PEQ",
        _ => "Custom",
    }
}

/// Thread-safe backend shared between the GPUI main window, tray popover, and game detector worker.
pub struct AppBackend {
    hid: Mutex<HidManager>,
    game: Mutex<GameWatcherState>,
    saved_presets: Mutex<SavedPresetsStore>,
    lightweight_mode: AtomicBool,
    data_dir: Option<PathBuf>,
}

impl AppBackend {
    /// Creates an `AppBackend` backed by the default `%APPDATA%\com.moondroplab.hub\` data directory.
    pub fn new(lightweight_mode: bool) -> Result<Self, HidError> {
        let hid = HidManager::new()?;
        let backend = Self::new_with_data_dir(hid, app_data_dir());
        backend.set_lightweight_mode(lightweight_mode);
        Ok(backend)
    }

    /// Creates an `AppBackend` using an explicit data directory (pass a temp dir in tests).
    pub fn new_with_data_dir(hid: HidManager, data_dir: Option<PathBuf>) -> Self {
        let config = data_dir
            .as_deref()
            .map(load_game_mode_config_from)
            .unwrap_or_default();
        let saved_store = data_dir
            .as_deref()
            .map(load_saved_presets_from)
            .unwrap_or_default();
        Self {
            hid: Mutex::new(hid),
            game: Mutex::new(GameWatcherState::new(config)),
            saved_presets: Mutex::new(saved_store),
            lightweight_mode: AtomicBool::new(false),
            data_dir,
        }
    }

    fn persist_game_config(&self, config: &GameModeConfig) {
        if let Some(dir) = self.data_dir.as_deref() {
            let _ = save_game_mode_config_to(dir, config);
        }
    }

    fn persist_saved_presets(&self, store: &SavedPresetsStore) {
        if let Some(dir) = self.data_dir.as_deref() {
            let _ = save_saved_presets_to(dir, store);
        }
    }

    // --- USB-HID device operations ---

    pub fn get_status(&self) -> Result<DeviceStatusDto, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.get_status()
    }

    pub fn set_eq_preset(&self, preset_index: u8) -> Result<DeviceStatusDto, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.set_eq_preset(preset_index)
    }

    pub fn set_global_gain(&self, gain_db: f32) -> Result<DeviceStatusDto, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.set_global_gain(gain_db)
    }

    pub fn read_pre_gain(&self) -> Result<f32, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.read_pre_gain()
    }

    pub fn set_pre_gain(&self, pre_gain_db: f32) -> Result<f32, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.set_pre_gain(pre_gain_db)
    }

    pub fn read_peq_bands(&self) -> Result<Vec<PeqBand>, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.read_peq_bands()
    }

    pub fn write_peq_bands(&self, bands: &[PeqBand], save_flash: bool) -> Result<(), HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.write_peq_bands(bands, save_flash)?;
        drop(mgr);
        // Manual PEQ edits overwrite Slot 7 so any previously tracked saved preset is cleared.
        if save_flash {
            if let Ok(mut store) = self.saved_presets.lock() {
                if store.active_saved_id.take().is_some() {
                    self.persist_saved_presets(&store);
                }
            }
        }
        Ok(())
    }

    pub fn write_peq_bands_auto_pre_gain(
        &self,
        bands: &[PeqBand],
        save_flash: bool,
    ) -> Result<f32, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        let applied_pre = mgr.write_peq_bands_with_auto_pre_gain(bands, save_flash)?;
        drop(mgr);
        if save_flash {
            if let Ok(mut store) = self.saved_presets.lock() {
                if store.active_saved_id.take().is_some() {
                    self.persist_saved_presets(&store);
                }
            }
        }
        Ok(applied_pre)
    }

    /// Writes 8 PEQ bands + explicit `pre_gain_db` to live DSP RAM without saving to flash
    /// (for instant Custom EQ A/B Quick Compare auditioning).
    pub fn write_peq_preview(&self, bands: &[PeqBand], pre_gain_db: f32) -> Result<f32, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.write_peq_preview(bands, pre_gain_db)
    }

    // --- User Settings / Custom EQ / Favourites JSON Backup ---

    /// Builds a complete versioned JSON backup of user settings, Custom EQ, favourites,
    /// saved presets, and Auto Game Mode mappings.
    pub fn export_user_backup(&self, custom_peq: Option<CustomPeqBackup>) -> UserBackup {
        let (favourites, saved_presets) = self
            .saved_presets
            .lock()
            .map(|s| (s.favorites.clone(), s.presets.clone()))
            .unwrap_or_default();
        let (game_mappings, game_mode_enabled, game_mode_revert_on_exit, game_mode_default_preset) =
            self.game
                .lock()
                .map(|w| {
                    (
                        w.config.rules.clone(),
                        Some(w.config.enabled),
                        Some(w.config.revert_on_exit),
                        Some(w.config.default_preset_index),
                    )
                })
                .unwrap_or_else(|_| (Vec::new(), None, None, None));

        UserBackup {
            schema_version: BACKUP_SCHEMA_VERSION,
            exported_at: current_utc_iso8601(),
            custom_peq,
            favourites,
            saved_presets,
            game_mappings,
            game_mode_enabled,
            game_mode_revert_on_exit,
            game_mode_default_preset_index: game_mode_default_preset,
        }
    }

    /// Applies a validated `UserBackup` cleanly to saved presets, favourites, and Auto Game Mode
    /// rules, persisting all updates to `%APPDATA%\com.moondroplab.hub\`.
    pub fn import_user_backup(&self, backup: &UserBackup) -> Result<BackupImportSummary, HidError> {
        // 1. Merge saved presets & favourites (preserving order from backup, keeping any existing
        //    entries not overwritten by ID so users never lose data unexpectedly).
        let (saved_presets_count, favourites_count) = {
            let mut store = self
                .saved_presets
                .lock()
                .map_err(|_| HidError::StateLockPoisoned)?;
            for preset in backup.saved_presets.iter().rev() {
                store.upsert(preset.clone());
            }
            for fav in backup.favourites.iter().rev() {
                store.add_favorite(fav);
            }
            self.persist_saved_presets(&store);
            (backup.saved_presets.len(), backup.favourites.len())
        };

        // 2. Merge Auto Game Mode mappings & preferences
        let game_mappings_count = {
            let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
            if let Some(enabled) = backup.game_mode_enabled {
                watcher.config.enabled = enabled;
            }
            if let Some(revert) = backup.game_mode_revert_on_exit {
                watcher.config.revert_on_exit = revert;
            }
            if let Some(def_preset) = backup.game_mode_default_preset_index {
                watcher.config.default_preset_index = def_preset;
            }
            for rule in &backup.game_mappings {
                watcher.upsert_rule_with_saved(
                    &rule.exe_name,
                    &rule.display_name,
                    rule.preset_index,
                    rule.saved_preset_id.clone(),
                    rule.enabled,
                );
            }
            self.persist_game_config(&watcher.config);
            backup.game_mappings.len()
        };

        let restored_peq = backup
            .custom_peq
            .as_ref()
            .map(CustomPeqBackup::to_sanitized_array);

        Ok(BackupImportSummary {
            favourites_count,
            saved_presets_count,
            game_mappings_count,
            restored_peq,
        })
    }

    // --- Offline Saved & Official MOONDROP Game Presets ---

    pub fn official_presets(&self) -> Vec<SavedPreset> {
        official_game_presets()
    }

    pub fn saved_presets(&self) -> Vec<SavedPreset> {
        self.saved_presets
            .lock()
            .map(|s| s.presets.clone())
            .unwrap_or_default()
    }

    pub fn favorites(&self) -> Vec<String> {
        self.saved_presets
            .lock()
            .map(|s| s.favorites.clone())
            .unwrap_or_default()
    }

    pub fn toggle_favorite(&self, key: &str) -> Result<(Vec<String>, bool), HidError> {
        let mut store = self
            .saved_presets
            .lock()
            .map_err(|_| HidError::StateLockPoisoned)?;
        let is_fav = store.toggle_favorite(key);
        self.persist_saved_presets(&store);
        Ok((store.favorites.clone(), is_fav))
    }

    pub fn save_preset_and_favorite(
        &self,
        preset: SavedPreset,
    ) -> Result<(Vec<SavedPreset>, Vec<String>), HidError> {
        let id = preset.id.trim().to_string();
        let mut store = self
            .saved_presets
            .lock()
            .map_err(|_| HidError::StateLockPoisoned)?;
        store.upsert(preset);
        store.add_favorite(&id);
        self.persist_saved_presets(&store);
        Ok((store.presets.clone(), store.favorites.clone()))
    }

    pub fn active_saved_preset_id(&self) -> Option<String> {
        self.saved_presets
            .lock()
            .ok()
            .and_then(|s| s.active_saved_id.clone())
    }

    pub fn is_sidebar_collapsed(&self) -> bool {
        self.saved_presets
            .lock()
            .map(|s| s.sidebar_collapsed)
            .unwrap_or(false)
    }

    pub fn set_sidebar_collapsed(&self, collapsed: bool) -> bool {
        if let Ok(mut store) = self.saved_presets.lock() {
            if store.sidebar_collapsed != collapsed {
                store.sidebar_collapsed = collapsed;
                self.persist_saved_presets(&store);
            }
            return store.sidebar_collapsed;
        }
        collapsed
    }

    pub fn language(&self) -> Language {
        self.saved_presets
            .lock()
            .ok()
            .and_then(|s| s.language)
            .unwrap_or_else(detect_system_language)
    }

    pub fn set_language(&self, lang: Language) -> Language {
        if let Ok(mut store) = self.saved_presets.lock() {
            if store.language != Some(lang) {
                store.language = Some(lang);
                self.persist_saved_presets(&store);
            }
            return lang;
        }
        lang
    }

    pub fn save_preset(&self, preset: SavedPreset) -> Result<Vec<SavedPreset>, HidError> {
        let mut store = self
            .saved_presets
            .lock()
            .map_err(|_| HidError::StateLockPoisoned)?;
        store.upsert(preset);
        self.persist_saved_presets(&store);
        Ok(store.presets.clone())
    }

    pub fn remove_saved_preset(&self, id: &str) -> Result<Vec<SavedPreset>, HidError> {
        let presets = {
            let mut store = self
                .saved_presets
                .lock()
                .map_err(|_| HidError::StateLockPoisoned)?;
            store.remove(id);
            self.persist_saved_presets(&store);
            store.presets.clone()
        };

        if let Ok(mut watcher) = self.game.lock() {
            if watcher.clear_saved_preset_references(id) {
                self.persist_game_config(&watcher.config);
            }
        }

        Ok(presets)
    }

    /// Flashes an offline saved or bundled Official MOONDROP preset's 8 PEQ bands to hardware
    /// `Slot 7` with automatic anti-clipping Pre-Gain and activates it.
    pub fn apply_saved_preset(
        &self,
        id: &str,
    ) -> Result<(DeviceStatusDto, Vec<PeqBand>), HidError> {
        let bands = {
            let store = self
                .saved_presets
                .lock()
                .map_err(|_| HidError::StateLockPoisoned)?;
            store
                .find(id)
                .map(|p| p.bands.clone())
                .or_else(|| find_official_game_preset(id).map(|p| p.bands))
                .ok_or_else(|| {
                    HidError::Io(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("Saved preset not found: {id}"),
                    ))
                })?
        };

        let status = {
            let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
            mgr.write_peq_bands_with_auto_pre_gain(&bands, true)?;
            mgr.get_status()?
        };

        if let Ok(mut store) = self.saved_presets.lock() {
            store.active_saved_id = Some(id.to_string());
            self.persist_saved_presets(&store);
        }

        Ok((status, bands))
    }

    // --- WebHID bridge operations ---

    pub fn hid_list_devices(&self) -> Result<Vec<HidDeviceDto>, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.list_devices()
    }

    pub fn hid_open_device(&self, device_key: &str) -> Result<HidDeviceDto, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.open_device_by_key(device_key)
    }

    pub fn hid_close_device(&self, device_key: &str) -> Result<(), HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.close_device_by_key(device_key)
    }

    pub fn hid_send_report(
        &self,
        device_key: &str,
        report_id: u8,
        data: &[u8],
    ) -> Result<Option<InputReportEventPayload>, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.send_report_with_reply(device_key, report_id, data)
    }

    pub fn hid_send_feature_report(
        &self,
        device_key: &str,
        report_id: u8,
        data: &[u8],
    ) -> Result<(), HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.send_feature_report(device_key, report_id, data)
    }

    pub fn hid_receive_feature_report(
        &self,
        device_key: &str,
        report_id: u8,
    ) -> Result<Vec<u8>, HidError> {
        let mut mgr = self.hid.lock().map_err(|_| HidError::StateLockPoisoned)?;
        mgr.receive_feature_report(device_key, report_id)
    }

    pub fn hid_poll_unsolicited(&self) -> Vec<InputReportEventPayload> {
        let Ok(mut mgr) = self.hid.lock() else {
            return Vec::new();
        };
        mgr.poll_unsolicited_input_reports()
    }

    // --- Auto Game Mode ---

    pub fn game_mode_status(&self) -> Result<GameModeStatusDto, HidError> {
        let watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        Ok(watcher.to_status_dto())
    }

    pub fn set_game_mode_enabled(&self, enabled: bool) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.config.enabled = enabled;
        if !enabled {
            watcher.detected_exe = None;
            watcher.detected_game_name = None;
            watcher.active_rule_preset = None;
            watcher.active_rule_saved_preset_id = None;
            watcher.last_applied_target = None;
        }
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn set_game_mode_revert_on_exit(
        &self,
        revert_on_exit: bool,
    ) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.config.revert_on_exit = revert_on_exit;
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn set_game_mode_default_preset(
        &self,
        preset_index: u8,
    ) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.config.default_preset_index = preset_index;
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn upsert_game_rule(
        &self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        enabled: bool,
    ) -> Result<GameModeStatusDto, HidError> {
        self.upsert_game_rule_with_saved(exe_name, display_name, preset_index, None, enabled)
    }

    pub fn upsert_game_rule_with_saved(
        &self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        saved_preset_id: Option<String>,
        enabled: bool,
    ) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.upsert_rule_with_saved(
            exe_name,
            display_name,
            preset_index,
            saved_preset_id,
            enabled,
        );
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn remove_game_rule(&self, exe_name: &str) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.remove_rule(exe_name);
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn reset_game_rules(&self) -> Result<GameModeStatusDto, HidError> {
        let mut watcher = self.game.lock().map_err(|_| HidError::StateLockPoisoned)?;
        watcher.config.rules = default_game_rules();
        watcher.detected_exe = None;
        watcher.detected_game_name = None;
        watcher.active_rule_preset = None;
        watcher.active_rule_saved_preset_id = None;
        watcher.last_applied_target = None;
        self.persist_game_config(&watcher.config);
        Ok(watcher.to_status_dto())
    }

    pub fn list_running_exes(&self) -> Vec<String> {
        let mut list: Vec<String> = list_running_exe_names().into_iter().collect();
        list.sort();
        list
    }

    /// Runs one Auto Game Mode polling cycle against the foreground window and running processes.
    /// Returns `None` if Auto Game Mode is disabled or lock is poisoned; otherwise returns
    /// `Some((applied_preset_opt, detection_changed))`.
    pub fn poll_game_detector(&self) -> Option<(Option<u8>, bool)> {
        let is_enabled = self.game.lock().ok().map(|w| w.config.enabled)?;
        if !is_enabled {
            return None;
        }

        let fg_exe = get_foreground_exe_name();
        let running = list_running_exe_names();

        self.poll_game_detector_with(fg_exe.as_deref(), &running)
    }

    fn poll_game_detector_with(
        &self,
        fg_exe: Option<&str>,
        running: &HashSet<String>,
    ) -> Option<(Option<u8>, bool)> {
        self.poll_game_detector_using(fg_exe, running, |target| match target {
            GamePresetTarget::Hardware(preset_idx) => self
                .hid
                .lock()
                .ok()
                .and_then(|mut mgr| mgr.set_eq_preset(*preset_idx).ok())
                .is_some(),
            GamePresetTarget::SavedPreset(saved_id) => self.apply_saved_preset(saved_id).is_ok(),
        })
    }

    fn poll_game_detector_using(
        &self,
        fg_exe: Option<&str>,
        running: &HashSet<String>,
        apply_target: impl FnOnce(&GamePresetTarget) -> bool,
    ) -> Option<(Option<u8>, bool)> {
        let (target_preset, changed_detection) = {
            let mut watcher = self.game.lock().ok()?;
            if !watcher.config.enabled {
                return None;
            }
            let prev_detected = watcher.detected_exe.clone();
            let target = watcher.evaluate_processes(fg_exe, running, None);
            let changed = watcher.detected_exe != prev_detected;
            (target, changed)
        };

        let mut applied_preset = None;
        if let Some(target) = target_preset {
            if apply_target(&target) {
                applied_preset = Some(match target {
                    GamePresetTarget::Hardware(idx) => idx,
                    GamePresetTarget::SavedPreset(_) => RAYS_PEQ_INDEX,
                });
            } else if let Ok(mut watcher) = self.game.lock() {
                if watcher.last_applied_target.as_ref() == Some(&target) {
                    watcher.last_applied_target = None;
                }
            }
        }

        Some((applied_preset, changed_detection))
    }

    // --- Autostart & Lightweight Mode ---

    pub fn is_autostart_enabled(&self) -> bool {
        autostart::is_autostart_enabled()
    }

    pub fn set_autostart_enabled(&self, enabled: bool) -> Result<bool, HidError> {
        autostart::set_autostart_enabled(enabled)
    }

    pub fn is_lightweight_mode(&self) -> bool {
        self.lightweight_mode.load(Ordering::Relaxed)
    }

    pub fn set_lightweight_mode(&self, enabled: bool) -> bool {
        self.lightweight_mode.store(enabled, Ordering::Relaxed);
        enabled
    }

    // --- Tray Icon ---

    /// Loads the saved custom tray icon if valid, falling back cleanly to the default 64x64 crescent icon.
    pub fn load_tray_icon(&self) -> RgbaImage {
        self.data_dir
            .as_deref()
            .and_then(load_saved_icon_from)
            .unwrap_or_else(|| render_default_moondrop_icon(64))
    }

    /// Validates and persists a custom tray icon to the data directory.
    pub fn save_custom_icon(&self, img: &RgbaImage) -> Result<(), HidError> {
        if let Some(dir) = self.data_dir.as_deref() {
            save_icon_to(dir, img)?;
        }
        Ok(())
    }

    /// Deletes any saved custom tray icon and returns the default 64x64 crescent icon.
    pub fn reset_custom_icon(&self) -> Result<RgbaImage, HidError> {
        if let Some(dir) = self.data_dir.as_deref() {
            reset_saved_icon_in(dir)?;
        }
        Ok(render_default_moondrop_icon(64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("moondrop_state_{label}_{nanos}"))
    }

    #[test]
    fn presets_catalog_matches_tray_indices_and_short_names() {
        let indices: Vec<u8> = PRESETS.iter().map(|p| p.index).collect();
        assert_eq!(indices, vec![0, 3, 4, 1, 2]);
        assert_eq!(preset_short_name(0), "Default");
        assert_eq!(preset_short_name(3), "FPS 1");
        assert_eq!(preset_short_name(4), "FPS 2");
        assert_eq!(preset_short_name(1), "Music");
        assert_eq!(preset_short_name(2), "3A Cinema");
        assert_eq!(preset_short_name(7), "Custom PEQ");
    }

    #[test]
    fn app_backend_upsert_game_rule_persists_in_temp_dir() {
        let dir = unique_temp_dir("upsert");
        let hid = HidManager::new().expect("HidApi init");
        let backend = AppBackend::new_with_data_dir(hid, Some(dir.clone()));

        let status = backend
            .upsert_game_rule("TestGame", "Test Game", 3, true)
            .unwrap();
        assert_eq!(status.rules[0].exe_name, "testgame.exe");
        assert_eq!(status.rules[0].display_name, "Test Game");
        assert_eq!(status.rules[0].preset_index, 3);

        // Reloading from the same temp dir preserves the rule
        let reloaded = load_game_mode_config_from(&dir);
        assert_eq!(reloaded.rules[0].exe_name, "testgame.exe");

        // Lightweight mode toggles cleanly
        assert!(!backend.is_lightweight_mode());
        assert!(backend.set_lightweight_mode(true));
        assert!(backend.is_lightweight_mode());

        // Icon load falls back to default 64x64 when no custom icon saved
        let icon = backend.load_tray_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn poll_game_detector_retries_preset_write_after_device_reconnects() {
        let hid = HidManager::new_with_empty_bus_for_test().expect("HidApi init");
        let backend = AppBackend::new_with_data_dir(hid, None);
        backend.set_game_mode_enabled(true).unwrap();
        backend
            .upsert_game_rule("cs2.exe", "Counter-Strike 2", 3, true)
            .unwrap();

        let mut running = HashSet::new();
        running.insert("cs2.exe".to_string());

        // 1. Game launches while headset is disconnected: detection updates, write fails,
        //    applied_preset is None, and last_applied_target is reset to None for retry.
        let poll1 = backend.poll_game_detector_with(Some("cs2.exe"), &running);
        assert_eq!(poll1, Some((None, true)));
        {
            let watcher = backend.game.lock().unwrap();
            assert_eq!(watcher.detected_exe.as_deref(), Some("cs2.exe"));
            assert_eq!(watcher.active_rule_preset, Some(3));
            assert_eq!(watcher.last_applied_target, None);
        }

        // 2. Subsequent poll while still disconnected retries again and stays reset.
        let poll2 = backend.poll_game_detector_with(Some("cs2.exe"), &running);
        assert_eq!(poll2, Some((None, false)));
        assert_eq!(backend.game.lock().unwrap().last_applied_target, None);

        // 3. Once the headset is connected and set_eq_preset succeeds, target preset 3 is applied.
        let mut applied_calls = Vec::new();
        let poll3 = backend.poll_game_detector_using(Some("cs2.exe"), &running, |target| {
            applied_calls.push(target.clone());
            true
        });
        assert_eq!(poll3, Some((Some(3), false)));
        assert_eq!(applied_calls, vec![GamePresetTarget::Hardware(3)]);
        assert_eq!(
            backend.game.lock().unwrap().last_applied_target,
            Some(GamePresetTarget::Hardware(3))
        );

        // 4. Steady-state poll after successful apply does not re-write the preset.
        let poll4 = backend.poll_game_detector_using(Some("cs2.exe"), &running, |target| {
            applied_calls.push(target.clone());
            true
        });
        assert_eq!(poll4, Some((None, false)));
        assert_eq!(applied_calls, vec![GamePresetTarget::Hardware(3)]);
    }

    #[test]
    fn app_backend_backup_export_and_import_restores_presets_favourites_and_rules() {
        let dir1 = unique_temp_dir("backup_src");
        let dir2 = unique_temp_dir("backup_dst");

        let src = AppBackend::new_with_data_dir(
            HidManager::new_with_empty_bus_for_test().unwrap(),
            Some(dir1.clone()),
        );
        let mut bands = crate::peq::default_flat_bands();
        bands[1].gain = 3.0;
        let saved = SavedPreset {
            id: "custom-export-1".to_string(),
            title: "Exported Vocal".to_string(),
            author: "Tester".to_string(),
            desc: "Balanced".to_string(),
            source: "Custom".to_string(),
            tags: vec!["Vocal".to_string()],
            bands: bands.to_vec(),
        };
        src.save_preset_and_favorite(saved).unwrap();
        src.toggle_favorite("hw:3").unwrap();
        src.upsert_game_rule("cs2.exe", "CS2", 3, true).unwrap();

        let backup = src.export_user_backup(Some(CustomPeqBackup::from_array(bands, -3.5)));
        let json = crate::backup::serialize_backup_json(&backup).unwrap();
        let parsed = crate::backup::parse_backup_json(&json).unwrap();

        let dst = AppBackend::new_with_data_dir(
            HidManager::new_with_empty_bus_for_test().unwrap(),
            Some(dir2.clone()),
        );
        let summary = dst.import_user_backup(&parsed).unwrap();
        assert_eq!(summary.saved_presets_count, 1);
        assert_eq!(summary.favourites_count, 2);
        assert_eq!(summary.game_mappings_count, 1);
        assert_eq!(summary.restored_peq.unwrap().1, -3.5);
        assert_eq!(dst.saved_presets().len(), 1);
        assert_eq!(dst.favorites().len(), 2);
        assert_eq!(dst.game_mode_status().unwrap().rules.len(), 1);

        let _ = fs::remove_dir_all(&dir1);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn app_backend_sidebar_collapsed_toggles_and_persists() {
        let dir = unique_temp_dir("sidebar_toggle");
        {
            let backend = AppBackend::new_with_data_dir(
                HidManager::new_with_empty_bus_for_test().unwrap(),
                Some(dir.clone()),
            );
            assert!(!backend.is_sidebar_collapsed());
            assert!(backend.set_sidebar_collapsed(true));
            assert!(backend.is_sidebar_collapsed());
        }
        {
            let reloaded = AppBackend::new_with_data_dir(
                HidManager::new_with_empty_bus_for_test().unwrap(),
                Some(dir.clone()),
            );
            assert!(reloaded.is_sidebar_collapsed());
            assert!(!reloaded.set_sidebar_collapsed(false));
            assert!(!reloaded.is_sidebar_collapsed());
            assert_eq!(reloaded.set_language(Language::ZhHans), Language::ZhHans);
            assert_eq!(reloaded.language(), Language::ZhHans);
        }
        {
            let reloaded2 = AppBackend::new_with_data_dir(
                HidManager::new_with_empty_bus_for_test().unwrap(),
                Some(dir.clone()),
            );
            assert_eq!(reloaded2.language(), Language::ZhHans);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
