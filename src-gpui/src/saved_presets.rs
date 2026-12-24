use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::community::parse_shared_filter_type;
use crate::error::HidError;
use crate::i18n::{detect_system_language, Language};
use crate::paths::saved_presets_path_in;
use crate::peq::{default_flat_bands, PeqBand, RAYS_PEQ_BAND_COUNT};

/// Supported polling intervals (in seconds) for the Auto Game Mode background watcher.
pub const GAME_POLL_INTERVAL_OPTIONS: [u64; 4] = [2, 3, 5, 10];
/// Default polling interval (in seconds) for Auto Game Mode.
pub const DEFAULT_GAME_POLL_INTERVAL_SECS: u64 = 3;

fn default_true() -> bool {
    true
}

fn default_game_poll_interval_secs() -> u64 {
    DEFAULT_GAME_POLL_INTERVAL_SECS
}

/// Normalizes any persisted or user-supplied polling interval into one of the supported options (`2, 3, 5, 10`).
pub fn normalize_game_poll_interval_secs(secs: u64) -> u64 {
    match secs {
        0..=2 => 2,
        3..=4 => 3,
        5..=7 => 5,
        _ => 10,
    }
}

/// Default initial page opened when launching MOONDROP Hub Desktop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DefaultTab {
    #[default]
    Presets,
    CustomEq,
    Community,
    AutoGame,
}

impl DefaultTab {
    pub const ALL: [DefaultTab; 4] = [
        DefaultTab::Presets,
        DefaultTab::CustomEq,
        DefaultTab::Community,
        DefaultTab::AutoGame,
    ];
}

/// Interface font.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppFont {
    /// Bundled rounded font that suits the current language.
    #[default]
    Cute,
    /// The Windows interface font.
    System,
}

impl AppFont {
    pub const ALL: [Self; 2] = [Self::Cute, Self::System];
}

/// Persisted user application preferences (backward-compatible via `#[serde(default)]`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    #[serde(default, alias = "locale", skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    #[serde(default = "default_true")]
    pub animations_enabled: bool,
    #[serde(default)]
    pub default_tab: DefaultTab,
    #[serde(default = "default_true")]
    pub auto_pre_gain_enabled: bool,
    #[serde(default = "default_game_poll_interval_secs")]
    pub game_poll_interval_secs: u64,
    #[serde(default = "default_true")]
    pub game_switch_toast_enabled: bool,
    #[serde(default)]
    pub font: AppFont,
    /// Look for a new version when the main window opens. Installing always needs a click.
    #[serde(default = "default_true")]
    pub auto_update_check: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            language: None,
            animations_enabled: true,
            default_tab: DefaultTab::Presets,
            auto_pre_gain_enabled: true,
            game_poll_interval_secs: DEFAULT_GAME_POLL_INTERVAL_SECS,
            game_switch_toast_enabled: true,
            font: AppFont::Cute,
            auto_update_check: true,
        }
    }
}

impl AppPreferences {
    /// Returns a sanitized copy with a valid polling interval.
    pub fn sanitized(mut self) -> Self {
        self.game_poll_interval_secs =
            normalize_game_poll_interval_secs(self.game_poll_interval_secs);
        self
    }

    /// Resolves the effective UI language, falling back to OS detection if unset.
    pub fn resolved_language(&self) -> Language {
        self.language.unwrap_or_else(detect_system_language)
    }
}

const OFFICIAL_GAME_PRESETS_JSON: &str = include_str!("../assets/official-game-presets.json");

/// Returns a short badge label and signature accent RGB hex for MOONDROP's 12 bundled
/// Official Game Presets (falls back to `("★", 0x5ba6ff)` for community/custom presets).
pub fn preset_badge_and_accent(id: &str) -> (&'static str, u32) {
    match id {
        "e5fd24ef-42b3-4748-a249-45a8f044f05e" => ("DF", 0x10b981), // Delta Force
        "b51c5482-fb0f-4ebc-b60c-35b7bd5f6e33" => ("VAL", 0xff4655), // Valorant
        "f6d017bc-4df8-470f-9da4-3705173f3bd7" => ("CS2", 0xf59e0b), // CS2
        "1dd70f4c-7573-4fd3-bc01-a1be61d5afb4" => ("PUBG", 0xeab308), // PUBG
        "bf5db296-2b1b-48e2-a48d-1e2f537e1cb4" => ("GFP", 0x34d399), // Game for Peace
        "d6e53a6e-7d40-4176-9e44-050886c856c8" => ("ABI", 0xa78bfa), // Arena Breakout: Infinite
        "7102aacd-e27b-48db-801f-327cd89ad434" => ("APX", 0xef4444), // Apex Legends
        "b00442b2-a4c1-4b62-9e79-5f2a79e2d36a" => ("OW2", 0xf97316), // Overwatch 2
        "2a680dc7-c693-411d-b5dc-594bbaabc1c1" => ("R6", 0x60a5fa), // Rainbow Six Siege
        "44505da3-9d51-4b2b-b387-41957f65972e" => ("COD", 0xdc2626), // Call of Duty
        "74c8193d-7c2e-4f77-b1dc-b01909ab1aaf" => ("BFV", 0x38bdf8), // Battlefield V
        "58605a8e-c502-43bc-ade7-504374abaafb" => ("BF1", 0xfb923c), // Battlefield 1
        _ => ("★", 0x5ba6ff),
    }
}

/// Returns a concise short name for compact pills (e.g. Auto Game Mode target selector).
pub fn compact_preset_title(title: &str) -> String {
    let trimmed = title.trim();
    if let Some((before_paren, _)) = trimmed.split_once('(') {
        let clean = before_paren.trim();
        if !clean.is_empty() {
            return clean.to_string();
        }
    }
    trimmed.to_string()
}

/// Parses and returns all 12 bundled MOONDROP Official Game Presets (always available offline).
pub fn official_game_presets() -> Vec<SavedPreset> {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(OFFICIAL_GAME_PRESETS_JSON) else {
        return Vec::new();
    };

    arr.into_iter()
        .filter_map(|entry| {
            let id = entry.get("uuid")?.as_str()?.trim().to_string();
            let title = entry.get("title")?.as_str()?.trim().to_string();
            let desc = entry
                .get("desc")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();
            let raw_bands = entry.get("bands")?.as_array()?;

            let mut bands = default_flat_bands();
            for (i, b) in raw_bands.iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
                let frequency = b
                    .get("frequency")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1000.0)
                    .round()
                    .clamp(20.0, 20_000.0) as u16;
                let q = b.get("q").and_then(|v| v.as_f64()).unwrap_or(0.707) as f32;
                let gain = b.get("gain").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let filter_type = parse_shared_filter_type(b);
                bands[i] = PeqBand {
                    frequency,
                    q,
                    gain,
                    filter_type,
                }
                .sanitized();
            }

            Some(
                SavedPreset {
                    id,
                    title,
                    author: "MOONDROP Official".to_string(),
                    desc,
                    source: "Official".to_string(),
                    tags: vec!["Official".to_string(), "Game".to_string()],
                    bands: bands.to_vec(),
                }
                .sanitized(),
            )
        })
        .collect()
}

/// Finds a preset by `id` in MOONDROP's bundled Official Game Presets.
pub fn find_official_game_preset(id: &str) -> Option<SavedPreset> {
    official_game_presets().into_iter().find(|p| p.id == id)
}

/// A website (Community / Official) or custom PEQ preset saved offline inside the app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedPreset {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub bands: Vec<PeqBand>,
}

impl SavedPreset {
    /// Returns a sanitized copy with exactly `RAYS_PEQ_BAND_COUNT` (8) valid bands.
    pub fn sanitized(mut self) -> Self {
        self.id = self.id.trim().to_string();
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            self.title = "Saved Preset".to_string();
        }
        self.author = self.author.trim().to_string();
        if self.author.is_empty() {
            self.author = "MOONDROP".to_string();
        }
        self.source = self.source.trim().to_string();
        if self.source.is_empty() {
            self.source = "Community".to_string();
        }

        let mut normalized = default_flat_bands();
        for (i, band) in self.bands.into_iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
            normalized[i] = band.sanitized();
        }
        self.bands = normalized.to_vec();
        self
    }
}

/// Canonical favourite key for a built-in hardware EQ slot (e.g. `"hw:3"` for FPS 1).
pub fn hardware_favorite_key(preset_index: u8) -> String {
    format!("hw:{preset_index}")
}

/// Parses a hardware favourite key (e.g. `"hw:3"` -> `Some(3)`).
pub fn parse_hardware_favorite_key(key: &str) -> Option<u8> {
    key.strip_prefix("hw:")?.parse::<u8>().ok()
}

/// Persistent local library of saved website PEQ presets, user favourites, and preferences (`saved-presets.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedPresetsStore {
    #[serde(default)]
    pub presets: Vec<SavedPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_saved_id: Option<String>,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    #[serde(default)]
    pub preferences: AppPreferences,
}

impl SavedPresetsStore {
    /// Inserts or updates a saved preset by `id` (most recently saved appears first).
    pub fn upsert(&mut self, preset: SavedPreset) {
        let clean = preset.sanitized();
        if clean.id.is_empty() {
            return;
        }
        self.presets.retain(|p| p.id != clean.id);
        self.presets.insert(0, clean);
    }

    /// Removes a saved preset by `id`, clearing `active_saved_id` and any favourite entry if matched.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.presets.len();
        self.presets.retain(|p| p.id != id);
        let removed = self.presets.len() != before;
        if self.active_saved_id.as_deref() == Some(id) {
            self.active_saved_id = None;
        }
        self.favorites.retain(|k| k != id);
        removed
    }

    /// Returns `true` if `key` (either `"hw:<idx>"` or preset UUID) is marked as a favourite.
    pub fn is_favorite(&self, key: &str) -> bool {
        self.favorites.iter().any(|k| k == key)
    }

    /// Moves a favourite to where `target` is: after it when moving down, before it when moving
    /// up. Returns `false` when nothing changed.
    pub fn move_favorite(&mut self, key: &str, target: &str) -> bool {
        let position = |wanted: &str| self.favorites.iter().position(|k| k == wanted);
        match (position(key), position(target)) {
            (Some(from), Some(to)) if from != to => {
                let moved = self.favorites.remove(from);
                self.favorites.insert(to, moved);
                true
            }
            _ => false,
        }
    }

    /// Toggles favourite status for `key` (inserts at front when adding; returns new `is_favorite` state).
    pub fn toggle_favorite(&mut self, key: &str) -> bool {
        let clean = key.trim();
        if clean.is_empty() {
            return false;
        }
        if let Some(pos) = self.favorites.iter().position(|k| k == clean) {
            self.favorites.remove(pos);
            false
        } else {
            self.favorites.insert(0, clean.to_string());
            true
        }
    }

    /// Marks `key` as a favourite (idempotent, moves/keeps at front if newly added).
    pub fn add_favorite(&mut self, key: &str) {
        let clean = key.trim();
        if clean.is_empty() || self.is_favorite(clean) {
            return;
        }
        self.favorites.insert(0, clean.to_string());
    }

    /// Finds a saved preset by `id`.
    pub fn find(&self, id: &str) -> Option<&SavedPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// Returns `true` if a preset with `id` is already saved locally.
    pub fn contains(&self, id: &str) -> bool {
        self.presets.iter().any(|p| p.id == id)
    }
}

/// Loads `saved-presets.json` from `data_dir`, falling back safely to an empty store
/// if the file is missing, unreadable, or contains corrupt JSON.
pub fn load_saved_presets_from(data_dir: &Path) -> SavedPresetsStore {
    let path = saved_presets_path_in(data_dir);
    let Ok(raw) = fs::read_to_string(path) else {
        return SavedPresetsStore::default();
    };
    let clean_raw = raw.trim_start_matches('\u{feff}');
    let mut store = serde_json::from_str::<SavedPresetsStore>(clean_raw).unwrap_or_default();
    store.presets = store
        .presets
        .into_iter()
        .map(SavedPreset::sanitized)
        .filter(|p| !p.id.is_empty())
        .collect();
    if let Some(ref active_id) = store.active_saved_id {
        let in_saved = store.presets.iter().any(|p| p.id == *active_id);
        let in_official = find_official_game_preset(active_id).is_some();
        if !in_saved && !in_official {
            store.active_saved_id = None;
        }
    }
    // Deduplicate & prune any orphan favourite keys whose preset no longer exists
    let mut seen = Vec::with_capacity(store.favorites.len());
    for raw_key in store.favorites.drain(..) {
        let k = raw_key.trim().to_string();
        if k.is_empty() || seen.iter().any(|x| x == &k) {
            continue;
        }
        let valid = parse_hardware_favorite_key(&k).is_some()
            || store.presets.iter().any(|p| p.id == k)
            || find_official_game_preset(&k).is_some();
        if valid {
            seen.push(k);
        }
    }
    store.favorites = seen;
    store.preferences = store.preferences.sanitized();
    // Keep top-level `language` (v2.0.0 a3f24cc) and `preferences.language` seamlessly in sync.
    if store.preferences.language.is_none() && store.language.is_some() {
        store.preferences.language = store.language;
    } else if store.language.is_none() && store.preferences.language.is_some() {
        store.language = store.preferences.language;
    }
    store
}

/// Persists `SavedPresetsStore` as pretty-printed JSON to `saved-presets.json`.
pub fn save_saved_presets_to(data_dir: &Path, store: &SavedPresetsStore) -> Result<(), HidError> {
    let path = saved_presets_path_in(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peq::FilterType;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("moondrop_saved_{label}_{nanos}"))
    }

    fn sample_preset(id: &str, title: &str) -> SavedPreset {
        let mut bands = default_flat_bands();
        bands[0].frequency = 120;
        bands[0].gain = 3.5;
        bands[0].q = 1.4;
        bands[0].filter_type = FilterType::LowShelf;
        SavedPreset {
            id: id.to_string(),
            title: title.to_string(),
            author: "MOONDROP".to_string(),
            desc: "Tactical FPS tuning".to_string(),
            source: "Official".to_string(),
            tags: vec!["FPS".to_string(), "Delta Force".to_string()],
            bands: bands.to_vec(),
        }
    }

    #[test]
    fn saved_presets_store_upsert_deduplicates_and_removes() {
        let mut store = SavedPresetsStore::default();
        store.upsert(sample_preset("uuid-1", "Delta Force"));
        store.upsert(sample_preset("uuid-2", "HiFi Vocal"));
        assert_eq!(store.presets.len(), 2);
        assert_eq!(store.presets[0].id, "uuid-2");

        // Re-upserting existing ID updates and moves it to front without duplicating
        store.upsert(sample_preset("uuid-1", "Delta Force v2"));
        assert_eq!(store.presets.len(), 2);
        assert_eq!(store.presets[0].id, "uuid-1");
        assert_eq!(store.presets[0].title, "Delta Force v2");

        store.active_saved_id = Some("uuid-1".to_string());
        assert!(store.remove("uuid-1"));
        assert_eq!(store.presets.len(), 1);
        assert_eq!(store.active_saved_id, None);
    }

    #[test]
    fn saved_presets_persistence_round_trips_and_recovers_from_corrupt_json() {
        let dir = unique_temp_dir("roundtrip");
        let mut store = SavedPresetsStore::default();
        store.upsert(sample_preset("uuid-df", "Delta Force"));
        store.active_saved_id = Some("uuid-df".to_string());

        save_saved_presets_to(&dir, &store).unwrap();
        let loaded = load_saved_presets_from(&dir);
        assert_eq!(loaded, store);
        assert_eq!(loaded.presets[0].bands.len(), RAYS_PEQ_BAND_COUNT);

        // Corrupt JSON falls back cleanly
        fs::write(saved_presets_path_in(&dir), "{ broken json").unwrap();
        let recovered = load_saved_presets_from(&dir);
        assert_eq!(recovered, SavedPresetsStore::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_official_game_presets_parse_all_twelve_with_eight_bands() {
        let list = official_game_presets();
        assert_eq!(list.len(), 12);
        assert!(list.iter().any(|p| p.title.contains("Valorant")));
        assert!(list.iter().any(|p| p.title.contains("CS2")));
        assert!(list.iter().any(|p| p.title.contains("Delta Force")));
        assert!(list.iter().any(|p| p.title.contains("Apex Legends")));
        for preset in &list {
            assert_eq!(preset.bands.len(), RAYS_PEQ_BAND_COUNT);
            assert!(!preset.id.is_empty());
            assert!(!preset.title.is_empty());
        }
    }

    #[test]
    fn favorites_can_be_reordered_in_both_directions() {
        let order = |s: &SavedPresetsStore| s.favorites.join(" ");
        let mut store = SavedPresetsStore {
            favorites: ["a", "b", "c", "d"].map(String::from).to_vec(),
            ..Default::default()
        };
        assert!(store.move_favorite("a", "c"));
        assert_eq!(order(&store), "b c a d");
        assert!(store.move_favorite("d", "b"));
        assert_eq!(order(&store), "d b c a");
        assert!(!store.move_favorite("b", "b"));
        assert!(!store.move_favorite("b", "missing"));
        assert_eq!(order(&store), "d b c a");
    }

    #[test]
    fn favorites_toggle_persist_and_prune_on_remove() {
        let dir = unique_temp_dir("favorites");
        let mut store = SavedPresetsStore::default();
        store.upsert(sample_preset("uuid-custom", "My Tuning"));

        let hw_key = hardware_favorite_key(3);
        assert_eq!(parse_hardware_favorite_key(&hw_key), Some(3));
        assert!(store.toggle_favorite(&hw_key));
        assert!(store.toggle_favorite("uuid-custom"));
        assert!(store.toggle_favorite("b51c5482-fb0f-4ebc-b60c-35b7bd5f6e33")); // Official Valorant
        assert!(store.is_favorite(&hw_key));
        assert!(store.is_favorite("uuid-custom"));

        save_saved_presets_to(&dir, &store).unwrap();
        let mut loaded = load_saved_presets_from(&dir);
        assert_eq!(loaded.favorites.len(), 3);

        // Removing a saved preset also prunes its favourite entry
        assert!(loaded.remove("uuid-custom"));
        assert!(!loaded.is_favorite("uuid-custom"));

        // Toggling an existing favourite removes it
        assert!(!loaded.toggle_favorite(&hw_key));
        assert!(!loaded.is_favorite(&hw_key));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_collapsed_defaults_false_for_legacy_json_and_persists() {
        let dir = unique_temp_dir("sidebar_pref");
        fs::create_dir_all(&dir).unwrap();
        // Legacy saved-presets.json without sidebarCollapsed field must deserialize cleanly
        fs::write(
            saved_presets_path_in(&dir),
            r#"{"presets":[],"favorites":["hw:0"]}"#,
        )
        .unwrap();
        let mut loaded = load_saved_presets_from(&dir);
        assert!(!loaded.sidebar_collapsed);
        assert_eq!(loaded.favorites, vec!["hw:0"]);

        loaded.sidebar_collapsed = true;
        loaded.language = Some(Language::ZhHant);
        save_saved_presets_to(&dir, &loaded).unwrap();
        let reloaded = load_saved_presets_from(&dir);
        assert!(reloaded.sidebar_collapsed);
        assert_eq!(reloaded.language, Some(Language::ZhHant));
        assert_eq!(reloaded.preferences.language, Some(Language::ZhHant));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_default_cleanly_for_legacy_json_and_round_trip() {
        let dir = unique_temp_dir("prefs_roundtrip");
        fs::create_dir_all(&dir).unwrap();
        // Legacy saved-presets.json with top-level language (a3f24cc) and unknown legacy field
        fs::write(
            saved_presets_path_in(&dir),
            r#"{"presets":[],"favorites":["hw:0"],"sidebarCollapsed":false,"language":"ja","legacyUnknown":123}"#,
        )
        .unwrap();
        let mut loaded = load_saved_presets_from(&dir);
        assert_eq!(loaded.language, Some(Language::Ja));
        assert_eq!(loaded.preferences.language, Some(Language::Ja));
        assert!(loaded.preferences.animations_enabled);
        assert!(loaded.preferences.auto_pre_gain_enabled);
        assert!(loaded.preferences.game_switch_toast_enabled);
        assert_eq!(loaded.preferences.default_tab, DefaultTab::Presets);
        assert_eq!(loaded.preferences.game_poll_interval_secs, 3);

        loaded.preferences.language = Some(Language::ZhHant);
        loaded.language = Some(Language::ZhHant);
        loaded.preferences.animations_enabled = false;
        loaded.preferences.default_tab = DefaultTab::CustomEq;
        loaded.preferences.auto_pre_gain_enabled = false;
        loaded.preferences.game_poll_interval_secs = 10;
        loaded.preferences.game_switch_toast_enabled = false;
        save_saved_presets_to(&dir, &loaded).unwrap();

        let reloaded = load_saved_presets_from(&dir);
        assert_eq!(reloaded.preferences, loaded.preferences);

        assert_eq!(normalize_game_poll_interval_secs(0), 2);
        assert_eq!(normalize_game_poll_interval_secs(2), 2);
        assert_eq!(normalize_game_poll_interval_secs(3), 3);
        assert_eq!(normalize_game_poll_interval_secs(5), 5);
        assert_eq!(normalize_game_poll_interval_secs(10), 10);
        assert_eq!(normalize_game_poll_interval_secs(99), 10);

        let _ = fs::remove_dir_all(&dir);
    }
}
