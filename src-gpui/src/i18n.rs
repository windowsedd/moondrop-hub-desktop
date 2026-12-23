use serde::{Deserialize, Serialize};

/// Supported UI display languages for MOONDROP Hub Desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    En,
    #[serde(alias = "zh-CN", alias = "zh_CN")]
    ZhHans,
    #[serde(alias = "zh-TW", alias = "zh_TW")]
    ZhHant,
    #[serde(alias = "ja-JP", alias = "ja_JP")]
    Ja,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::En, Self::ZhHans, Self::ZhHant, Self::Ja];

    /// Native display label shown in the Settings language selector.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::Ja => "日本語",
        }
    }

    /// Compact badge label for the top bar quick language toggle.
    pub fn short_code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::ZhHans => "简",
            Self::ZhHant => "繁",
            Self::Ja => "日",
        }
    }

    /// Canonical BCP-47 tag for diagnostics and element IDs.
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhHans => "zh-hans",
            Self::ZhHant => "zh-hant",
            Self::Ja => "ja",
        }
    }

    /// Cycles to the next supported language (`En -> ZhHans -> ZhHant -> Ja -> En`).
    pub fn next(self) -> Self {
        match self {
            Self::En => Self::ZhHans,
            Self::ZhHans => Self::ZhHant,
            Self::ZhHant => Self::Ja,
            Self::Ja => Self::En,
        }
    }

    /// Parses a BCP-47 / POSIX locale tag (e.g. `"zh-TW"`, `"zh_CN.UTF-8"`, `"ja-JP"`, `"en-US"`)
    /// into the closest supported `Language`.
    pub fn from_locale_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase().replace('_', "-");
        if lower.starts_with("zh") {
            if lower.contains("hant")
                || lower.contains("-tw")
                || lower.contains("-hk")
                || lower.contains("-mo")
            {
                return Self::ZhHant;
            }
            return Self::ZhHans;
        }
        if lower.starts_with("ja") {
            return Self::Ja;
        }
        Self::En
    }

    /// Returns the static string table for this language.
    pub fn strings(self) -> &'static Strings {
        match self {
            Self::En => &EN,
            Self::ZhHans => &ZH_HANS,
            Self::ZhHant => &ZH_HANT,
            Self::Ja => &JA,
        }
    }

    /// Formats the backup card summary line in the active language.
    pub fn format_settings_backup_desc(self, favs: usize, saved: usize, rules: usize) -> String {
        match self {
            Self::En => format!(
                "Export or import Custom EQ, {favs} favourites, {saved} saved presets, {rules} game rules, and preferences as JSON"
            ),
            Self::ZhHans => format!(
                "以 JSON 导出或导入自定义 EQ、{favs} 个收藏、{saved} 个已存预设、{rules} 条游戏规则与偏好设置"
            ),
            Self::ZhHant => format!(
                "以 JSON 匯出或匯入自訂 EQ、{favs} 個收藏、{saved} 個已存預設、{rules} 條遊戲規則與偏好設定"
            ),
            Self::Ja => format!(
                "カスタム EQ・お気に入り {favs} 件・保存プリセット {saved} 件・ゲームルール {rules} 件・環境設定を JSON で入出力"
            ),
        }
    }

    /// Formats the toast shown when the default startup page is changed.
    pub fn format_toast_default_tab(self, tab_label: &str) -> String {
        match self {
            Self::En => format!("Default startup page set to {tab_label}"),
            Self::ZhHans => format!("默认启动页面已设为「{tab_label}」"),
            Self::ZhHant => format!("預設啟動頁面已設為「{tab_label}」"),
            Self::Ja => format!("起動時の初期ページを「{tab_label}」に設定しました"),
        }
    }

    /// Formats the toast shown when the Auto Game polling interval is updated.
    pub fn format_toast_game_interval(self, secs: u64) -> String {
        match self {
            Self::En => format!("Game detection interval set to {secs}s"),
            Self::ZhHans => format!("游戏检测间隔已设为 {secs} 秒"),
            Self::ZhHant => format!("遊戲偵測間隔已設為 {secs} 秒"),
            Self::Ja => format!("ゲーム検出間隔を {secs} 秒に設定しました"),
        }
    }

    /// Formats the Auto Game Mode live switch / revert notification toast.
    pub fn format_toast_game_switched(
        self,
        game_name: Option<&str>,
        target_name: &str,
        reverted: bool,
    ) -> String {
        if reverted {
            match self {
                Self::En => format!("Game exited — reverted EQ to {target_name}"),
                Self::ZhHans => format!("游戏已退出 — EQ 已恢复为 {target_name}"),
                Self::ZhHant => format!("遊戲已結束 — EQ 已還原為 {target_name}"),
                Self::Ja => format!("ゲーム終了 — EQ を {target_name} に戻しました"),
            }
        } else {
            let game = game_name.unwrap_or("Game");
            match self {
                Self::En => format!("Auto Game ({game}) → switched EQ to {target_name}"),
                Self::ZhHans => format!("自动游戏（{game}）→ EQ 已切换至 {target_name}"),
                Self::ZhHant => format!("自動遊戲（{game}）→ EQ 已切換至 {target_name}"),
                Self::Ja => format!("自動ゲーム（{game}）→ EQ を {target_name} に切替"),
            }
        }
    }
}

/// Detects the current OS user locale cleanly with safe fallback to English.
pub fn detect_system_language() -> Language {
    #[cfg(target_os = "windows")]
    {
        extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let tag = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            return Language::from_locale_tag(&tag);
        }
    }

    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if !val.trim().is_empty() {
                return Language::from_locale_tag(&val);
            }
        }
    }
    Language::En
}

/// Complete compile-time-checked UI string table for a single locale.
#[derive(Debug, Clone, Copy)]
pub struct Strings {
    // Navigation & Shell
    pub nav_presets: &'static str,
    pub nav_peq: &'static str,
    pub nav_community: &'static str,
    pub nav_game_mode: &'static str,
    pub nav_settings: &'static str,
    pub offline_local_mode: &'static str,
    pub quick_access: &'static str,
    pub quick_access_empty: &'static str,
    pub open_web_hub: &'static str,
    pub web_hub_backup: &'static str,
    pub dac_output_gain: &'static str,
    pub no_device: &'static str,

    // Presets (Home) View
    pub presets_title: &'static str,
    pub presets_search_placeholder: &'static str,
    pub stat_active_eq: &'static str,
    pub stat_dac_gain: &'static str,
    pub stat_auto_game_rules: &'static str,
    pub custom_peq_slot_meta: &'static str,
    pub onboard_hardware: &'static str,
    pub connect_rays_usb: &'static str,
    pub offline: &'static str,
    pub usb_hid_live_output: &'static str,
    pub headroom_range: &'static str,
    pub monitoring_active: &'static str,
    pub auto_detect_paused: &'static str,
    pub pinned_favourites: &'static str,
    pub synced_with_tray: &'static str,
    pub pinned_favourites_empty: &'static str,
    pub hardware_modes: &'static str,
    pub open_custom_eq: &'static str,
    pub custom_peq_active_arrow: &'static str,
    pub active_badge: &'static str,
    pub direct_badge: &'static str,
    pub official_game_tunings: &'static str,
    pub auto_pre_gain_note: &'static str,
    pub auto_pre_gain_off_note: &'static str,
    pub saved_website_presets: &'static str,
    pub browse_community: &'static str,
    pub saved_presets_empty: &'static str,
    pub clear_search: &'static str,
    pub search_hint: &'static str,
    pub count_presets_suffix: &'static str,
    pub count_offline_suffix: &'static str,
    pub count_matched_suffix: &'static str,
    pub count_match_singular: &'static str,
    pub count_match_plural: &'static str,

    // Hardware preset titles & subtitles
    pub hw_default_title: &'static str,
    pub hw_default_sub: &'static str,
    pub hw_fps1_title: &'static str,
    pub hw_fps1_sub: &'static str,
    pub hw_fps2_title: &'static str,
    pub hw_fps2_sub: &'static str,
    pub hw_music_title: &'static str,
    pub hw_music_sub: &'static str,
    pub hw_cinema_title: &'static str,
    pub hw_cinema_sub: &'static str,

    // Custom EQ (PEQ) View
    pub peq_title: &'static str,
    pub peq_comparing_flat: &'static str,
    pub peq_unsaved: &'static str,
    pub peq_synced: &'static str,
    pub peq_local_profile: &'static str,
    pub peq_slot_a: &'static str,
    pub peq_slot_b: &'static str,
    pub peq_undo: &'static str,
    pub peq_redo: &'static str,
    pub peq_write_config: &'static str,
    pub peq_fr_response: &'static str,
    pub peq_active_custom_a: &'static str,
    pub peq_mode_fr_eq: &'static str,
    pub peq_mode_delta: &'static str,
    pub peq_line_equalized: &'static str,
    pub peq_line_original: &'static str,
    pub peq_line_target: &'static str,
    pub peq_line_delta: &'static str,
    pub peq_line_bands: &'static str,
    pub peq_target_label: &'static str,
    pub peq_faders_title: &'static str,
    pub peq_faders_hint: &'static str,
    pub peq_pre_gain_title: &'static str,
    pub peq_auto: &'static str,
    pub peq_backup_label: &'static str,
    pub peq_export_json: &'static str,
    pub peq_import_json: &'static str,
    pub peq_save_placeholder: &'static str,
    pub peq_save_preset: &'static str,

    // Community View
    pub community_title: &'static str,
    pub community_subtitle: &'static str,
    pub community_refresh: &'static str,
    pub community_sort_label: &'static str,
    pub community_search_placeholder: &'static str,
    pub community_search_btn: &'static str,
    pub community_retry: &'static str,
    pub community_empty: &'static str,
    pub community_no_desc: &'static str,
    pub community_prev: &'static str,
    pub community_next: &'static str,
    pub community_saved: &'static str,
    pub community_save: &'static str,
    pub community_apply_flash: &'static str,
    pub community_load_peq: &'static str,
    pub community_src_shared: &'static str,
    pub community_src_official: &'static str,
    pub community_sort_downloads: &'static str,
    pub community_sort_likes: &'static str,
    pub community_sort_favorites: &'static str,

    // Auto Game Mode View
    pub game_title: &'static str,
    pub game_subtitle: &'static str,
    pub game_master_switch: &'static str,
    pub game_revert_switch: &'static str,
    pub game_exit_preset: &'static str,
    pub game_assign_title: &'static str,
    pub game_show_running: &'static str,
    pub game_exe_placeholder: &'static str,
    pub game_display_placeholder: &'static str,
    pub game_search_placeholder: &'static str,
    pub game_assign_btn: &'static str,
    pub game_rules_title: &'static str,
    pub game_clear_all: &'static str,
    pub game_rules_empty: &'static str,
    pub game_rules_no_match: &'static str,
    pub game_active_none: &'static str,
    pub game_rescan: &'static str,
    pub game_no_procs: &'static str,
    pub game_edit: &'static str,
    pub game_delete: &'static str,

    // Settings View (Expanded 6-Card 1Terminal Settings Center)
    pub settings_title: &'static str,
    pub settings_lang_appearance_title: &'static str,
    pub settings_lang_appearance_desc: &'static str,
    pub settings_lang_title: &'static str,
    pub settings_lang_desc: &'static str,
    pub settings_animations_title: &'static str,
    pub settings_animations_desc: &'static str,
    pub settings_sidebar_collapsed_title: &'static str,
    pub settings_sidebar_collapsed_desc: &'static str,
    pub settings_startup_tray_title: &'static str,
    pub settings_startup_tray_desc: &'static str,
    pub settings_autostart_title: &'static str,
    pub settings_autostart_desc: &'static str,
    pub settings_lightweight_title: &'static str,
    pub settings_lightweight_desc: &'static str,
    pub settings_default_page_title: &'static str,
    pub settings_default_page_desc: &'static str,
    pub settings_audio_game_title: &'static str,
    pub settings_audio_game_desc: &'static str,
    pub settings_auto_pre_gain_title: &'static str,
    pub settings_auto_pre_gain_desc: &'static str,
    pub settings_game_interval_title: &'static str,
    pub settings_game_interval_desc: &'static str,
    pub settings_game_toast_title: &'static str,
    pub settings_game_toast_desc: &'static str,
    pub settings_backup_title: &'static str,
    pub settings_backup_card_desc: &'static str,
    pub settings_backup_row_title: &'static str,
    pub settings_import_backup: &'static str,
    pub settings_export_backup: &'static str,
    pub settings_config_folder_title: &'static str,
    pub settings_open_config_folder: &'static str,
    pub settings_reset_prefs_title: &'static str,
    pub settings_reset_prefs_desc: &'static str,
    pub settings_reset_defaults_btn: &'static str,
    pub settings_confirm_reset_btn: &'static str,
    pub settings_cancel_btn: &'static str,
    pub settings_icon_title: &'static str,
    pub settings_icon_desc: &'static str,
    pub settings_reset_default: &'static str,
    pub settings_apply_tray: &'static str,
    pub settings_badge_shape: &'static str,
    pub settings_fg_glyph: &'static str,
    pub settings_badge_text: &'static str,
    pub settings_badge_text_hint: &'static str,
    pub settings_accent_color: &'static str,
    pub settings_live_preview: &'static str,
    pub shape_circle: &'static str,
    pub shape_squircle: &'static str,
    pub shape_clear: &'static str,
    pub glyph_iem: &'static str,
    pub glyph_bolt: &'static str,
    pub glyph_eq: &'static str,
    pub glyph_text: &'static str,
    pub settings_about_title: &'static str,
    pub settings_about_desc: &'static str,
    pub about_app_version: &'static str,
    pub about_engine: &'static str,
    pub about_device_firmware: &'static str,
    pub about_usb_id: &'static str,
    pub about_config_path: &'static str,

    // Tray Popover
    pub tray_tab_presets: &'static str,
    pub tray_tab_auto_game: &'static str,
    pub tray_tab_gain: &'static str,
    pub tray_tab_icon: &'static str,
    pub tray_open_hub: &'static str,
    pub tray_quit: &'static str,

    // Common & Settings Toasts
    pub toast_device_synced: &'static str,
    pub toast_no_device: &'static str,
    pub toast_language_updated: &'static str,
    pub toast_animations_on: &'static str,
    pub toast_animations_off: &'static str,
    pub toast_autostart_on: &'static str,
    pub toast_autostart_off: &'static str,
    pub toast_lightweight_on: &'static str,
    pub toast_lightweight_off: &'static str,
    pub toast_auto_pre_gain_on: &'static str,
    pub toast_auto_pre_gain_off: &'static str,
    pub toast_game_toast_on: &'static str,
    pub toast_game_toast_off: &'static str,
    pub toast_opened_config_folder: &'static str,
    pub toast_prefs_reset: &'static str,
    pub toast_icon_applied: &'static str,
    pub toast_icon_reset: &'static str,
}

impl Strings {
    pub fn hw_title(&self, index: u8, fallback: &'static str) -> &'static str {
        match index {
            0 => self.hw_default_title,
            3 => self.hw_fps1_title,
            4 => self.hw_fps2_title,
            1 => self.hw_music_title,
            2 => self.hw_cinema_title,
            _ => fallback,
        }
    }

    pub fn hw_subtitle(&self, index: u8, fallback: &'static str) -> &'static str {
        match index {
            0 => self.hw_default_sub,
            3 => self.hw_fps1_sub,
            4 => self.hw_fps2_sub,
            1 => self.hw_music_sub,
            2 => self.hw_cinema_sub,
            _ => fallback,
        }
    }
}

pub static EN: Strings = Strings {
    nav_presets: "Presets",
    nav_peq: "Custom EQ",
    nav_community: "Community",
    nav_game_mode: "Auto Game",
    nav_settings: "Settings",
    offline_local_mode: "Offline · Local Mode",
    quick_access: "Quick Access",
    quick_access_empty: "Pinned presets & active games appear here",
    open_web_hub: "Open Web Hub",
    web_hub_backup: "Web Hub Backup",
    dac_output_gain: "DAC Output Gain",
    no_device: "No device",

    presets_title: "Presets",
    presets_search_placeholder: "Filter presets, games, or tags… (Ctrl+F)",
    stat_active_eq: "Active EQ",
    stat_dac_gain: "DAC Output Gain",
    stat_auto_game_rules: "Auto Game Rules",
    custom_peq_slot_meta: "Slot 7 · Custom PEQ",
    onboard_hardware: "Onboard Hardware",
    connect_rays_usb: "Connect Rays USB-C",
    offline: "Offline",
    usb_hid_live_output: "USB-HID live output",
    headroom_range: "Headroom · -18 to 0 dB",
    monitoring_active: "Monitoring active",
    auto_detect_paused: "Auto-detect paused",
    pinned_favourites: "Pinned Favourites",
    synced_with_tray: "Synced with System Tray",
    pinned_favourites_empty: "Star any preset below to pin it here and to the System Tray",
    hardware_modes: "Hardware Modes",
    open_custom_eq: "Open Custom EQ",
    custom_peq_active_arrow: "Custom PEQ Active →",
    active_badge: "Active",
    direct_badge: "Direct",
    official_game_tunings: "Official Game Tunings",
    auto_pre_gain_note: "Auto Pre-Gain anti-clipping",
    auto_pre_gain_off_note: "Auto Pre-Gain off",
    saved_website_presets: "Saved Website Presets",
    browse_community: "+ Browse Community",
    saved_presets_empty: "No saved community presets yet. Open Community to save tunings offline.",
    clear_search: "Clear search",
    search_hint: "Try a game title (Valorant, CS2, Apex), mode (FPS, Music), or tag.",
    count_presets_suffix: "presets",
    count_offline_suffix: "offline",
    count_matched_suffix: "matched",
    count_match_singular: "match",
    count_match_plural: "matches",

    hw_default_title: "Default Tuning",
    hw_default_sub: "MOONDROP Reference",
    hw_fps1_title: "FPS Footsteps I",
    hw_fps1_sub: "CS2 / Valorant / R6",
    hw_fps2_title: "FPS Tactical II",
    hw_fps2_sub: "Apex / Overwatch / CoD",
    hw_music_title: "Music & Rhythm",
    hw_music_sub: "osu! / Rhythm Game",
    hw_cinema_title: "Triple-A Cinema",
    hw_cinema_sub: "Cyberpunk / Elden Ring / Wukong",

    peq_title: "Custom EQ",
    peq_comparing_flat: "Comparing: Flat (B)",
    peq_unsaved: "Unsaved Changes",
    peq_synced: "Synced with Device",
    peq_local_profile: "Local Profile",
    peq_slot_a: "A: Custom",
    peq_slot_b: "B: Flat",
    peq_undo: "↶ Undo",
    peq_redo: "↷ Redo",
    peq_write_config: "Write Config",
    peq_fr_response: "B&K 5128 FR Response",
    peq_active_custom_a: "Active: Custom (A)",
    peq_mode_fr_eq: "FR + EQ Lines",
    peq_mode_delta: "PEQ Delta Only",
    peq_line_equalized: "Equalized",
    peq_line_original: "Original FR",
    peq_line_target: "Target",
    peq_line_delta: "PEQ Delta",
    peq_line_bands: "Band Bells",
    peq_target_label: "Target:",
    peq_faders_title: "8-Band Parametric Faders (B1 – B8)",
    peq_faders_hint: "Drag vertical faders or scroll mouse wheel on Gain / Freq / Q",
    peq_pre_gain_title: "PEQ Pre-Gain",
    peq_auto: "Auto",
    peq_backup_label: "Settings & EQ Backup:",
    peq_export_json: "Export JSON",
    peq_import_json: "Import JSON",
    peq_save_placeholder: "Save current EQ as...",
    peq_save_preset: "Save Preset",

    community_title: "Community Shared Configs",
    community_subtitle: "Browse user-published MOONDROP PEQ configs — preview in the PEQ editor or flash directly to your device",
    community_refresh: "Refresh",
    community_sort_label: "Sort:",
    community_search_placeholder: "Search presets...",
    community_search_btn: "Search",
    community_retry: "Retry",
    community_empty: "No community presets found for this query.",
    community_no_desc: "No description provided.",
    community_prev: "← Previous",
    community_next: "Next →",
    community_saved: "Saved ✓",
    community_save: "+ Save",
    community_apply_flash: "Apply & Flash",
    community_load_peq: "Load to PEQ",
    community_src_shared: "User Shared",
    community_src_official: "Official",
    community_sort_downloads: "Downloads",
    community_sort_likes: "Likes",
    community_sort_favorites: "Favorites",

    game_title: "Auto-Detect Game Mode",
    game_subtitle: "Only switches EQ for games you explicitly assign below",
    game_master_switch: "Auto-Detect Game Mode",
    game_revert_switch: "Revert to Default on Exit",
    game_exit_preset: "Exit Preset:",
    game_assign_title: "Assign Game → EQ",
    game_show_running: "Running .exe",
    game_exe_placeholder: "e.g. cs2.exe or full path",
    game_display_placeholder: "Display name (optional)",
    game_search_placeholder: "Search rules or .exe...",
    game_assign_btn: "Assign Rule",
    game_rules_title: "Game Rules",
    game_clear_all: "Clear All",
    game_rules_empty: "No games assigned yet — pick a running .exe or quick-fill a game above, choose any EQ preset, and click Assign Rule.",
    game_rules_no_match: "No game rules match your filter.",
    game_active_none: "Active Game: None (Monitoring)",
    game_rescan: "Rescan",
    game_no_procs: "No matching running processes found.",
    game_edit: "Edit",
    game_delete: "Delete",

    settings_title: "Settings",
    settings_lang_appearance_title: "Language & Appearance",
    settings_lang_appearance_desc: "Display language, motion feel, and sidebar layout",
    settings_lang_title: "Interface Language",
    settings_lang_desc: "Switches all screens, tray popover, and notifications live without restarting",
    settings_animations_title: "UX Animations",
    settings_animations_desc: "Smooth curve morphing and panel transitions (also respects Windows reduced motion)",
    settings_sidebar_collapsed_title: "Start with Sidebar Collapsed",
    settings_sidebar_collapsed_desc: "Keep the left sidebar collapsed for a wider workspace (live-synced with top-left toggle)",
    settings_startup_tray_title: "Startup & System Tray",
    settings_startup_tray_desc: "Windows sign-in integration, tray lifecycle, and initial screen",
    settings_autostart_title: "Start with Windows (Minimized)",
    settings_autostart_desc: "Launches quietly to the system tray on Windows sign-in (--minimized)",
    settings_lightweight_title: "Lightweight Mode (Hide to Tray on Close)",
    settings_lightweight_desc: "Closing the main window hides to the system tray instead of exiting",
    settings_default_page_title: "Default Startup Page",
    settings_default_page_desc: "Screen opened automatically when launching MOONDROP Hub",
    settings_audio_game_title: "Audio & Auto Game",
    settings_audio_game_desc: "Anti-clipping headroom scaling and background game watcher behavior",
    settings_auto_pre_gain_title: "Auto Pre-Gain Anti-Clipping",
    settings_auto_pre_gain_desc: "Automatically scales negative Pre-Gain headroom when applying game or community EQ",
    settings_game_interval_title: "Game Detection Interval",
    settings_game_interval_desc: "How often Auto Game Mode scans the foreground window and running games",
    settings_game_toast_title: "Game Switch Notifications",
    settings_game_toast_desc: "Show a toast notification whenever Auto Game Mode switches or reverts EQ",
    settings_backup_title: "Backup, Data & Maintenance",
    settings_backup_card_desc: "Portable JSON backups, local configuration directory, and safe preference reset",
    settings_backup_row_title: "JSON Backup & Restore",
    settings_import_backup: "Import Backup",
    settings_export_backup: "Export Backup",
    settings_config_folder_title: "Configuration Folder",
    settings_open_config_folder: "Open Config Folder",
    settings_reset_prefs_title: "Reset Preferences",
    settings_reset_prefs_desc: "Restores language, motion, startup, and audio preferences only — preserves presets, favourites, and game rules",
    settings_reset_defaults_btn: "Reset Defaults",
    settings_confirm_reset_btn: "Confirm Reset?",
    settings_cancel_btn: "Cancel",
    settings_icon_title: "Live Tray Icon Editor",
    settings_icon_desc: "Customize your 64×64 RGBA Windows system tray badge in real time",
    settings_reset_default: "Reset Default",
    settings_apply_tray: "Apply to Tray",
    settings_badge_shape: "Badge Shape",
    settings_fg_glyph: "Foreground Glyph",
    settings_badge_text: "Badge Text (max 3 chars)",
    settings_badge_text_hint: "Select Text glyph to display",
    settings_accent_color: "Accent Color",
    settings_live_preview: "64×64 Live Preview",
    shape_circle: "Circle",
    shape_squircle: "Squircle",
    shape_clear: "Clear",
    glyph_iem: "IEM",
    glyph_bolt: "Bolt",
    glyph_eq: "EQ",
    glyph_text: "Text",
    settings_about_title: "Device & About",
    settings_about_desc: "Application version, connected device metadata, and local storage",
    about_app_version: "App Version",
    about_engine: "Engine",
    about_device_firmware: "Device & Firmware",
    about_usb_id: "USB ID",
    about_config_path: "Config Path",

    tray_tab_presets: "Presets",
    tray_tab_auto_game: "Auto Game",
    tray_tab_gain: "Gain",
    tray_tab_icon: "Icon",
    tray_open_hub: "Open Hub",
    tray_quit: "Quit",

    toast_device_synced: "Device synced",
    toast_no_device: "No MOONDROP USB device detected",
    toast_language_updated: "Language updated",
    toast_animations_on: "UX Animations enabled",
    toast_animations_off: "UX Animations reduced (instant transitions)",
    toast_autostart_on: "Start with Windows (Minimized) enabled",
    toast_autostart_off: "Start with Windows disabled",
    toast_lightweight_on: "Lightweight Mode on: closing window hides to tray",
    toast_lightweight_off: "Lightweight Mode off: closing window exits app",
    toast_auto_pre_gain_on: "Auto Pre-Gain anti-clipping enabled",
    toast_auto_pre_gain_off: "Auto Pre-Gain anti-clipping disabled",
    toast_game_toast_on: "Game switch notifications enabled",
    toast_game_toast_off: "Game switch notifications muted",
    toast_opened_config_folder: "Opened configuration folder",
    toast_prefs_reset: "Preferences reset to defaults (presets, favourites & rules preserved)",
    toast_icon_applied: "Custom tray icon saved & applied",
    toast_icon_reset: "Restored default MOONDROP crescent tray icon",
};

pub static ZH_HANS: Strings = Strings {
    nav_presets: "预设",
    nav_peq: "自定义 EQ",
    nav_community: "社区调音",
    nav_game_mode: "自动游戏",
    nav_settings: "设置",
    offline_local_mode: "离线 · 本地模式",
    quick_access: "快速访问",
    quick_access_empty: "收藏的预设与运行中的游戏将显示于此",
    open_web_hub: "打开网页版 Hub",
    web_hub_backup: "网页版备用",
    dac_output_gain: "DAC 输出增益",
    no_device: "未连接设备",

    presets_title: "预设",
    presets_search_placeholder: "搜索预设、游戏或标签… (Ctrl+F)",
    stat_active_eq: "当前 EQ",
    stat_dac_gain: "DAC 输出增益",
    stat_auto_game_rules: "自动游戏规则",
    custom_peq_slot_meta: "槽位 7 · 自定义 PEQ",
    onboard_hardware: "板载硬件预设",
    connect_rays_usb: "请连接 Rays USB-C",
    offline: "未连接",
    usb_hid_live_output: "USB-HID 实时输出",
    headroom_range: "动态余量 · -18 至 0 dB",
    monitoring_active: "监听运行中",
    auto_detect_paused: "自动检测已暂停",
    pinned_favourites: "置顶收藏",
    synced_with_tray: "与系统托盘同步",
    pinned_favourites_empty: "点击下方任意预设的星标，即可置顶到此处及系统托盘",
    hardware_modes: "硬件预设模式",
    open_custom_eq: "打开自定义 EQ",
    custom_peq_active_arrow: "自定义 PEQ 生效中 →",
    active_badge: "当前",
    direct_badge: "直通",
    official_game_tunings: "官方游戏调音",
    auto_pre_gain_note: "自动防削波 Pre-Gain",
    auto_pre_gain_off_note: "自动前级已关闭",
    saved_website_presets: "已保存的社区预设",
    browse_community: "+ 浏览社区",
    saved_presets_empty: "尚未保存社区预设。前往「社区调音」点击保存即可离线使用。",
    clear_search: "清除搜索",
    search_hint: "试试搜索游戏名（Valorant、CS2、Apex）、模式或标签。",
    count_presets_suffix: "个预设",
    count_offline_suffix: "离线可用",
    count_matched_suffix: "项匹配",
    count_match_singular: "项匹配",
    count_match_plural: "项匹配",

    hw_default_title: "默认调音",
    hw_default_sub: "水月雨参考基准",
    hw_fps1_title: "FPS 脚步增强 I",
    hw_fps1_sub: "CS2 / Valorant / R6",
    hw_fps2_title: "FPS 战术定位 II",
    hw_fps2_sub: "Apex / Overwatch / CoD",
    hw_music_title: "音乐与音游",
    hw_music_sub: "osu! / 节奏音游",
    hw_cinema_title: "3A 大作影院",
    hw_cinema_sub: "赛博朋克 / 艾尔登法环 / 黑神话",

    peq_title: "自定义 EQ",
    peq_comparing_flat: "对比中：直通 (B)",
    peq_unsaved: "有未写入修改",
    peq_synced: "已与设备同步",
    peq_local_profile: "本地配置",
    peq_slot_a: "A: 自定义",
    peq_slot_b: "B: 直通",
    peq_undo: "↶ 撤销",
    peq_redo: "↷ 重做",
    peq_write_config: "写入设备",
    peq_fr_response: "B&K 5128 频响曲线",
    peq_active_custom_a: "当前：自定义 (A)",
    peq_mode_fr_eq: "频响 + EQ 曲线",
    peq_mode_delta: "仅 PEQ 增益差",
    peq_line_equalized: "均衡后",
    peq_line_original: "原始频响",
    peq_line_target: "目标曲线",
    peq_line_delta: "PEQ 差值",
    peq_line_bands: "单频段曲线",
    peq_target_label: "目标：",
    peq_faders_title: "8 段参量均衡推子 (B1 – B8)",
    peq_faders_hint: "拖动纵向推子，或在增益 / 频率 / Q 值上滚动鼠标滚轮微调",
    peq_pre_gain_title: "PEQ 前级增益",
    peq_auto: "自动",
    peq_backup_label: "配置与 EQ 备份：",
    peq_export_json: "导出 JSON",
    peq_import_json: "导入 JSON",
    peq_save_placeholder: "将当前 EQ 另存为…",
    peq_save_preset: "保存预设",

    community_title: "社区共享调音",
    community_subtitle: "浏览水月雨用户分享的 PEQ 方案 — 可载入编辑器预览或直接写入耳机",
    community_refresh: "刷新",
    community_sort_label: "排序：",
    community_search_placeholder: "搜索调音方案…",
    community_search_btn: "搜索",
    community_retry: "重试",
    community_empty: "未找到匹配的社区调音预设。",
    community_no_desc: "暂无简介。",
    community_prev: "← 上一页",
    community_next: "下一页 →",
    community_saved: "已保存 ✓",
    community_save: "+ 保存",
    community_apply_flash: "写入设备",
    community_load_peq: "载入 PEQ",
    community_src_shared: "用户分享",
    community_src_official: "官方推荐",
    community_sort_downloads: "下载量",
    community_sort_likes: "点赞数",
    community_sort_favorites: "收藏数",

    game_title: "自动游戏模式",
    game_subtitle: "仅在检测到下方已绑定的游戏进程时自动切换 EQ",
    game_master_switch: "启用自动游戏模式",
    game_revert_switch: "退出游戏后恢复默认",
    game_exit_preset: "退出恢复预设：",
    game_assign_title: "绑定游戏 → EQ",
    game_show_running: "运行中进程",
    game_exe_placeholder: "例如 cs2.exe 或完整路径",
    game_display_placeholder: "显示名称（可选）",
    game_search_placeholder: "搜索规则或 .exe…",
    game_assign_btn: "保存规则",
    game_rules_title: "已绑定规则",
    game_clear_all: "清空全部",
    game_rules_empty: "尚未绑定任何游戏 — 可选择运行中进程或点击上方快捷填充，选好 EQ 后保存规则。",
    game_rules_no_match: "没有符合筛选条件的游戏规则。",
    game_active_none: "当前游戏：无（监听中）",
    game_rescan: "重新扫描",
    game_no_procs: "未找到匹配的运行中进程。",
    game_edit: "编辑",
    game_delete: "删除",

    settings_title: "设置",
    settings_lang_appearance_title: "语言与外观",
    settings_lang_appearance_desc: "界面语言、动效过渡与侧边栏布局",
    settings_lang_title: "界面语言",
    settings_lang_desc: "立即切换所有界面、系统托盘弹窗与通知语言，无需重启",
    settings_animations_title: "界面动效",
    settings_animations_desc: "平滑曲线过渡与面板转场效果（同时遵循 Windows 减少动画设置）",
    settings_sidebar_collapsed_title: "启动时折叠左侧导航栏",
    settings_sidebar_collapsed_desc: "保持左侧导航栏折叠以获得更宽工作区（与左上角切换钮实时同步）",
    settings_startup_tray_title: "启动与系统托盘",
    settings_startup_tray_desc: "Windows 开机集成、后台驻留行为与默认启动页面",
    settings_autostart_title: "开机自启（最小化至托盘）",
    settings_autostart_desc: "登录 Windows 时静默启动到系统托盘 (--minimized)",
    settings_lightweight_title: "轻量模式（关闭时隐藏至托盘）",
    settings_lightweight_desc: "关闭主窗口时最小化到系统托盘而非直接退出",
    settings_default_page_title: "默认启动页面",
    settings_default_page_desc: "打开 MOONDROP Hub 主窗口时优先显示的页面",
    settings_audio_game_title: "音频与自动游戏模式",
    settings_audio_game_desc: "防削波前级增益策略与后台游戏检测轮询设置",
    settings_auto_pre_gain_title: "自动前级防削波",
    settings_auto_pre_gain_desc:
        "写入官方游戏调音或社区 EQ 时，自动计算并应用负前级增益避免数字削波",
    settings_game_interval_title: "游戏检测间隔",
    settings_game_interval_desc: "后台检测前台窗口与运行中游戏的轮询周期",
    settings_game_toast_title: "游戏切换通知",
    settings_game_toast_desc: "当自动游戏模式切换或恢复 EQ 预设时显示提示消息",
    settings_backup_title: "备份与数据维护",
    settings_backup_card_desc: "便携式 JSON 备份、本地配置目录与安全偏好重置",
    settings_backup_row_title: "配置文件备份与恢复",
    settings_import_backup: "导入备份",
    settings_export_backup: "导出备份",
    settings_config_folder_title: "配置文件目录",
    settings_open_config_folder: "打开配置文件夹",
    settings_reset_prefs_title: "重置偏好设置",
    settings_reset_prefs_desc:
        "仅恢复语言、动效、启动与音频偏好为默认值；已保存的预设、收藏与游戏规则均会保留",
    settings_reset_defaults_btn: "重置默认值",
    settings_confirm_reset_btn: "确认重置？",
    settings_cancel_btn: "取消",
    settings_icon_title: "实时托盘图标编辑器",
    settings_icon_desc: "实时自定义 64×64 RGBA Windows 系统托盘图标",
    settings_reset_default: "恢复默认",
    settings_apply_tray: "应用到托盘",
    settings_badge_shape: "图标底形",
    settings_fg_glyph: "前景图形",
    settings_badge_text: "徽章文字（最多 3 字符）",
    settings_badge_text_hint: "选择「文字」图形后生效",
    settings_accent_color: "强调色",
    settings_live_preview: "64×64 实时预览",
    shape_circle: "圆形",
    shape_squircle: "圆角矩形",
    shape_clear: "透明底",
    glyph_iem: "耳机",
    glyph_bolt: "闪电",
    glyph_eq: "波形",
    glyph_text: "文字",
    settings_about_title: "设备与关于",
    settings_about_desc: "应用版本、已连接硬件信息与本地配置路径",
    about_app_version: "应用版本",
    about_engine: "渲染引擎",
    about_device_firmware: "设备与固件",
    about_usb_id: "USB 识别码",
    about_config_path: "配置文件路径",

    tray_tab_presets: "预设",
    tray_tab_auto_game: "游戏",
    tray_tab_gain: "增益",
    tray_tab_icon: "图标",
    tray_open_hub: "打开主界面",
    tray_quit: "退出",

    toast_device_synced: "设备已同步",
    toast_no_device: "未检测到水月雨 USB 设备",
    toast_language_updated: "界面语言已切换",
    toast_animations_on: "已开启界面动效",
    toast_animations_off: "已减弱界面动效（即时切换）",
    toast_autostart_on: "已启用开机自启（最小化至托盘）",
    toast_autostart_off: "已关闭开机自启",
    toast_lightweight_on: "已开启轻量模式：关闭窗口时隐藏至托盘",
    toast_lightweight_off: "已关闭轻量模式：关闭窗口时直接退出",
    toast_auto_pre_gain_on: "已开启自动前级防削波",
    toast_auto_pre_gain_off: "已关闭自动前级防削波",
    toast_game_toast_on: "已开启游戏切换通知",
    toast_game_toast_off: "已静音游戏切换通知",
    toast_opened_config_folder: "已打开配置文件目录",
    toast_prefs_reset: "已重置偏好设置（已保留预设、收藏与游戏规则）",
    toast_icon_applied: "自定义托盘图标已保存并应用",
    toast_icon_reset: "已恢复水月雨默认弯月托盘图标",
};

pub static ZH_HANT: Strings = Strings {
    nav_presets: "預設",
    nav_peq: "自訂 EQ",
    nav_community: "社群調音",
    nav_game_mode: "自動遊戲",
    nav_settings: "設定",
    offline_local_mode: "離線 · 本機模式",
    quick_access: "快速存取",
    quick_access_empty: "釘選的預設與執行中的遊戲將顯示於此",
    open_web_hub: "開啟網頁版 Hub",
    web_hub_backup: "網頁版備用",
    dac_output_gain: "DAC 輸出增益",
    no_device: "未連線裝置",

    presets_title: "預設",
    presets_search_placeholder: "篩選預設、遊戲或標籤… (Ctrl+F)",
    stat_active_eq: "目前 EQ",
    stat_dac_gain: "DAC 輸出增益",
    stat_auto_game_rules: "自動遊戲規則",
    custom_peq_slot_meta: "插槽 7 · 自訂 PEQ",
    onboard_hardware: "板載硬體預設",
    connect_rays_usb: "請連接 Rays USB-C",
    offline: "離線",
    usb_hid_live_output: "USB-HID 即時輸出",
    headroom_range: "動態餘量 · -18 至 0 dB",
    monitoring_active: "監控執行中",
    auto_detect_paused: "自動偵測已暫停",
    pinned_favourites: "釘選收藏",
    synced_with_tray: "與系統匣同步",
    pinned_favourites_empty: "點擊下方任一預設的星號，即可釘選至此處與系統匣",
    hardware_modes: "硬體模式",
    open_custom_eq: "開啟自訂 EQ",
    custom_peq_active_arrow: "自訂 PEQ 啟用中 →",
    active_badge: "使用中",
    direct_badge: "直通",
    official_game_tunings: "官方遊戲調音",
    auto_pre_gain_note: "自動防削波 Pre-Gain",
    auto_pre_gain_off_note: "自動前級已關閉",
    saved_website_presets: "已儲存的社群預設",
    browse_community: "+ 瀏覽社群",
    saved_presets_empty: "尚未儲存社群預設。開啟「社群調音」即可儲存並離線套用。",
    clear_search: "清除搜尋",
    search_hint: "試著輸入遊戲名稱（Valorant、CS2、Apex）、模式或標籤。",
    count_presets_suffix: "組預設",
    count_offline_suffix: "離線可用",
    count_matched_suffix: "項符合",
    count_match_singular: "項符合",
    count_match_plural: "項符合",

    hw_default_title: "預設調音",
    hw_default_sub: "MOONDROP 參考基準",
    hw_fps1_title: "FPS 腳步增強 I",
    hw_fps1_sub: "CS2 / Valorant / R6",
    hw_fps2_title: "FPS 戰術定位 II",
    hw_fps2_sub: "Apex / Overwatch / CoD",
    hw_music_title: "音樂與節奏",
    hw_music_sub: "osu! / 節奏遊戲",
    hw_cinema_title: "3A 大作劇院",
    hw_cinema_sub: "電馭叛客 / 艾爾登法環 / 悟空",

    peq_title: "自訂 EQ",
    peq_comparing_flat: "比對中：直通 (B)",
    peq_unsaved: "有未寫入變更",
    peq_synced: "已與裝置同步",
    peq_local_profile: "本機設定檔",
    peq_slot_a: "A: 自訂",
    peq_slot_b: "B: 直通",
    peq_undo: "↶ 復原",
    peq_redo: "↷ 重做",
    peq_write_config: "寫入裝置",
    peq_fr_response: "B&K 5128 頻響曲線",
    peq_active_custom_a: "目前：自訂 (A)",
    peq_mode_fr_eq: "頻響 + EQ 曲線",
    peq_mode_delta: "僅 PEQ 增益差",
    peq_line_equalized: "等化後",
    peq_line_original: "原始頻響",
    peq_line_target: "目標曲線",
    peq_line_delta: "PEQ 差值",
    peq_line_bands: "單頻段曲線",
    peq_target_label: "目標：",
    peq_faders_title: "8 段參數等化推桿 (B1 – B8)",
    peq_faders_hint: "拖曳垂直推桿，或在增益 / 頻率 / Q 值上捲動滑鼠滾輪微調",
    peq_pre_gain_title: "PEQ 前級增益",
    peq_auto: "自動",
    peq_backup_label: "設定與 EQ 備份：",
    peq_export_json: "匯出 JSON",
    peq_import_json: "匯入 JSON",
    peq_save_placeholder: "將目前 EQ 另存為…",
    peq_save_preset: "儲存預設",

    community_title: "社群共享設定",
    community_subtitle: "瀏覽 MOONDROP 玩家分享的 PEQ 設定 — 可載入編輯器預覽或直接寫入裝置",
    community_refresh: "重新整理",
    community_sort_label: "排序：",
    community_search_placeholder: "搜尋調音設定…",
    community_search_btn: "搜尋",
    community_retry: "重試",
    community_empty: "找不到符合條件的社群調音預設。",
    community_no_desc: "未提供說明。",
    community_prev: "← 上一頁",
    community_next: "下一頁 →",
    community_saved: "已儲存 ✓",
    community_save: "+ 儲存",
    community_apply_flash: "寫入裝置",
    community_load_peq: "載入 PEQ",
    community_src_shared: "玩家分享",
    community_src_official: "官方推薦",
    community_sort_downloads: "下載數",
    community_sort_likes: "按讚數",
    community_sort_favorites: "收藏數",

    game_title: "自動偵測遊戲模式",
    game_subtitle: "僅在偵測到下方指定遊戲時自動切換 EQ",
    game_master_switch: "啟用自動遊戲模式",
    game_revert_switch: "結束遊戲後恢復預設",
    game_exit_preset: "離開恢復預設：",
    game_assign_title: "指派遊戲 → EQ",
    game_show_running: "執行中程式",
    game_exe_placeholder: "例如 cs2.exe 或完整路徑",
    game_display_placeholder: "顯示名稱（選填）",
    game_search_placeholder: "搜尋規則或 .exe…",
    game_assign_btn: "指派規則",
    game_rules_title: "遊戲規則",
    game_clear_all: "全部清除",
    game_rules_empty: "尚未指派任何遊戲 — 請挑選執行中程式或上方快速填入，選擇 EQ 後指派規則。",
    game_rules_no_match: "沒有符合篩選條件的遊戲規則。",
    game_active_none: "目前遊戲：無（監控中）",
    game_rescan: "重新掃描",
    game_no_procs: "找不到符合的執行中處理程序。",
    game_edit: "編輯",
    game_delete: "刪除",

    settings_title: "設定",
    settings_lang_appearance_title: "語言與外觀",
    settings_lang_appearance_desc: "介面語言、動態過渡與側邊欄版面配置",
    settings_lang_title: "介面語言",
    settings_lang_desc: "立即切換所有畫面、系統匣彈窗與通知語言，無需重啟",
    settings_animations_title: "介面動態效果",
    settings_animations_desc: "平滑曲線變形與面板轉場效果（同時遵循 Windows 減少動態設定）",
    settings_sidebar_collapsed_title: "啟動時收合左側導覽欄",
    settings_sidebar_collapsed_desc: "保持左側導覽欄收合以騰出更多工作區（與左上角切換鈕即時同步）",
    settings_startup_tray_title: "啟動與系統匣",
    settings_startup_tray_desc: "Windows 開機整合、背景常駐行為與啟動預設頁面",
    settings_autostart_title: "開機自動啟動（最小化至系統匣）",
    settings_autostart_desc: "登入 Windows 時靜默啟動至系統匣 (--minimized)",
    settings_lightweight_title: "輕量模式（關閉時隱藏至系統匣）",
    settings_lightweight_desc: "關閉主視窗時隱藏至系統匣而不直接結束程式",
    settings_default_page_title: "預設啟動頁面",
    settings_default_page_desc: "開啟 MOONDROP Hub 主視窗時優先顯示的頁面",
    settings_audio_game_title: "音訊與自動遊戲模式",
    settings_audio_game_desc: "防破音前級增益策略與背景遊戲偵測輪詢設定",
    settings_auto_pre_gain_title: "自動前級防破音",
    settings_auto_pre_gain_desc:
        "寫入官方遊戲調音或社群 EQ 時，自動計算並套用負前級增益避免數位削波",
    settings_game_interval_title: "遊戲偵測間隔",
    settings_game_interval_desc: "背景偵測前景視窗與執行中遊戲的輪詢週期",
    settings_game_toast_title: "遊戲切換通知",
    settings_game_toast_desc: "當自動遊戲模式切換或還原 EQ 預設時顯示提示訊息",
    settings_backup_title: "備份與資料維護",
    settings_backup_card_desc: "可攜式 JSON 備份、本機設定資料夾與安全偏好重設",
    settings_backup_row_title: "設定檔備份與還原",
    settings_import_backup: "匯入備份",
    settings_export_backup: "匯出備份",
    settings_config_folder_title: "設定檔資料夾",
    settings_open_config_folder: "開啟設定資料夾",
    settings_reset_prefs_title: "重設偏好設定",
    settings_reset_prefs_desc:
        "僅還原語言、動畫、啟動與音訊偏好為預設值；已儲存的預設、收藏與遊戲規則皆會保留",
    settings_reset_defaults_btn: "重設預設值",
    settings_confirm_reset_btn: "確定重設？",
    settings_cancel_btn: "取消",
    settings_icon_title: "即時系統匣圖示編輯器",
    settings_icon_desc: "即時自訂 64×64 RGBA Windows 系統匣圖示",
    settings_reset_default: "還原預設",
    settings_apply_tray: "套用至系統匣",
    settings_badge_shape: "徽章形狀",
    settings_fg_glyph: "前景圖樣",
    settings_badge_text: "徽章文字（最多 3 字元）",
    settings_badge_text_hint: "選擇「文字」圖樣時顯示",
    settings_accent_color: "強調色",
    settings_live_preview: "64×64 即時預覽",
    shape_circle: "圓形",
    shape_squircle: "圓角方形",
    shape_clear: "透明背景",
    glyph_iem: "耳機",
    glyph_bolt: "閃電",
    glyph_eq: "波形",
    glyph_text: "文字",
    settings_about_title: "裝置與關於",
    settings_about_desc: "應用程式版本、已連線硬體資訊與本機設定路徑",
    about_app_version: "應用程式版本",
    about_engine: "執行引擎",
    about_device_firmware: "裝置與韌體",
    about_usb_id: "USB 識別碼",
    about_config_path: "設定檔路徑",

    tray_tab_presets: "預設",
    tray_tab_auto_game: "遊戲",
    tray_tab_gain: "增益",
    tray_tab_icon: "圖示",
    tray_open_hub: "開啟主視窗",
    tray_quit: "結束",

    toast_device_synced: "裝置已同步",
    toast_no_device: "未偵測到 MOONDROP USB 裝置",
    toast_language_updated: "顯示語言已更新",
    toast_animations_on: "已開啟介面動態效果",
    toast_animations_off: "已減少介面動態效果（即時切換）",
    toast_autostart_on: "已啟用開機自動啟動（最小化至系統匣）",
    toast_autostart_off: "已關閉開機自動啟動",
    toast_lightweight_on: "已啟用輕量模式：關閉視窗時隱藏至系統匣",
    toast_lightweight_off: "已關閉輕量模式：關閉視窗時直接結束程式",
    toast_auto_pre_gain_on: "已開啟自動前級防破音",
    toast_auto_pre_gain_off: "已關閉自動前級防破音",
    toast_game_toast_on: "已開啟遊戲切換通知",
    toast_game_toast_off: "已靜音遊戲切換通知",
    toast_opened_config_folder: "已開啟設定檔資料夾",
    toast_prefs_reset: "已重設偏好設定（已保留預設、收藏與遊戲規則）",
    toast_icon_applied: "自訂系統匣圖示已儲存並套用",
    toast_icon_reset: "已還原 MOONDROP 預設彎月系統匣圖示",
};

pub static JA: Strings = Strings {
    nav_presets: "プリセット",
    nav_peq: "カスタム EQ",
    nav_community: "コミュニティ",
    nav_game_mode: "自動ゲーム",
    nav_settings: "設定",
    offline_local_mode: "オフライン · ローカルモード",
    quick_access: "クイックアクセス",
    quick_access_empty: "ピン留めしたプリセットや起動中ゲームがここに表示されます",
    open_web_hub: "Web Hub を開く",
    web_hub_backup: "Web Hub バックアップ",
    dac_output_gain: "DAC 出力ゲイン",
    no_device: "未接続",

    presets_title: "プリセット",
    presets_search_placeholder: "プリセット・ゲーム・タグを検索… (Ctrl+F)",
    stat_active_eq: "現在の EQ",
    stat_dac_gain: "DAC 出力ゲイン",
    stat_auto_game_rules: "自動ゲームルール",
    custom_peq_slot_meta: "スロット 7 · カスタム PEQ",
    onboard_hardware: "内蔵ハードウェア",
    connect_rays_usb: "Rays USB-C を接続",
    offline: "オフライン",
    usb_hid_live_output: "USB-HID ライブ出力",
    headroom_range: "ヘッドルーム · -18 ～ 0 dB",
    monitoring_active: "監視中",
    auto_detect_paused: "自動検出一時停止",
    pinned_favourites: "ピン留めお気に入り",
    synced_with_tray: "システムトレイと同期",
    pinned_favourites_empty: "下のプリセットに★を付けると、こことトレイにピン留めされます",
    hardware_modes: "ハードウェアモード",
    open_custom_eq: "カスタム EQ を開く",
    custom_peq_active_arrow: "カスタム PEQ 有効 →",
    active_badge: "有効",
    direct_badge: "ダイレクト",
    official_game_tunings: "公式ゲームチューニング",
    auto_pre_gain_note: "自動クリップ防止 Pre-Gain",
    auto_pre_gain_off_note: "自動プリゲイン オフ",
    saved_website_presets: "保存済みコミュニティプリセット",
    browse_community: "+ コミュニティを見る",
    saved_presets_empty: "保存済みのプリセットはありません。コミュニティから保存するとオフラインで使えます。",
    clear_search: "検索をクリア",
    search_hint: "ゲーム名（Valorant、CS2、Apex）やモード、タグで検索できます。",
    count_presets_suffix: "件",
    count_offline_suffix: "オフライン",
    count_matched_suffix: "件一致",
    count_match_singular: "件一致",
    count_match_plural: "件一致",

    hw_default_title: "デフォルト",
    hw_default_sub: "MOONDROP リファレンス",
    hw_fps1_title: "FPS 足音重視 I",
    hw_fps1_sub: "CS2 / Valorant / R6",
    hw_fps2_title: "FPS タクティカル II",
    hw_fps2_sub: "Apex / Overwatch / CoD",
    hw_music_title: "音楽・音ゲー",
    hw_music_sub: "osu! / リズムゲーム",
    hw_cinema_title: "AAA シネマ",
    hw_cinema_sub: "Cyberpunk / Elden Ring / Wukong",

    peq_title: "カスタム EQ",
    peq_comparing_flat: "比較中: フラット (B)",
    peq_unsaved: "未保存の変更",
    peq_synced: "デバイスと同期済み",
    peq_local_profile: "ローカルプロファイル",
    peq_slot_a: "A: カスタム",
    peq_slot_b: "B: フラット",
    peq_undo: "↶ 元に戻す",
    peq_redo: "↷ やり直す",
    peq_write_config: "デバイスに書込",
    peq_fr_response: "B&K 5128 周波数特性",
    peq_active_custom_a: "有効: カスタム (A)",
    peq_mode_fr_eq: "FR + EQ ライン",
    peq_mode_delta: "PEQ 差分のみ",
    peq_line_equalized: "補正後",
    peq_line_original: "元の FR",
    peq_line_target: "ターゲット",
    peq_line_delta: "PEQ 差分",
    peq_line_bands: "バンド単体",
    peq_target_label: "目標:",
    peq_faders_title: "8バンド パラメトリックフェーダー (B1 – B8)",
    peq_faders_hint: "フェーダーをドラッグ、または Gain / Freq / Q 上でマウスホイール操作",
    peq_pre_gain_title: "PEQ プリゲイン",
    peq_auto: "自動",
    peq_backup_label: "設定・EQ バックアップ:",
    peq_export_json: "JSON 書出",
    peq_import_json: "JSON 読込",
    peq_save_placeholder: "現在の EQ に名前を付けて保存…",
    peq_save_preset: "プリセット保存",

    community_title: "コミュニティ共有設定",
    community_subtitle: "ユーザー公開の MOONDROP PEQ 設定を閲覧 — エディタで試聴または直接書き込み",
    community_refresh: "更新",
    community_sort_label: "並び順:",
    community_search_placeholder: "プリセットを検索…",
    community_search_btn: "検索",
    community_retry: "再試行",
    community_empty: "一致するコミュニティプリセットが見つかりませんでした。",
    community_no_desc: "説明はありません。",
    community_prev: "← 前へ",
    community_next: "次へ →",
    community_saved: "保存済み ✓",
    community_save: "+ 保存",
    community_apply_flash: "適用して書込",
    community_load_peq: "PEQ へ読込",
    community_src_shared: "ユーザー共有",
    community_src_official: "MOONDROP 公式",
    community_sort_downloads: "DL数",
    community_sort_likes: "いいね",
    community_sort_favorites: "お気に入り",

    game_title: "自動ゲームモード",
    game_subtitle: "下で登録したゲームを起動したときのみ自動で EQ を切り替えます",
    game_master_switch: "自動検出を有効化",
    game_revert_switch: "終了時にデフォルトへ戻す",
    game_exit_preset: "終了時プリセット:",
    game_assign_title: "ゲーム → EQ 割り当て",
    game_show_running: "実行中 .exe",
    game_exe_placeholder: "例: cs2.exe またはフルパス",
    game_display_placeholder: "表示名（任意）",
    game_search_placeholder: "ルールや .exe を検索…",
    game_assign_btn: "ルール登録",
    game_rules_title: "ゲームルール",
    game_clear_all: "すべて削除",
    game_rules_empty: "ルールが未登録です。上のクイック入力や実行中 .exe からゲームを選び、EQ を指定して登録してください。",
    game_rules_no_match: "条件に一致するルールがありません。",
    game_active_none: "検出中ゲーム: なし（監視中）",
    game_rescan: "再スキャン",
    game_no_procs: "一致するプロセスが見つかりません。",
    game_edit: "編集",
    game_delete: "削除",

    settings_title: "設定",
    settings_lang_appearance_title: "言語と外観",
    settings_lang_appearance_desc: "表示言語・モーション演出・サイドバーのレイアウト",
    settings_lang_title: "表示言語",
    settings_lang_desc: "すべての画面・トレイポップオーバー・通知の言語を再起動なしで切替",
    settings_animations_title: "UX アニメーション",
    settings_animations_desc: "滑らかなカーブ補間とパネル切替（Windows の視覚効果設定も尊重）",
    settings_sidebar_collapsed_title: "起動時にサイドバーを折りたたむ",
    settings_sidebar_collapsed_desc: "左サイドバーを折りたたんで作業領域を広げます（左上の切替ボタンと連動）",
    settings_startup_tray_title: "起動とシステムトレイ",
    settings_startup_tray_desc: "Windows サインイン連携・トレイ常駐・起動時の初期画面",
    settings_autostart_title: "Windows 起動時に自動起動（最小化）",
    settings_autostart_desc: "サインイン時にシステムトレイへ静かに起動します (--minimized)",
    settings_lightweight_title: "軽量モード（閉じる時にトレイへ格納）",
    settings_lightweight_desc: "メインウィンドウを閉じても終了せずシステムトレイに常駐します",
    settings_default_page_title: "起動時の初期ページ",
    settings_default_page_desc: "MOONDROP Hub 起動時に自動で開くページ",
    settings_audio_game_title: "オーディオと自動ゲームモード",
    settings_audio_game_desc: "クリップ防止プリゲイン制御とバックグラウンドゲーム監視",
    settings_auto_pre_gain_title: "自動プリゲイン（クリップ防止）",
    settings_auto_pre_gain_desc: "公式ゲームやコミュニティ EQ 適用時に負のプリゲインを自動計算して音割れを防止",
    settings_game_interval_title: "ゲーム検出間隔",
    settings_game_interval_desc: "アクティブウィンドウと実行中ゲームを監視するポーリング周期",
    settings_game_toast_title: "ゲーム切替通知",
    settings_game_toast_desc: "自動ゲームモードで EQ が切替・復元されたときに通知を表示します",
    settings_backup_title: "バックアップ・データ管理",
    settings_backup_card_desc: "ポータブル JSON バックアップ、ローカル設定フォルダ、安全な設定リセット",
    settings_backup_row_title: "JSON バックアップと復元",
    settings_import_backup: "バックアップ読込",
    settings_export_backup: "バックアップ書出",
    settings_config_folder_title: "設定フォルダ",
    settings_open_config_folder: "設定フォルダを開く",
    settings_reset_prefs_title: "環境設定をリセット",
    settings_reset_prefs_desc: "言語・アニメーション・起動・オーディオ設定のみ初期値に戻します（プリセット・お気に入り・ゲームルールは保持）",
    settings_reset_defaults_btn: "初期値に戻す",
    settings_confirm_reset_btn: "リセットを実行？",
    settings_cancel_btn: "キャンセル",
    settings_icon_title: "ライブ トレイアイコン エディタ",
    settings_icon_desc: "64×64 RGBA の Windows トレイアイコンをリアルタイムに編集",
    settings_reset_default: "初期アイコンに戻す",
    settings_apply_tray: "トレイに適用",
    settings_badge_shape: "バッジ形状",
    settings_fg_glyph: "アイコン図形",
    settings_badge_text: "バッジ文字（最大 3 文字）",
    settings_badge_text_hint: "「文字」選択時に表示されます",
    settings_accent_color: "アクセントカラー",
    settings_live_preview: "64×64 ライブプレビュー",
    shape_circle: "円形",
    shape_squircle: "角丸",
    shape_clear: "透過",
    glyph_iem: "IEM",
    glyph_bolt: "稲妻",
    glyph_eq: "波形",
    glyph_text: "文字",
    settings_about_title: "デバイスとアプリ情報",
    settings_about_desc: "アプリバージョン・接続中のハードウェア情報・ローカル設定パス",
    about_app_version: "アプリバージョン",
    about_engine: "エンジン",
    about_device_firmware: "デバイス / ファームウェア",
    about_usb_id: "USB ID",
    about_config_path: "設定パス",

    tray_tab_presets: "プリセット",
    tray_tab_auto_game: "ゲーム",
    tray_tab_gain: "ゲイン",
    tray_tab_icon: "アイコン",
    tray_open_hub: "メインを開く",
    tray_quit: "終了",

    toast_device_synced: "デバイスを同期しました",
    toast_no_device: "MOONDROP USB デバイスが見つかりません",
    toast_language_updated: "言語を切り替えました",
    toast_animations_on: "UX アニメーションを有効にしました",
    toast_animations_off: "UX アニメーションを簡略化しました（即時切替）",
    toast_autostart_on: "Windows 起動時の自動起動（最小化）を有効にしました",
    toast_autostart_off: "Windows 起動時の自動起動を無効にしました",
    toast_lightweight_on: "軽量モード ON: 閉じるとシステムトレイに格納します",
    toast_lightweight_off: "軽量モード OFF: 閉じるとアプリを終了します",
    toast_auto_pre_gain_on: "自動プリゲイン（クリップ防止）を有効にしました",
    toast_auto_pre_gain_off: "自動プリゲイン（クリップ防止）を無効にしました",
    toast_game_toast_on: "ゲーム切替通知を有効にしました",
    toast_game_toast_off: "ゲーム切替通知をミュートしました",
    toast_opened_config_folder: "設定フォルダを開きました",
    toast_prefs_reset: "環境設定を初期値に戻しました（プリセット・お気に入り・ルールは保持）",
    toast_icon_applied: "カスタムトレイアイコンを保存・適用しました",
    toast_icon_reset: "既定の MOONDROP 三日月トレイアイコンに戻しました",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tag_maps_to_expected_language_variants() {
        assert_eq!(Language::from_locale_tag("en-US"), Language::En);
        assert_eq!(Language::from_locale_tag("en_GB.UTF-8"), Language::En);
        assert_eq!(Language::from_locale_tag("zh-CN"), Language::ZhHans);
        assert_eq!(Language::from_locale_tag("zh_SG"), Language::ZhHans);
        assert_eq!(Language::from_locale_tag("zh-Hans-CN"), Language::ZhHans);
        assert_eq!(Language::from_locale_tag("zh-TW"), Language::ZhHant);
        assert_eq!(Language::from_locale_tag("zh-HK"), Language::ZhHant);
        assert_eq!(Language::from_locale_tag("zh_MO"), Language::ZhHant);
        assert_eq!(Language::from_locale_tag("zh-Hant"), Language::ZhHant);
        assert_eq!(Language::from_locale_tag("ja-JP"), Language::Ja);
        assert_eq!(Language::from_locale_tag("fr-FR"), Language::En);
    }

    #[test]
    fn language_cycle_covers_all_four_locales_and_non_empty_strings() {
        let mut lang = Language::En;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(lang);
            let s = lang.strings();
            assert!(!s.nav_presets.is_empty());
            assert!(!s.settings_title.is_empty());
            assert!(!s.settings_lang_appearance_title.is_empty());
            assert!(!s.settings_startup_tray_title.is_empty());
            assert!(!s.settings_audio_game_title.is_empty());
            assert!(!s.settings_backup_title.is_empty());
            assert!(!s.settings_about_title.is_empty());
            assert!(!lang.native_name().is_empty());
            assert!(!lang.short_code().is_empty());
            assert!(!lang.format_settings_backup_desc(1, 2, 3).is_empty());
            assert!(!lang.format_toast_default_tab("Presets").is_empty());
            assert!(!lang.format_toast_game_interval(5).is_empty());
            assert!(!lang
                .format_toast_game_switched(Some("CS2"), "FPS 1", false)
                .is_empty());
            assert!(!lang
                .format_toast_game_switched(None, "Default", true)
                .is_empty());
            lang = lang.next();
        }
        assert_eq!(seen, Language::ALL.to_vec());
        assert_eq!(lang, Language::En);
    }

    #[test]
    fn language_serde_accepts_canonical_and_legacy_locale_aliases() {
        assert_eq!(
            serde_json::from_str::<Language>("\"zh-hant\"").unwrap(),
            Language::ZhHant
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"zh-TW\"").unwrap(),
            Language::ZhHant
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"zh-CN\"").unwrap(),
            Language::ZhHans
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"ja\"").unwrap(),
            Language::Ja
        );
        assert_eq!(
            serde_json::from_str::<Language>("\"ja-JP\"").unwrap(),
            Language::Ja
        );
    }
}
