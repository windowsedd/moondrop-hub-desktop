use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::game_detector::{normalize_exe_name, GameRule};
use crate::i18n::Language;
use crate::peq::{default_flat_bands, PeqBand, RAYS_PEQ_BAND_COUNT};
use crate::saved_presets::{
    find_official_game_preset, parse_hardware_favorite_key, AppPreferences, SavedPreset,
};

/// Current version of the MOONDROP Hub Desktop JSON backup schema.
pub const BACKUP_SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    BACKUP_SCHEMA_VERSION
}

fn default_flat_bands_vec() -> Vec<PeqBand> {
    default_flat_bands().to_vec()
}

/// Serialized snapshot of the user's 8-band Custom Parametric EQ + Pre-Gain.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomPeqBackup {
    #[serde(default = "default_flat_bands_vec")]
    pub bands: Vec<PeqBand>,
    #[serde(default)]
    pub pre_gain_db: f32,
}

impl CustomPeqBackup {
    pub fn from_array(bands: [PeqBand; RAYS_PEQ_BAND_COUNT], pre_gain_db: f32) -> Self {
        Self {
            bands: bands.into_iter().map(|b| b.sanitized()).collect(),
            pre_gain_db: clamp_backup_pre_gain(pre_gain_db),
        }
    }

    pub fn to_sanitized_array(&self) -> ([PeqBand; RAYS_PEQ_BAND_COUNT], f32) {
        let mut out = default_flat_bands();
        for (i, band) in self.bands.iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
            out[i] = band.sanitized();
        }
        (out, clamp_backup_pre_gain(self.pre_gain_db))
    }
}

fn clamp_backup_pre_gain(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    let rounded = (db.clamp(-12.0, 12.0) * 10.0).round() / 10.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// Versioned, human-readable JSON backup of user settings, Custom EQ, favourites,
/// offline saved presets, and Auto Game Mode mappings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserBackup {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_peq: Option<CustomPeqBackup>,
    #[serde(default, alias = "favorites")]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub saved_presets: Vec<SavedPreset>,
    #[serde(default)]
    pub game_mappings: Vec<GameRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_mode_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_mode_revert_on_exit: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_mode_default_preset_index: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferences: Option<AppPreferences>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_collapsed: Option<bool>,
}

/// Summary returned after successfully importing a `UserBackup`.
#[derive(Debug, Clone, PartialEq)]
pub struct BackupImportSummary {
    pub favourites_count: usize,
    pub saved_presets_count: usize,
    pub game_mappings_count: usize,
    pub restored_peq: Option<([PeqBand; RAYS_PEQ_BAND_COUNT], f32)>,
}

impl BackupImportSummary {
    /// Localized toast summarizing what was exported (`imported = false`) or imported.
    pub fn format_toast(&self, lang: Language, imported: bool) -> String {
        let (favs, saved, rules) = (
            self.favourites_count,
            self.saved_presets_count,
            self.game_mappings_count,
        );
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut parts = Vec::new();
        if favs > 0 {
            parts.push(match lang {
                Language::En => format!("{favs} favourite{}", plural(favs)),
                Language::ZhHans => format!("{favs} 个收藏"),
                Language::ZhHant => format!("{favs} 個收藏"),
                Language::Ja => format!("お気に入り {favs} 件"),
            });
        }
        if saved > 0 {
            parts.push(match lang {
                Language::En => format!("{saved} preset{}", plural(saved)),
                Language::ZhHans => format!("{saved} 个预设"),
                Language::ZhHant => format!("{saved} 個預設"),
                Language::Ja => format!("プリセット {saved} 件"),
            });
        }
        if rules > 0 {
            parts.push(match lang {
                Language::En => format!("{rules} game rule{}", plural(rules)),
                Language::ZhHans => format!("{rules} 条游戏规则"),
                Language::ZhHant => format!("{rules} 條遊戲規則"),
                Language::Ja => format!("ゲームルール {rules} 件"),
            });
        }
        if self.restored_peq.is_some() {
            parts.push(lang.strings().nav_peq.to_string());
        }
        let action = match (lang, imported) {
            (Language::En, false) => "Exported backup",
            (Language::En, true) => "Imported backup",
            (Language::ZhHans, false) => "已导出备份",
            (Language::ZhHans, true) => "已导入备份",
            (Language::ZhHant, false) => "已匯出備份",
            (Language::ZhHant, true) => "已匯入備份",
            (Language::Ja, false) => "バックアップを書き出しました",
            (Language::Ja, true) => "バックアップを読み込みました",
        };
        if parts.is_empty() {
            return action.to_string();
        }
        match lang {
            Language::En => format!("{action} ({})", parts.join(", ")),
            _ => format!("{action}（{}）", parts.join("、")),
        }
    }
}

/// Formats `SystemTime::now()` as an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`)
/// without external date-time crate dependencies.
pub fn current_utc_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_secs_iso8601(secs)
}

/// Converts Unix epoch seconds to ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) using
/// Howard Hinnant's civil-from-days algorithm.
pub fn format_unix_secs_iso8601(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Serializes a `UserBackup` into pretty-printed JSON.
pub fn serialize_backup_json(backup: &UserBackup) -> Result<String, String> {
    serde_json::to_string_pretty(backup).map_err(|e| format!("Failed to serialize backup: {e}"))
}

/// Parses, validates, and sanitizes a MOONDROP Hub JSON backup payload.
/// Rejects malformed JSON, non-object documents, unsupported future schema versions,
/// and unrelated JSON objects without ever mutating user data.
pub fn parse_backup_json(raw: &str) -> Result<UserBackup, String> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Backup file is empty".to_string());
    }

    let value: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid backup JSON: {e}"))?;
    let Some(obj) = value.as_object() else {
        return Err("Backup JSON must be an object".to_string());
    };

    const RECOGNIZED_KEYS: &[&str] = &[
        "schemaVersion",
        "customPeq",
        "favourites",
        "favorites",
        "savedPresets",
        "gameMappings",
        "gameModeEnabled",
        "gameModeRevertOnExit",
        "gameModeDefaultPresetIndex",
        "preferences",
        "sidebarCollapsed",
    ];
    if !RECOGNIZED_KEYS.iter().any(|k| obj.contains_key(*k)) {
        return Err("JSON file is not a MOONDROP Hub backup".to_string());
    }

    if let Some(ver) = obj.get("schemaVersion") {
        let Some(v) = ver.as_u64() else {
            return Err("Backup schemaVersion must be a positive integer".to_string());
        };
        if v == 0 || v > BACKUP_SCHEMA_VERSION as u64 {
            return Err(format!(
                "Unsupported backup schemaVersion {v} (supported: 1..={BACKUP_SCHEMA_VERSION})"
            ));
        }
    }

    let mut parsed: UserBackup =
        serde_json::from_value(value).map_err(|e| format!("Backup fields invalid: {e}"))?;

    // Sanitize custom PEQ
    if let Some(peq) = parsed.custom_peq.take() {
        let (arr, pre) = peq.to_sanitized_array();
        parsed.custom_peq = Some(CustomPeqBackup::from_array(arr, pre));
    }

    // Sanitize saved presets (deduplicated by non-empty ID, 8 clean bands each)
    let mut clean_presets = Vec::with_capacity(parsed.saved_presets.len());
    for preset in parsed.saved_presets.drain(..) {
        let clean = preset.sanitized();
        if clean.id.is_empty() || clean_presets.iter().any(|p: &SavedPreset| p.id == clean.id) {
            continue;
        }
        clean_presets.push(clean);
    }
    parsed.saved_presets = clean_presets;

    // Sanitize favourites (deduplicated, keeping valid hw keys, official IDs, or saved preset IDs)
    let mut clean_favs = Vec::with_capacity(parsed.favourites.len());
    for raw_key in parsed.favourites.drain(..) {
        let key = raw_key.trim().to_string();
        if key.is_empty() || clean_favs.iter().any(|k| k == &key) {
            continue;
        }
        let valid = parse_hardware_favorite_key(&key).is_some()
            || find_official_game_preset(&key).is_some()
            || parsed.saved_presets.iter().any(|p| p.id == key);
        if valid {
            clean_favs.push(key);
        }
    }
    parsed.favourites = clean_favs;

    // Sanitize game mappings (normalize exe names, deduplicate)
    let mut clean_rules = Vec::with_capacity(parsed.game_mappings.len());
    for mut rule in parsed.game_mappings.drain(..) {
        let exe = normalize_exe_name(&rule.exe_name);
        if exe.is_empty() || clean_rules.iter().any(|r: &GameRule| r.exe_name == exe) {
            continue;
        }
        rule.exe_name = exe;
        rule.display_name = rule.display_name.trim().to_string();
        if rule.display_name.is_empty() {
            rule.display_name = rule.exe_name.trim_end_matches(".exe").to_string();
        }
        if let Some(ref sid) = rule.saved_preset_id {
            let exists = find_official_game_preset(sid).is_some()
                || parsed.saved_presets.iter().any(|p| p.id == *sid);
            if !exists {
                rule.saved_preset_id = None;
            }
        }
        clean_rules.push(rule);
    }
    parsed.game_mappings = clean_rules;

    if parsed.schema_version == 0 {
        parsed.schema_version = BACKUP_SCHEMA_VERSION;
    }

    if let Some(prefs) = parsed.preferences.take() {
        parsed.preferences = Some(prefs.sanitized());
    }

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peq::FilterType;

    fn sample_backup() -> UserBackup {
        let mut bands = default_flat_bands();
        bands[0] = PeqBand {
            frequency: 105,
            q: 1.2,
            gain: 3.5,
            filter_type: FilterType::LowShelf,
        };
        let saved = SavedPreset {
            id: "custom-1".to_string(),
            title: "Late Night Vocal".to_string(),
            author: "Me".to_string(),
            desc: "Warm mids".to_string(),
            source: "Custom".to_string(),
            tags: vec!["Vocal".to_string()],
            bands: bands.to_vec(),
        };
        UserBackup {
            schema_version: BACKUP_SCHEMA_VERSION,
            exported_at: "2026-12-21T00:00:00Z".to_string(),
            custom_peq: Some(CustomPeqBackup::from_array(bands, -4.0)),
            favourites: vec!["hw:3".to_string(), "custom-1".to_string()],
            saved_presets: vec![saved],
            game_mappings: vec![GameRule {
                exe_name: "cs2.exe".to_string(),
                display_name: "Counter-Strike 2".to_string(),
                preset_index: 3,
                saved_preset_id: None,
                enabled: true,
            }],
            game_mode_enabled: Some(true),
            game_mode_revert_on_exit: Some(true),
            game_mode_default_preset_index: Some(0),
            preferences: Some(AppPreferences::default()),
            sidebar_collapsed: Some(false),
        }
    }

    #[test]
    fn backup_json_round_trips_cleanly() {
        let original = sample_backup();
        let json = serialize_backup_json(&original).expect("serialize");
        let parsed = parse_backup_json(&json).expect("parse");
        assert_eq!(parsed, original);
    }

    #[test]
    fn backup_accepts_partial_and_older_json_with_defaults() {
        // Older / minimal backup without schemaVersion, exportedAt, customPeq, or gameMappings,
        // using American spelling "favorites" and a leading UTF-8 BOM (Windows Notepad/PowerShell).
        let raw = "\u{feff}{\n            \"favorites\": [\"hw:0\", \"hw:0\", \"b51c5482-fb0f-4ebc-b60c-35b7bd5f6e33\"],\n            \"savedPresets\": []\n        }";
        let parsed = parse_backup_json(raw).expect("partial backup should parse");
        assert_eq!(parsed.schema_version, BACKUP_SCHEMA_VERSION);
        assert_eq!(parsed.favourites.len(), 2);
        assert!(parsed.custom_peq.is_none());
        assert!(parsed.game_mappings.is_empty());
    }

    #[test]
    fn backup_rejects_malformed_or_unsupported_json() {
        assert!(parse_backup_json("").is_err());
        assert!(parse_backup_json("{ broken").is_err());
        assert!(parse_backup_json("[1, 2, 3]").is_err());
        assert!(parse_backup_json(r#"{"unrelated": true}"#).is_err());
        assert!(parse_backup_json(r#"{"schemaVersion": 99}"#).is_err());
        assert!(parse_backup_json(r#"{"schemaVersion": 0}"#).is_err());
    }

    #[test]
    fn unix_epoch_iso8601_formats_known_timestamps() {
        assert_eq!(format_unix_secs_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_unix_secs_iso8601(1_700_000_000),
            "2023-11-14T22:13:20Z"
        );
    }

    #[test]
    fn backup_summary_toast_formats_readable_counts() {
        let s = BackupImportSummary {
            favourites_count: 12,
            saved_presets_count: 4,
            game_mappings_count: 1,
            restored_peq: Some((default_flat_bands(), 0.0)),
        };
        assert_eq!(
            s.format_toast(Language::En, false),
            "Exported backup (12 favourites, 4 presets, 1 game rule, Custom EQ)"
        );
        assert_eq!(
            s.format_toast(Language::ZhHant, true),
            "已匯入備份（12 個收藏、4 個預設、1 條遊戲規則、自訂 EQ）"
        );
    }
}
