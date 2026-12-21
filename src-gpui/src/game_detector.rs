use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::HidError;
use crate::paths::game_config_path_in;
use crate::peq::RAYS_PEQ_INDEX;

/// Target preset applied when an Auto Game Mode rule activates or reverts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GamePresetTarget {
    /// Built-in hardware EQ slot (`0..=4`).
    Hardware(u8),
    /// Offline saved website/custom PEQ preset (flashed into hardware `Slot 7`).
    SavedPreset(String),
}

/// Mapping rule from a Windows executable name (e.g. `cs2.exe`) to a Moondrop hardware EQ preset
/// or an offline saved website PEQ preset (`saved_preset_id`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameRule {
    pub exe_name: String,
    pub display_name: String,
    pub preset_index: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_preset_id: Option<String>,
    pub enabled: bool,
}

/// Persistent configuration for Auto-Detect Game Mode.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameModeConfig {
    pub enabled: bool,
    pub revert_on_exit: bool,
    pub default_preset_index: u8,
    pub rules: Vec<GameRule>,
}

/// Live state returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameModeStatusDto {
    pub enabled: bool,
    pub revert_on_exit: bool,
    pub default_preset_index: u8,
    pub detected_exe: Option<String>,
    pub detected_game_name: Option<String>,
    pub active_rule_preset: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_rule_saved_preset_id: Option<String>,
    pub rules: Vec<GameRule>,
}

pub struct GameWatcherState {
    pub config: GameModeConfig,
    pub detected_exe: Option<String>,
    pub detected_game_name: Option<String>,
    pub active_rule_preset: Option<u8>,
    pub active_rule_saved_preset_id: Option<String>,
    pub last_applied_target: Option<GamePresetTarget>,
    pub baseline_preset_before_game: u8,
}

impl Default for GameModeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            revert_on_exit: true,
            default_preset_index: 0,
            rules: Vec::new(),
        }
    }
}

/// Optional quick-fill game catalog `(exe_name, display_name)` with NO pre-assigned EQ.
/// Users pick a game and explicitly decide which EQ preset to assign.
pub const KNOWN_GAME_CATALOG: &[(&str, &str)] = &[
    ("deltaforceclient-win64-shipping.exe", "Delta Force"),
    ("valorant-win64-shipping.exe", "VALORANT"),
    ("cs2.exe", "Counter-Strike 2"),
    ("tslgame.exe", "PUBG: Battlegrounds"),
    ("r5apex.exe", "Apex Legends"),
    ("overwatch.exe", "Overwatch 2"),
    ("rainbowsix.exe", "Rainbow Six Siege"),
    ("cod.exe", "Call of Duty"),
    ("bfv.exe", "Battlefield V"),
    ("bf1.exe", "Battlefield 1"),
    ("uagame.exe", "Arena Breakout: Infinite"),
    ("osu!.exe", "osu!"),
    ("cyberpunk2077.exe", "Cyberpunk 2077"),
    ("eldenring.exe", "Elden Ring"),
    ("genshinimpact.exe", "Genshin Impact"),
];

fn legacy_default_rule(exe_name: &str, display_name: &str, preset_index: u8) -> GameRule {
    GameRule {
        exe_name: exe_name.to_string(),
        display_name: display_name.to_string(),
        preset_index,
        saved_preset_id: None,
        enabled: true,
    }
}

/// Legacy hardcoded rules shipped in earlier versions; used only to detect and clear
/// untouched pre-populated configs so Auto Game Mode never auto-switches EQ unexpectedly.
pub fn legacy_default_game_rules() -> Vec<GameRule> {
    vec![
        legacy_default_rule("cs2.exe", "Counter-Strike 2", 3),
        legacy_default_rule("valorant-win64-shipping.exe", "VALORANT", 3),
        legacy_default_rule("rainbowsix.exe", "Rainbow Six Siege", 3),
        legacy_default_rule("tslgame.exe", "PUBG: Battlegrounds", 3),
        legacy_default_rule("escapefromtarkov.exe", "Escape from Tarkov", 3),
        legacy_default_rule("deltaforceclient-win64-shipping.exe", "Delta Force", 3),
        legacy_default_rule("r5apex.exe", "Apex Legends", 4),
        legacy_default_rule("r5apex_dx12.exe", "Apex Legends (DX12)", 4),
        legacy_default_rule("overwatch.exe", "Overwatch 2", 4),
        legacy_default_rule("cod.exe", "Call of Duty", 4),
        legacy_default_rule("thefinals.exe", "THE FINALS", 4),
        legacy_default_rule("marvel-win64-shipping.exe", "Marvel Rivals", 4),
        legacy_default_rule("fortniteclient-win64-shipping.exe", "Fortnite", 4),
        legacy_default_rule("osu!.exe", "osu!", 1),
        legacy_default_rule("musynx.exe", "MUSYNX", 1),
        legacy_default_rule("musedash.exe", "Muse Dash", 1),
        legacy_default_rule("djmax respect v.exe", "DJMAX RESPECT V", 1),
        legacy_default_rule("cyberpunk2077.exe", "Cyberpunk 2077", 2),
        legacy_default_rule("eldenring.exe", "Elden Ring", 2),
        legacy_default_rule("b1-win64-shipping.exe", "Black Myth: Wukong", 2),
        legacy_default_rule("genshinimpact.exe", "Genshin Impact", 2),
        legacy_default_rule("yuanshen.exe", "Genshin Impact (CN)", 2),
        legacy_default_rule("starrail.exe", "Honkai: Star Rail", 2),
        legacy_default_rule("zenlesszonezero.exe", "Zenless Zone Zero", 2),
        legacy_default_rule("client-win64-shipping.exe", "Wuthering Waves", 2),
        legacy_default_rule("monsterhunterwilds.exe", "Monster Hunter Wilds", 2),
    ]
}

/// Returns an empty rule list so users explicitly decide which games and EQs to assign.
pub fn default_game_rules() -> Vec<GameRule> {
    Vec::new()
}

pub fn normalize_exe_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let file_part = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    if file_part.is_empty() || file_part == ".exe" {
        return String::new();
    }
    if file_part.ends_with(".exe") {
        file_part
    } else {
        format!("{file_part}.exe")
    }
}

impl GameWatcherState {
    pub fn new(config: GameModeConfig) -> Self {
        let default_idx = config.default_preset_index;
        Self {
            config,
            detected_exe: None,
            detected_game_name: None,
            active_rule_preset: None,
            active_rule_saved_preset_id: None,
            last_applied_target: None,
            baseline_preset_before_game: default_idx,
        }
    }

    pub fn to_status_dto(&self) -> GameModeStatusDto {
        GameModeStatusDto {
            enabled: self.config.enabled,
            revert_on_exit: self.config.revert_on_exit,
            default_preset_index: self.config.default_preset_index,
            detected_exe: self.detected_exe.clone(),
            detected_game_name: self.detected_game_name.clone(),
            active_rule_preset: self.active_rule_preset,
            active_rule_saved_preset_id: self.active_rule_saved_preset_id.clone(),
            rules: self.config.rules.clone(),
        }
    }

    /// Inserts or updates a hardware-preset game rule, deduplicating case-insensitively
    /// and ignoring empty `.exe` inputs.
    pub fn upsert_rule(
        &mut self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        enabled: bool,
    ) {
        self.upsert_rule_with_saved(exe_name, display_name, preset_index, None, enabled);
    }

    /// Inserts or updates a game rule targeting either a hardware EQ slot or an offline saved
    /// website preset (`saved_preset_id`).
    pub fn upsert_rule_with_saved(
        &mut self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        saved_preset_id: Option<String>,
        enabled: bool,
    ) {
        let norm_exe = normalize_exe_name(exe_name);
        if norm_exe.is_empty() {
            return;
        }
        let clean_title = if display_name.trim().is_empty() {
            norm_exe.trim_end_matches(".exe").to_string()
        } else {
            display_name.trim().to_string()
        };
        let clean_saved_id = saved_preset_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let effective_index = if clean_saved_id.is_some() {
            RAYS_PEQ_INDEX
        } else {
            preset_index
        };

        let new_rule = GameRule {
            exe_name: norm_exe.clone(),
            display_name: clean_title,
            preset_index: effective_index,
            saved_preset_id: clean_saved_id,
            enabled,
        };

        if let Some(pos) = self
            .config
            .rules
            .iter()
            .position(|r| normalize_exe_name(&r.exe_name) == norm_exe)
        {
            self.config.rules[pos] = new_rule;
            // Remove any stray duplicate case variants beyond the updated entry
            let mut idx = pos + 1;
            while idx < self.config.rules.len() {
                if normalize_exe_name(&self.config.rules[idx].exe_name) == norm_exe {
                    self.config.rules.remove(idx);
                } else {
                    idx += 1;
                }
            }
        } else {
            self.config.rules.insert(0, new_rule);
        }

        self.last_applied_target = None;
    }

    /// Clears references to a deleted saved preset so rules stay valid (falling back to Default).
    pub fn clear_saved_preset_references(&mut self, saved_id: &str) -> bool {
        let mut changed = false;
        for rule in &mut self.config.rules {
            if rule.saved_preset_id.as_deref() == Some(saved_id) {
                rule.saved_preset_id = None;
                if rule.preset_index == RAYS_PEQ_INDEX {
                    rule.preset_index = 0;
                }
                changed = true;
            }
        }
        if self.active_rule_saved_preset_id.as_deref() == Some(saved_id) {
            self.active_rule_saved_preset_id = None;
        }
        if changed {
            self.last_applied_target = None;
        }
        changed
    }

    /// Removes any game rule matching `exe_name` case-insensitively.
    pub fn remove_rule(&mut self, exe_name: &str) {
        let norm_exe = normalize_exe_name(exe_name);
        if norm_exe.is_empty() {
            return;
        }
        self.config
            .rules
            .retain(|r| normalize_exe_name(&r.exe_name) != norm_exe);
        self.last_applied_target = None;
    }

    /// Evaluates the currently foregrounded window exe and running process list against configured rules.
    /// Returns `Some(target)` when a hardware EQ or saved website preset switch should be triggered.
    pub fn evaluate_processes(
        &mut self,
        foreground_exe: Option<&str>,
        running_exes: &HashSet<String>,
        current_device_preset: Option<u8>,
    ) -> Option<GamePresetTarget> {
        if !self.config.enabled {
            self.detected_exe = None;
            self.detected_game_name = None;
            self.active_rule_preset = None;
            self.active_rule_saved_preset_id = None;
            self.last_applied_target = None;
            return None;
        }

        // Priority 1: Check if the active foreground window matches an enabled game rule
        let mut matched_rule: Option<&GameRule> = None;
        if let Some(fg) = foreground_exe {
            let fg_norm = normalize_exe_name(fg);
            if !fg_norm.is_empty() {
                matched_rule = self
                    .config
                    .rules
                    .iter()
                    .find(|r| r.enabled && normalize_exe_name(&r.exe_name) == fg_norm);
            }
        }

        // Priority 2: Check if any running process matches an enabled game rule
        if matched_rule.is_none() {
            matched_rule = self
                .config
                .rules
                .iter()
                .find(|r| r.enabled && running_exes.contains(&normalize_exe_name(&r.exe_name)));
        }

        if let Some(rule) = matched_rule {
            let rule_exe = normalize_exe_name(&rule.exe_name);
            let rule_name = rule.display_name.clone();
            let saved_id = rule
                .saved_preset_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let (target, active_preset_idx) = match saved_id.clone() {
                Some(id) => (GamePresetTarget::SavedPreset(id), RAYS_PEQ_INDEX),
                None => (
                    GamePresetTarget::Hardware(rule.preset_index),
                    rule.preset_index,
                ),
            };

            // If transitioning from no-game -> game, remember the user's current preset
            if self.active_rule_preset.is_none() {
                if let Some(cur) = current_device_preset {
                    self.baseline_preset_before_game = cur;
                } else {
                    self.baseline_preset_before_game = self.config.default_preset_index;
                }
            }

            self.detected_exe = Some(rule_exe);
            self.detected_game_name = Some(rule_name);
            self.active_rule_preset = Some(active_preset_idx);
            self.active_rule_saved_preset_id = saved_id;

            if self.last_applied_target.as_ref() != Some(&target) {
                self.last_applied_target = Some(target.clone());
                return Some(target);
            }
            None
        } else {
            let was_in_game = self.active_rule_preset.is_some();
            self.detected_exe = None;
            self.detected_game_name = None;
            self.active_rule_preset = None;
            self.active_rule_saved_preset_id = None;

            if was_in_game && self.config.revert_on_exit {
                let revert_target = GamePresetTarget::Hardware(self.config.default_preset_index);
                self.last_applied_target = None;
                return Some(revert_target);
            }
            self.last_applied_target = None;
            None
        }
    }
}

/// Loads `game-mode-config.json` from `data_dir`, falling back to `GameModeConfig::default()`
/// if the file is missing, unreadable, or contains corrupt JSON.
///
/// If an existing config contains only the untouched legacy auto-populated 26-game rule list
/// from an older build, it is migrated to an empty rule list so users explicitly decide which
/// games and EQs to assign.
pub fn load_game_mode_config_from(data_dir: &Path) -> GameModeConfig {
    let path = game_config_path_in(data_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return GameModeConfig::default();
    };
    let mut cfg = serde_json::from_str::<GameModeConfig>(&raw).unwrap_or_default();
    if cfg.rules == legacy_default_game_rules() {
        cfg.rules.clear();
        let _ = save_game_mode_config_to(data_dir, &cfg);
    }
    cfg
}

/// Persists `GameModeConfig` as pretty-printed JSON to `game-mode-config.json` inside `data_dir`.
pub fn save_game_mode_config_to(data_dir: &Path, config: &GameModeConfig) -> Result<(), HidError> {
    let path = game_config_path_in(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(path, json)?;
    Ok(())
}

/// Returns the lowercase `.exe` name of the current foreground window on Windows.
#[cfg(windows)]
pub fn get_foreground_exe_name() -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        let norm = normalize_exe_name(&full_path);
        if norm.is_empty() {
            None
        } else {
            Some(norm)
        }
    }
}

#[cfg(not(windows))]
pub fn get_foreground_exe_name() -> Option<String> {
    None
}

/// Enumerates all running process `.exe` names on Windows in ~0.5ms using ToolHelp32 snapshot.
#[cfg(windows)]
pub fn list_running_exe_names() -> HashSet<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut set = HashSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return set;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if len > 0 {
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    let norm = normalize_exe_name(&name);
                    if !norm.is_empty() {
                        set.insert(norm);
                    }
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snapshot);
    }
    set
}

#[cfg(not(windows))]
pub fn list_running_exe_names() -> HashSet<String> {
    HashSet::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("moondrop_gd_{label}_{nanos}"))
    }

    #[test]
    fn normalize_exe_name_handles_paths_and_missing_extension() {
        assert_eq!(
            normalize_exe_name(
                r#"C:\Program Files\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"#
            ),
            "cs2.exe"
        );
        assert_eq!(
            normalize_exe_name("VALORANT-Win64-Shipping"),
            "valorant-win64-shipping.exe"
        );
        assert_eq!(normalize_exe_name("  r5apex.EXE "), "r5apex.exe");
        assert_eq!(normalize_exe_name("   "), "");
        assert_eq!(normalize_exe_name(".exe"), "");
    }

    #[test]
    fn default_config_starts_disabled_with_no_preassigned_rules() {
        let cfg = GameModeConfig::default();
        assert!(!cfg.enabled);
        assert!(cfg.rules.is_empty());

        let mut watcher = GameWatcherState::new(cfg);
        let mut running = HashSet::new();
        running.insert("cs2.exe".to_string());
        assert_eq!(
            watcher.evaluate_processes(Some("cs2.exe"), &running, Some(0)),
            None
        );
    }

    #[test]
    fn evaluate_processes_switches_on_game_launch_and_reverts_on_exit() {
        let cfg = GameModeConfig {
            enabled: true,
            ..GameModeConfig::default()
        };
        let mut watcher = GameWatcherState::new(cfg);
        watcher.upsert_rule("cs2.exe", "Counter-Strike 2", 3, true);
        let mut running = HashSet::new();

        // No game running
        assert_eq!(watcher.evaluate_processes(None, &running, Some(0)), None);
        assert_eq!(watcher.detected_exe, None);

        // Launch CS2 -> should switch to user-assigned FPS 1 (preset 3)
        running.insert("cs2.exe".to_string());
        assert_eq!(
            watcher.evaluate_processes(Some("cs2.exe"), &running, Some(0)),
            Some(GamePresetTarget::Hardware(3))
        );
        assert_eq!(
            watcher.detected_game_name.as_deref(),
            Some("Counter-Strike 2")
        );
        assert_eq!(watcher.active_rule_preset, Some(3));

        // Subsequent poll while CS2 is still running -> no duplicate write
        assert_eq!(
            watcher.evaluate_processes(Some("cs2.exe"), &running, Some(3)),
            None
        );

        // Exit CS2 -> should revert to default preset (0)
        running.clear();
        assert_eq!(
            watcher.evaluate_processes(None, &running, Some(3)),
            Some(GamePresetTarget::Hardware(0))
        );
        assert_eq!(watcher.detected_exe, None);
        assert_eq!(watcher.active_rule_preset, None);
    }

    #[test]
    fn evaluate_processes_triggers_saved_preset_and_clears_references_on_delete() {
        let cfg = GameModeConfig {
            enabled: true,
            ..GameModeConfig::default()
        };
        let mut watcher = GameWatcherState::new(cfg);
        watcher.upsert_rule_with_saved(
            "deltaforceclient-win64-shipping.exe",
            "Delta Force",
            RAYS_PEQ_INDEX,
            Some("df-official-uuid".to_string()),
            true,
        );

        let mut running = HashSet::new();
        running.insert("deltaforceclient-win64-shipping.exe".to_string());
        assert_eq!(
            watcher.evaluate_processes(
                Some("deltaforceclient-win64-shipping.exe"),
                &running,
                Some(0)
            ),
            Some(GamePresetTarget::SavedPreset(
                "df-official-uuid".to_string()
            ))
        );
        assert_eq!(
            watcher.active_rule_saved_preset_id.as_deref(),
            Some("df-official-uuid")
        );

        // Removing the saved preset clears rule reference cleanly
        assert!(watcher.clear_saved_preset_references("df-official-uuid"));
        let df_rule = watcher
            .config
            .rules
            .iter()
            .find(|r| r.exe_name == "deltaforceclient-win64-shipping.exe")
            .unwrap();
        assert_eq!(df_rule.saved_preset_id, None);
        assert_eq!(df_rule.preset_index, 0);
    }

    #[test]
    fn load_game_mode_config_migrates_untouched_legacy_defaults_to_empty() {
        let dir = unique_temp_dir("legacy_migrate");
        let legacy_cfg = GameModeConfig {
            enabled: false,
            revert_on_exit: true,
            default_preset_index: 0,
            rules: legacy_default_game_rules(),
        };
        save_game_mode_config_to(&dir, &legacy_cfg).unwrap();

        let loaded = load_game_mode_config_from(&dir);
        assert!(loaded.rules.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_game_mode_config_from_corrupt_json_falls_back_to_default() {
        let dir = unique_temp_dir("corrupt");
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = game_config_path_in(&dir);
        fs::write(&cfg_path, "{ not valid json !!!").unwrap();

        let loaded = load_game_mode_config_from(&dir);
        assert_eq!(loaded, GameModeConfig::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_and_load_game_mode_config_round_trips() {
        let dir = unique_temp_dir("roundtrip");
        let cfg = GameModeConfig {
            enabled: true,
            revert_on_exit: false,
            default_preset_index: 2,
            rules: vec![GameRule {
                exe_name: "valorant-win64-shipping.exe".to_string(),
                display_name: "VALORANT".to_string(),
                preset_index: 3,
                saved_preset_id: None,
                enabled: true,
            }],
        };

        save_game_mode_config_to(&dir, &cfg).unwrap();
        let loaded = load_game_mode_config_from(&dir);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_rule_deduplicates_case_variants_and_ignores_empty_exe() {
        let mut watcher = GameWatcherState::new(GameModeConfig::default());
        watcher.upsert_rule("cs2.exe", "Counter-Strike 2", 3, true);
        let initial_len = watcher.config.rules.len();
        assert_eq!(initial_len, 1);

        // Empty / whitespace / bare ".exe" inputs are ignored cleanly
        watcher.upsert_rule("", "Empty", 1, true);
        watcher.upsert_rule("   ", "Spaces", 1, true);
        watcher.upsert_rule(".exe", "BareExt", 1, true);
        assert_eq!(watcher.config.rules.len(), initial_len);

        // Case-variant and path-qualified update of existing rule ("cs2.exe") must deduplicate
        watcher.upsert_rule(r"C:\Games\CS2.EXE", "Counter-Strike 2 Custom", 4, false);
        assert_eq!(watcher.config.rules.len(), initial_len);
        let cs2_rules: Vec<&GameRule> = watcher
            .config
            .rules
            .iter()
            .filter(|r| normalize_exe_name(&r.exe_name) == "cs2.exe")
            .collect();
        assert_eq!(cs2_rules.len(), 1);
        assert_eq!(cs2_rules[0].exe_name, "cs2.exe");
        assert_eq!(cs2_rules[0].display_name, "Counter-Strike 2 Custom");
        assert_eq!(cs2_rules[0].preset_index, 4);
        assert!(!cs2_rules[0].enabled);

        // Adding a new rule inserts it, and removing by case-variant removes it
        watcher.upsert_rule("MyGame", "", 2, true);
        assert_eq!(watcher.config.rules.len(), initial_len + 1);
        assert_eq!(watcher.config.rules[0].exe_name, "mygame.exe");
        assert_eq!(watcher.config.rules[0].display_name, "mygame");

        watcher.remove_rule("MYGAME.EXE");
        assert_eq!(watcher.config.rules.len(), initial_len);
    }
}
