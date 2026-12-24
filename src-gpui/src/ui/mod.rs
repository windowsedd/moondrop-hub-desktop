pub mod community_view;
pub mod context_menu;
pub(crate) mod eq_dropdown;
pub mod game_icons;
pub mod game_mode_view;
pub mod hub_webview;
pub mod motion;
pub mod peq_view;
pub mod presets_view;
pub mod settings_view;
pub mod tray_popover;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::{
    set_reduce_motion_preference, InteractiveElementExt as _, ReduceMotionPreference, ScrollBounce,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode};
use gpui_kit::{
    canvas, div, point, prelude::FluentBuilder as _, px, rgb, rgba, Animation, AnimationExt as _,
    App, AppContext as _, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, PathBuilder, PathPromptOptions, Pixels, Render,
    ScrollEvent, ScrollHandle, SharedString, SpringAnimation, StatefulInteractiveElement as _,
    Styled, Subscription, Window, WindowControlArea,
};

use crate::backup::{
    parse_backup_json, serialize_backup_json, BackupImportSummary, CustomPeqBackup,
};
use crate::community::{
    download_community_preset_bands, fetch_community_presets, product_uuid_for_pid,
    CommunityPresetItem, CommunityPresetPage, CommunitySort, CommunitySource,
};
use crate::game_detector::{normalize_exe_name, GameModeConfig, GameModeStatusDto};
use crate::hid::DeviceStatusDto;
use crate::i18n::{Language, Strings};
use crate::icon::{render_custom_icon, IconGlyph, IconShape, IconSpec, RgbaImage};
use crate::peq::{
    auto_eq_to_target, calculate_auto_pre_gain_db, default_flat_bands, evaluate_response_curve_db,
    format_apo_text, parse_apo_text, rays_stock_fr_db, target_fr_curves, FilterType, FrCurve,
    PeqAbCompare, PeqBand, PeqCompareSlot, PeqHistory, PeqSnapshot, RAYS_PEQ_BAND_COUNT,
    RAYS_PEQ_INDEX,
};
use crate::saved_presets::{
    compact_preset_title, hardware_favorite_key, parse_hardware_favorite_key, AppFont, DefaultTab,
    SavedPreset,
};
use crate::state::{AppBackend, PRESETS};
use crate::updater;

use self::community_view::COMMUNITY_PAGE_SIZE;
use self::eq_dropdown::{render_eq_icon, EqChoice};

use self::game_mode_view::derive_display_name;
use self::peq_view::{
    clamp_pre_gain_db, log_spaced_frequencies, next_filter_type, step_band_frequency,
    step_band_gain, step_band_q, PEQ_CURVE_POINTS,
};
use self::presets_view::{clamp_global_gain_db, format_db, format_vid_pid, QUICK_GAIN_PRESETS_DB};
use self::settings_view::sanitize_badge_text;

/// Unified 1Terminal × MOONDROP palette tokens — single source of truth across all views.
/// Outer canvas `#0b0c0e`, floating panels `#121316` with `1px #1e2026` hairlines,
/// elevated tiles `#191b1f` (hover `#202329`), active nav `#22252b`, electric cyan `#22d3ee` accent.
pub(crate) mod palette {
    pub const BG_APP: u32 = 0x0b0c0e;
    pub const BG_PANEL: u32 = 0x121316;
    pub const BG_TOPBAR_CONTROL: u32 = 0x14161a;
    pub const BG_TILE: u32 = 0x191b1f;
    pub const BG_ELEVATED: u32 = 0x191b1f;
    pub const BG_HOVER: u32 = 0x202329;
    pub const BG_NAV_ACTIVE: u32 = 0x22252b;
    pub const BORDER_PANEL: u32 = 0x1e2026;
    pub const BORDER: u32 = 0x23262e;
    pub const BORDER_SUBTLE: u32 = 0x1c1e24;
    pub const TEXT_PRIMARY: u32 = 0xf4f4f5;
    pub const TEXT_SECONDARY: u32 = 0xa1a1aa;
    /// Supporting text. Kept at 4.5:1 or better on every surface (see `text_colors_meet_aa_contrast`).
    pub const TEXT_MUTED: u32 = 0x8e8e98;
    pub const ACCENT: u32 = 0x22d3ee;
    pub const ACCENT_HOVER: u32 = 0x3ce0f7;
    pub const ACCENT_ACTIVE: u32 = 0x06b6d4;
    pub const ACCENT_SOFT: u32 = 0x22d3ee24;
    pub const ACCENT_BORDER: u32 = 0x22d3ee59;
    pub const ACCENT_BORDER_SEGMENT: u32 = 0x22d3ee6b;
    pub const ACCENT_BORDER_STRONG: u32 = 0x22d3ee8c;
    pub const SUCCESS: u32 = 0x2dd48f;
    pub const WARNING: u32 = 0xf5a524;
    pub const DANGER: u32 = 0xef4444;
}

/// Configures the `gpui-kit` global `Theme` in the 1Terminal dark palette (`#0b0c0e` outer frame,
/// `#121316` floating panels, `#191b1f` tiles/inputs, electric cyan `#22d3ee` primary accent).
pub fn apply_dark_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        let bg_app = rgb(palette::BG_APP).into();
        let bg_panel = rgb(palette::BG_PANEL).into();
        let bg_tile = rgb(palette::BG_TILE).into();
        let bg_hover = rgb(palette::BG_HOVER).into();
        let border = rgb(palette::BORDER).into();
        let border_panel = rgb(palette::BORDER_PANEL).into();
        let text_primary = rgb(palette::TEXT_PRIMARY).into();
        let text_muted = rgb(palette::TEXT_MUTED).into();
        let accent = rgb(palette::ACCENT).into();
        let accent_hover = rgb(palette::ACCENT_HOVER).into();
        let accent_active = rgb(palette::ACCENT_ACTIVE).into();
        let on_accent = rgb(palette::BG_APP).into();

        theme.background = bg_app;
        theme.foreground = text_primary;
        theme.popover = bg_panel;
        theme.popover_foreground = text_primary;
        theme.sidebar = bg_panel;
        theme.sidebar_foreground = text_primary;
        theme.sidebar_border = border_panel;
        theme.border = border;
        theme.input = border;
        theme.muted = bg_tile;
        theme.muted_foreground = text_muted;
        theme.secondary = bg_tile;
        theme.secondary_hover = bg_hover;
        theme.secondary_active = bg_panel;
        theme.secondary_foreground = text_primary;
        theme.button = bg_tile;
        theme.button_hover = bg_hover;
        theme.button_active = bg_panel;
        theme.button_foreground = text_primary;
        theme.primary = accent;
        theme.primary_hover = accent_hover;
        theme.primary_active = accent_active;
        theme.primary_foreground = on_accent;
        theme.button_primary = accent;
        theme.button_primary_hover = accent_hover;
        theme.button_primary_active = accent_active;
        theme.button_primary_foreground = on_accent;
        theme.accent = bg_hover;
        theme.accent_foreground = text_primary;
        theme.ring = accent;
        theme.slider_bar = accent;
        theme.slider_thumb = text_primary;
        theme.switch = bg_hover;
        theme.switch_thumb = text_primary;
        theme.success = rgb(palette::SUCCESS).into();
        theme.warning = rgb(palette::WARNING).into();
        theme.danger = rgb(palette::DANGER).into();
        theme.radius = px(8.0);
        theme.radius_lg = px(12.0);
    });
}

/// Registers the bundled fonts. Call once at startup, before [`apply_font`].
pub fn load_fonts(cx: &mut App) {
    let fonts: [&'static [u8]; 2] = [
        include_bytes!("../../assets/fonts/Huninn-Regular.ttf"),
        include_bytes!("../../assets/fonts/ChillRoundF.ttf"),
    ];
    if let Err(err) = cx
        .text_system()
        .add_fonts(fonts.into_iter().map(std::borrow::Cow::Borrowed).collect())
    {
        eprintln!("Warning: bundled fonts unavailable: {err}");
    }
}

fn font_family_for(font: AppFont, language: Language) -> &'static str {
    match (font, language) {
        (AppFont::System, _) => ".SystemUIFont",
        // Huninn lacks about a quarter of the common simplified characters.
        (AppFont::Cute, Language::ZhHans) => "ChillRoundF",
        (AppFont::Cute, _) => "Huninn",
    }
}

/// Switches every window to the chosen interface font.
pub fn apply_font(font: AppFont, language: Language, cx: &mut App) {
    let family = font_family_for(font, language);
    Theme::update(cx, |theme| theme.font_family = family.into());
    cx.refresh_windows();
}

/// Applies the user's UX Animations preference into `gpui-base`'s global reduced-motion system.
/// When `enabled` is `true`, hands control back to `ReduceMotionPreference::System` so Windows'
/// OS-level "Reduce motion" accessibility setting is still respected.
pub fn apply_animations_preference(enabled: bool, cx: &mut App) {
    let pref = if enabled {
        ReduceMotionPreference::System
    } else {
        ReduceMotionPreference::Reduce
    };
    set_reduce_motion_preference(pref, cx);
}

/// Maps a persisted `DefaultTab` startup preference to the corresponding `NavTab`.
pub fn nav_tab_for_default(tab: DefaultTab) -> NavTab {
    match tab {
        DefaultTab::Presets => NavTab::Presets,
        DefaultTab::CustomEq => NavTab::Peq,
        DefaultTab::Community => NavTab::Community,
        DefaultTab::AutoGame => NavTab::GameMode,
    }
}

/// Top-level navigation tabs in the main MOONDROP Hub window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Presets,
    Peq,
    Community,
    GameMode,
    Settings,
}

impl NavTab {
    pub const ALL: [NavTab; 5] = [
        NavTab::Presets,
        NavTab::Peq,
        NavTab::Community,
        NavTab::GameMode,
        NavTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Presets => "Presets & Gain",
            Self::Peq => "Parametric EQ",
            Self::Community => "Community EQ",
            Self::GameMode => "Auto Game Mode",
            Self::Settings => "Settings & Icon",
        }
    }

    pub fn sidebar_label(self) -> &'static str {
        match self {
            Self::Presets => "Presets",
            Self::Peq => "Custom EQ",
            Self::Community => "Community",
            Self::GameMode => "Auto Game",
            Self::Settings => "Settings",
        }
    }

    pub fn page_title(self) -> &'static str {
        self.sidebar_label()
    }

    pub fn localized_label(self, s: &'static Strings) -> &'static str {
        match self {
            Self::Presets => s.nav_presets,
            Self::Peq => s.nav_peq,
            Self::Community => s.nav_community,
            Self::GameMode => s.nav_game_mode,
            Self::Settings => s.nav_settings,
        }
    }

    pub fn primary_index(self) -> Option<usize> {
        match self {
            Self::Presets => Some(0),
            Self::Peq => Some(1),
            Self::Community => Some(2),
            Self::GameMode => Some(3),
            Self::Settings => None,
        }
    }

    pub fn rail_label(self) -> &'static str {
        match self {
            Self::Presets => "Presets",
            Self::Peq => "EQ",
            Self::Community => "Hub",
            Self::GameMode => "Game",
            Self::Settings => "Sys",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Presets => "EQ",
            Self::Peq => "DSP",
            Self::Community => "HUB",
            Self::GameMode => "AUTO",
            Self::Settings => "SYS",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Presets => "Hardware EQ presets and DAC global output gain",
            Self::Peq => "8-band 96 kHz Q30 biquad parametric equalizer",
            Self::Community => "User-published MOONDROP shared PEQ configs",
            Self::GameMode => "Automatic game detection and per-title preset rules",
            Self::Settings => "Startup preferences, lightweight mode, and tray icon",
        }
    }
}

fn fallback_game_status() -> GameModeStatusDto {
    let cfg = GameModeConfig::default();
    GameModeStatusDto {
        enabled: cfg.enabled,
        revert_on_exit: cfg.revert_on_exit,
        default_preset_index: cfg.default_preset_index,
        detected_exe: None,
        detected_game_name: None,
        active_rule_preset: None,
        active_rule_saved_preset_id: None,
        rules: cfg.rules,
    }
}

/// Global desktop keyboard shortcut intents dispatched by `MoondropAppView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    SwitchTab(NavTab),
    Refresh,
    FocusSearch,
    UndoPeq,
    RedoPeq,
    TogglePeqAb,
    Escape,
}

/// Pure keyboard shortcut classifier (guarantees text inputs are never hijacked).
pub fn classify_shortcut(
    key: &str,
    primary_mod: bool,
    shift: bool,
    alt: bool,
    active_tab: NavTab,
    input_focused: bool,
) -> Option<ShortcutAction> {
    if alt {
        return None;
    }
    let k = key.to_ascii_lowercase();
    if primary_mod && !shift {
        match k.as_str() {
            "1" => return Some(ShortcutAction::SwitchTab(NavTab::Presets)),
            "2" => return Some(ShortcutAction::SwitchTab(NavTab::Peq)),
            "3" => return Some(ShortcutAction::SwitchTab(NavTab::Community)),
            "4" => return Some(ShortcutAction::SwitchTab(NavTab::GameMode)),
            "5" | "," => return Some(ShortcutAction::SwitchTab(NavTab::Settings)),
            "r" => return Some(ShortcutAction::Refresh),
            "f" => return Some(ShortcutAction::FocusSearch),
            "z" if active_tab == NavTab::Peq && !input_focused => {
                return Some(ShortcutAction::UndoPeq);
            }
            "y" if active_tab == NavTab::Peq && !input_focused => {
                return Some(ShortcutAction::RedoPeq);
            }
            "b" if active_tab == NavTab::Peq => return Some(ShortcutAction::TogglePeqAb),
            _ => {}
        }
    } else if primary_mod && shift {
        if k == "z" && active_tab == NavTab::Peq && !input_focused {
            return Some(ShortcutAction::RedoPeq);
        }
    } else if !primary_mod && !shift {
        match k.as_str() {
            "f5" => return Some(ShortcutAction::Refresh),
            "escape" => return Some(ShortcutAction::Escape),
            "b" if active_tab == NavTab::Peq && !input_focused => {
                return Some(ShortcutAction::TogglePeqAb);
            }
            _ => {}
        }
    }
    None
}

fn default_backup_directory() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let docs = PathBuf::from(&profile).join("Documents");
        if docs.is_dir() {
            return docs;
        }
        return PathBuf::from(profile);
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Identifies each independently smooth-scrolled container inside `MoondropAppView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollTarget {
    Main,
    PageList,
    QuickAccess,
    GameRules,
    RunningExes,
}

/// Where the self-update currently stands.
#[derive(Debug, Clone)]
pub(crate) enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(updater::Release),
    Downloading {
        received: Arc<AtomicU64>,
        total: u64,
    },
    Installing,
    Failed(String),
}

impl UpdateState {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing
        )
    }
}

/// Section tabs on the Presets page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PresetsSection {
    /// Pinned favourites and the built-in hardware modes.
    #[default]
    Main,
    Official,
    Saved,
}

impl PresetsSection {
    pub const ALL: [Self; 3] = [Self::Main, Self::Official, Self::Saved];
}

/// Section tabs on the Settings page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    #[default]
    General,
    Startup,
    Audio,
    Backup,
    TrayIcon,
    About,
}

impl SettingsSection {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Startup,
        Self::Audio,
        Self::Backup,
        Self::TrayIcon,
        Self::About,
    ];
}

/// Minimum height of a list box before the page itself falls back to scrolling.
pub(crate) const LIST_BOX_MIN_HEIGHT_PX: f32 = 150.0;

/// Main-window list box: see [`list_box`].
pub(crate) fn render_list_box(
    id: &'static str,
    target: ScrollTarget,
    handle: &ScrollHandle,
    base_rgb: u32,
    edge_rgb: u32,
    content: impl IntoElement,
    cx: &mut Context<MoondropAppView>,
) -> gpui_kit::Div {
    let on_wheel = cx.listener(move |this, event, window, cx| {
        this.handle_scroll_wheel_for(target, event, window, cx);
    });
    list_box(id, handle, 14.0, base_rgb, edge_rgb, content, on_wheel)
        .min_h(px(LIST_BOX_MIN_HEIGHT_PX))
}

/// A box that takes the height left in its column and scrolls its own content.
///
/// The scroll area is absolutely positioned on purpose: long content then never contributes to
/// the page's natural height, so the page always fits and only this box scrolls. `gutter_px` is
/// how far the box extends into its parent's padding to keep the scrollbar beside the content.
pub(crate) fn list_box(
    id: &'static str,
    handle: &ScrollHandle,
    gutter_px: f32,
    base_rgb: u32,
    edge_rgb: u32,
    content: impl IntoElement,
    on_wheel: impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    let offset_y: f32 = handle.offset().y.into();
    let max_y: f32 = handle.max_offset().y.into();
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .mr(px(-gutter_px))
        .overflow_hidden()
        .child(
            div()
                .id(id)
                .absolute()
                .inset_0()
                .overflow_y_scroll()
                .track_scroll(handle)
                .lock_scroll_axis()
                .child(
                    div()
                        .w_full()
                        .pr(px(gutter_px))
                        .on_scroll(on_wheel)
                        .child(content),
                ),
        )
        .child(render_scroll_edge_feathers(
            offset_y, max_y, base_rgb, edge_rgb, true,
        ))
        .vertical_scrollbar(handle)
}

/// Converts a `0xRRGGBB` hex literal and normalized `alpha ∈ [0.0, 1.0]` into `gpui_kit::Rgba`.
pub(crate) fn rgb_with_alpha(rgb_hex: u32, alpha: f32) -> gpui_kit::Rgba {
    gpui_kit::Rgba {
        r: ((rgb_hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb_hex >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb_hex & 0xFF) as f32 / 255.0,
        a: alpha.clamp(0.0, 1.0),
    }
}

/// Renders soft multi-stop top and bottom edge feather overlays inside a `relative()` scroll
/// container. Strictly non-interactive (no `.id()`, `.on_click()`, or `.occlude()`), so pointer
/// clicks, hovers, and wheel gestures pass straight through to cards and buttons underneath.
pub(crate) fn render_scroll_edge_feathers(
    offset_y: f32,
    max_y: f32,
    base_rgb: u32,
    edge_rgb: u32,
    compact: bool,
) -> impl IntoElement {
    let (top_alpha, bottom_alpha) = motion::scroll_edge_shadow_alphas(offset_y, max_y);
    let heights: [f32; 4] = if compact {
        [4.0, 5.0, 5.0, 6.0]
    } else {
        [6.0, 7.0, 7.0, 8.0]
    };
    let opacities: [f32; 4] = [0.95, 0.72, 0.42, 0.16];

    div()
        .absolute()
        .inset_0()
        .when(top_alpha > 0.01, |overlay| {
            overlay.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .children((0..4).map(|i| {
                        let color = if i < 2 { edge_rgb } else { base_rgb };
                        div()
                            .w_full()
                            .h(px(heights[i]))
                            .bg(rgb_with_alpha(color, opacities[i] * top_alpha))
                    })),
            )
        })
        .when(bottom_alpha > 0.01, |overlay| {
            overlay.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .children((0..4).rev().map(|i| {
                        let color = if i < 2 { edge_rgb } else { base_rgb };
                        div()
                            .w_full()
                            .h(px(heights[i]))
                            .bg(rgb_with_alpha(color, opacities[i] * bottom_alpha))
                    })),
            )
        })
}

/// Visual accent tone for the unified sliding segmented control capsule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegmentedTone {
    Cyan,
    Amber,
}

/// Callback type for a sliding segmented control option.
pub(crate) type SegmentClickHandler = Box<dyn Fn(&gpui_kit::ClickEvent, &mut Window, &mut App)>;

/// Option entry for `render_sliding_segmented_control`.
pub(crate) struct SegmentedOption {
    pub id: SharedString,
    pub label: SharedString,
    pub disabled: bool,
    pub on_click: SegmentClickHandler,
}

/// Unified equal-width segmented control with an interruptible critically-damped sliding capsule
/// (`SPRING_INDICATOR`), concentric inner radius, consistent typography weight (zero layout shift),
/// and automatic `cx.reduce_motion()` snap compliance.
pub(crate) fn render_sliding_segmented_control(
    spring_id: impl Into<SharedString>,
    selected_index: Option<usize>,
    slot_width_px: f32,
    compact: bool,
    tone: SegmentedTone,
    options: Vec<SegmentedOption>,
) -> impl IntoElement {
    let count = options.len().max(1);
    let geo = motion::SegmentedGeometry::new(count, slot_width_px, compact);
    let spring_base: SharedString = spring_id.into();
    let vis_target = if selected_index.is_some() {
        1.0_f32
    } else {
        0.0_f32
    };
    let active_idx = selected_index.unwrap_or(0).min(count - 1);
    let target_left = geo.capsule_left_px(active_idx, count);
    let (track_border, capsule_bg, capsule_border, active_text) = match tone {
        SegmentedTone::Cyan => (
            rgb(palette::BORDER),
            rgba(palette::ACCENT_SOFT),
            rgba(palette::ACCENT_BORDER_SEGMENT),
            rgb(palette::ACCENT),
        ),
        SegmentedTone::Amber => (
            rgba(0xf5a52488),
            rgba(0xf5a52426),
            rgba(0xf5a5247a),
            rgb(palette::WARNING),
        ),
    };
    let text_px = if compact { 10.5 } else { 11.5 };

    div()
        .relative()
        .flex_shrink_0()
        .w(px(geo.track_width_px + 2.0))
        .h(px(geo.track_height_px + 2.0))
        .rounded(px(geo.outer_radius_px))
        .bg(rgb(palette::BG_APP))
        .border_1()
        .border_color(track_border)
        .overflow_hidden()
        // Interruptible spring-driven active capsule sliding underneath option labels
        .child(div().absolute().inset_0().with_spring(
            SharedString::from(format!("{spring_base}-vis")),
            SpringAnimation::new(motion::SPRING_SNAP).to(vis_target),
            move |wrap, vis| {
                wrap.opacity(vis.clamp(0.0, 1.0)).child(
                    div()
                        .absolute()
                        .top(px(geo.pad_px))
                        .w(px(geo.slot_width_px))
                        .h(px(geo.capsule_height_px))
                        .rounded(px(geo.inner_radius_px))
                        .bg(capsule_bg)
                        .border_1()
                        .border_color(capsule_border)
                        .with_spring(
                            SharedString::from(format!("{spring_base}-x")),
                            SpringAnimation::new(motion::SPRING_INDICATOR).to(target_left),
                            |capsule, x| capsule.left(px(x)),
                        ),
                )
            },
        ))
        // Equal-width interactive option buttons
        .child(
            div()
                .relative()
                .w_full()
                .h_full()
                .px(px(geo.pad_px))
                .py(px(geo.pad_px))
                .flex()
                .items_center()
                .children(options.into_iter().enumerate().map(move |(idx, opt)| {
                    let is_selected = selected_index == Some(idx);
                    let disabled = opt.disabled;
                    let on_click = opt.on_click;
                    div()
                        .id(opt.id)
                        .w(px(geo.slot_width_px))
                        .h_full()
                        .px(px(4.0))
                        .rounded(px(geo.inner_radius_px))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(text_px))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(if is_selected {
                            active_text
                        } else if disabled {
                            rgb(palette::TEXT_MUTED)
                        } else {
                            rgb(palette::TEXT_SECONDARY)
                        })
                        .when(!disabled, |el| {
                            el.cursor_pointer()
                                .when(!is_selected, |el| {
                                    el.hover(|s| s.text_color(rgb(palette::TEXT_PRIMARY)))
                                        .active(|s| s.bg(rgba(0xffffff0a)))
                                })
                                .on_click(move |ev, window, cx| {
                                    (on_click)(ev, window, cx);
                                })
                        })
                        .when(disabled, |el| el.opacity(0.55))
                        .child(
                            div()
                                .max_w_full()
                                .truncate()
                                .whitespace_nowrap()
                                .child(opt.label),
                        )
                })),
        )
}

/// Main GPUI window root view (rendered inside `gpui_kit::component::Root`).
pub struct MoondropAppView {
    pub(crate) backend: Arc<AppBackend>,
    pub(crate) tray_icon_tx: Option<Sender<RgbaImage>>,
    pub(crate) open_backup_webview_tx: Option<Sender<()>>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) active_tab: NavTab,
    pub(crate) last_primary_nav_index: usize,
    pub(crate) tab_transition_gen: u64,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) sidebar_toggle_gen: u64,
    pub(crate) language: Language,
    pub(crate) device_status: DeviceStatusDto,
    pub(crate) game_status: GameModeStatusDto,
    pub(crate) official_presets: Vec<SavedPreset>,
    pub(crate) saved_presets: Vec<SavedPreset>,
    pub(crate) favorites: Vec<String>,
    pub(crate) active_saved_preset_id: Option<String>,
    pub(crate) presets_search_input: Entity<InputState>,
    pub(crate) presets_filter_gen: u64,
    pub(crate) stat_active_eq_key: String,
    pub(crate) stat_active_eq_gen: u64,
    pub(crate) stat_game_rules_counts: (usize, usize),
    pub(crate) stat_game_rules_gen: u64,
    pub(crate) last_applied_preset_key: Option<String>,
    pub(crate) preset_apply_confirm_gen: u64,
    pub(crate) last_toggled_fav_key: Option<String>,
    pub(crate) last_fav_was_added: bool,
    pub(crate) fav_star_anim_gen: u64,
    pub(crate) fav_removing_key: Option<String>,
    pub(crate) fav_remove_gen: u64,
    pub(crate) status_message: Option<String>,
    pub(crate) status_seq: u64,
    pub(crate) status_is_error: bool,
    pub(crate) status_exiting: bool,
    pub(crate) busy: bool,
    pub(crate) status_synced_once: bool,
    pub(crate) pending_refresh: bool,
    pub(crate) gain_slider: Entity<SliderState>,
    pub(crate) gain_preview_db: f32,
    pub(crate) gain_display_from_db: f32,
    pub(crate) gain_glide_gen: u64,
    pub(crate) peq_bands: [PeqBand; RAYS_PEQ_BAND_COUNT],
    pub(crate) peq_fader_gains_from: [f32; RAYS_PEQ_BAND_COUNT],
    pub(crate) peq_pre_gain_db: f32,
    pub(crate) peq_pre_gain_slider: Entity<SliderState>,
    pub(crate) peq_ab: PeqAbCompare,
    pub(crate) peq_history: PeqHistory,
    pub(crate) peq_drag_start_snapshot: Option<PeqSnapshot>,
    pub(crate) peq_pre_gain_drag_start: Option<PeqSnapshot>,
    pub(crate) peq_curve_anim_from: Vec<f32>,
    pub(crate) peq_target_anim_from: Option<Vec<f32>>,
    pub(crate) peq_curve_anim_gen: u64,
    pub(crate) peq_drag_start_gen: u64,
    pub(crate) peq_drag_settle_band: Option<usize>,
    pub(crate) peq_drag_settle_gen: u64,
    pub(crate) peq_hovered_chart_band: Option<usize>,
    /// Frequency under the pointer while it is over the response chart.
    pub(crate) peq_chart_cursor_hz: Option<f64>,
    pub(crate) peq_hover_anim_gen: u64,
    pub(crate) peq_dirty: bool,
    pub(crate) peq_loaded_from_device: bool,
    // Advanced EQ website multi-curve lines state (Original FR, Equalized FR, Target, Per-Band)
    pub(crate) peq_fr_mode: bool,
    pub(crate) peq_show_original_fr: bool,
    pub(crate) peq_show_equalized_fr: bool,
    pub(crate) peq_show_target_fr: bool,
    pub(crate) peq_show_delta_curve: bool,
    pub(crate) peq_show_band_curves: bool,
    pub(crate) peq_target_curve_id: Option<String>,
    pub(crate) peq_selected_band: Option<usize>,
    pub(crate) peq_dragging_chart_band: Option<usize>,
    pub(crate) peq_dragging_fader_band: Option<usize>,
    pub(crate) peq_chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) peq_fader_bounds: [Rc<Cell<Bounds<Pixels>>>; RAYS_PEQ_BAND_COUNT],
    pub(crate) peq_stock_fr_db: Vec<f32>,
    pub(crate) peq_target_curves: Vec<FrCurve>,
    pub(crate) peq_preset_name_input: Entity<InputState>,
    // Community Shared Configs UI state
    pub(crate) community_source: CommunitySource,
    pub(crate) community_sort: CommunitySort,
    pub(crate) community_search_input: Entity<InputState>,
    pub(crate) community_page: CommunityPresetPage,
    pub(crate) community_page_gen: u64,
    pub(crate) community_loading: bool,
    pub(crate) community_loaded_once: bool,
    pub(crate) community_error: Option<String>,
    pub(crate) community_applying_uuid: Option<String>,
    pub(crate) community_saving_uuid: Option<String>,
    // Auto Game Mode UI state
    pub(crate) game_exe_input: Entity<InputState>,
    pub(crate) game_display_input: Entity<InputState>,
    pub(crate) game_search_input: Entity<InputState>,
    pub(crate) game_selected_preset: Option<u8>,
    pub(crate) game_selected_saved_preset_id: Option<String>,
    pub(crate) game_picker_open: bool,
    pub(crate) game_picker_open_gen: u64,
    pub(crate) game_picker_loading: bool,
    pub(crate) running_exes: Vec<String>,
    pub(crate) last_added_game_rule_exe: Option<String>,
    pub(crate) game_rule_add_gen: u64,
    // Settings & Live Tray Icon Editor state
    pub(crate) autostart_enabled: bool,
    pub(crate) lightweight_mode: bool,
    pub(crate) animations_enabled: bool,
    pub(crate) font: AppFont,
    pub(crate) auto_update_check: bool,
    pub(crate) update: UpdateState,
    pub(crate) default_tab: DefaultTab,
    pub(crate) auto_pre_gain_enabled: bool,
    pub(crate) game_poll_interval_secs: u64,
    pub(crate) game_switch_toast_enabled: bool,
    pub(crate) settings_confirm_reset: bool,
    /// `true` while the game rules card asks the user to confirm "Clear All".
    pub(crate) game_confirm_clear: bool,
    pub(crate) icon_spec: IconSpec,
    pub(crate) icon_badge_input: Entity<InputState>,
    pub(crate) icon_preview: RgbaImage,
    pub(crate) main_scroll_handle: ScrollHandle,
    pub(crate) main_smooth_scroll: motion::SmoothScrollState,
    /// Scroll box shared by the one long list each page may show.
    pub(crate) page_list_scroll_handle: ScrollHandle,
    pub(crate) page_list_smooth_scroll: motion::SmoothScrollState,
    pub(crate) presets_section: PresetsSection,
    pub(crate) settings_section: SettingsSection,
    pub(crate) quick_access_scroll_handle: ScrollHandle,
    pub(crate) quick_access_smooth_scroll: motion::SmoothScrollState,
    pub(crate) game_rules_scroll_handle: ScrollHandle,
    pub(crate) game_rules_smooth_scroll: motion::SmoothScrollState,
    pub(crate) running_exes_scroll_handle: ScrollHandle,
    pub(crate) running_exes_smooth_scroll: motion::SmoothScrollState,
    pub(crate) context_menu:
        Option<context_menu::ContextMenuState<context_menu::ContextMenuAction>>,
    pub(crate) context_menu_gen: u64,
    _subscriptions: Vec<Subscription>,
}

impl MoondropAppView {
    pub fn new(
        backend: Arc<AppBackend>,
        tray_icon_tx: Option<Sender<RgbaImage>>,
        open_backup_webview_tx: Option<Sender<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if !cx.theme().is_dark() {
            apply_dark_theme(cx);
        }

        let game_status = backend
            .game_mode_status()
            .unwrap_or_else(|_| fallback_game_status());
        let official_presets = backend.official_presets();
        let saved_presets = backend.saved_presets();
        let favorites = backend.favorites();
        let active_saved_preset_id = backend.active_saved_preset_id();
        let sidebar_collapsed = backend.is_sidebar_collapsed();
        let prefs = backend.preferences();
        let language = backend.language();
        let s = language.strings();
        let animations_enabled = prefs.animations_enabled;
        let default_tab = prefs.default_tab;
        let auto_pre_gain_enabled = prefs.auto_pre_gain_enabled;
        let game_poll_interval_secs = backend.game_poll_interval_secs();
        let game_switch_toast_enabled = prefs.game_switch_toast_enabled;
        apply_animations_preference(animations_enabled, cx);
        apply_font(prefs.font, language, cx);
        let initial_tab = nav_tab_for_default(default_tab);
        let autostart_enabled = backend.is_autostart_enabled();
        let lightweight_mode = backend.is_lightweight_mode();
        let icon_spec = IconSpec::default();
        let icon_preview = backend.load_tray_icon();

        let gain_slider = cx.new(|_| {
            SliderState::new()
                .min(-18.0)
                .max(0.0)
                .step(0.5)
                .default_value(0.0)
        });

        let peq_pre_gain_slider = cx.new(|_| {
            SliderState::new()
                .min(-12.0)
                .max(12.0)
                .step(0.5)
                .default_value(0.0)
        });

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let presets_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.presets_search_placeholder));
        let community_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.community_search_placeholder));
        let peq_preset_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.peq_save_placeholder));
        let game_exe_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.game_exe_placeholder));
        let game_display_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.game_display_placeholder));
        let game_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.game_search_placeholder));
        let icon_badge_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("MD")
                .default_value(icon_spec.badge_text.clone())
        });

        let gain_sub = cx.subscribe_in(
            &gain_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(value) => {
                    this.gain_preview_db = clamp_global_gain_db(value.end());
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    let db = clamp_global_gain_db(value.end());
                    this.gain_preview_db = db;
                    this.apply_global_gain(db, window, cx);
                }
            },
        );

        let presets_search_sub = cx.subscribe_in(
            &presets_search_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.presets_filter_gen = this.presets_filter_gen.wrapping_add(1);
                    cx.notify();
                }
            },
        );

        let pre_gain_sub = cx.subscribe_in(
            &peq_pre_gain_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(value) => {
                    this.ensure_custom_a_for_edit(window, cx);
                    if this.peq_pre_gain_drag_start.is_none() {
                        this.peq_pre_gain_drag_start = Some(this.current_peq_snapshot());
                    }
                    this.peq_pre_gain_db = clamp_pre_gain_db(value.end());
                    this.peq_dirty = true;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.ensure_custom_a_for_edit(window, cx);
                    let before = this
                        .peq_pre_gain_drag_start
                        .take()
                        .unwrap_or_else(|| this.current_peq_snapshot());
                    this.peq_pre_gain_db = clamp_pre_gain_db(value.end());
                    this.peq_dirty = true;
                    let after = this.current_peq_snapshot();
                    this.peq_history.push(before, &after);
                    cx.notify();
                }
            },
        );

        let game_search_sub = cx.subscribe_in(
            &game_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );

        let game_exe_sub = cx.subscribe_in(
            &game_exe_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.submit_game_rule_form(window, cx);
                }
                _ => {}
            },
        );

        let game_display_sub = cx.subscribe_in(
            &game_display_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_game_rule_form(window, cx);
                }
            },
        );

        let badge_sub = cx.subscribe_in(
            &icon_badge_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let raw = state.read(cx).value().to_string();
                    let sanitized = sanitize_badge_text(&raw);
                    if raw != sanitized {
                        state.update(cx, |s, cx| s.set_value(sanitized.clone(), window, cx));
                    }
                    this.icon_spec.badge_text = sanitized;
                    this.icon_preview = render_custom_icon(&this.icon_spec, 64);
                    cx.notify();
                }
            },
        );

        let community_search_sub = cx.subscribe_in(
            &community_search_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.fetch_community_page(1, window, cx);
                }
            },
        );

        let activation_sub = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh_game_status(cx);
            } else {
                this.close_context_menu(cx);
            }
        });

        let initial_rules_counts = (
            game_status.rules.iter().filter(|r| r.enabled).count(),
            game_status.rules.len(),
        );
        let mut view = Self {
            backend,
            tray_icon_tx,
            open_backup_webview_tx,
            focus_handle,
            active_tab: initial_tab,
            last_primary_nav_index: initial_tab.primary_index().unwrap_or(0),
            tab_transition_gen: 0,
            sidebar_collapsed,
            sidebar_toggle_gen: 0,
            language,
            device_status: DeviceStatusDto::disconnected(),
            game_status,
            official_presets,
            saved_presets,
            favorites,
            active_saved_preset_id,
            presets_search_input,
            presets_filter_gen: 0,
            stat_active_eq_key: String::new(),
            stat_active_eq_gen: 0,
            stat_game_rules_counts: initial_rules_counts,
            stat_game_rules_gen: 0,
            last_applied_preset_key: None,
            preset_apply_confirm_gen: 0,
            last_toggled_fav_key: None,
            last_fav_was_added: false,
            fav_star_anim_gen: 0,
            fav_removing_key: None,
            fav_remove_gen: 0,
            status_message: None,
            status_seq: 0,
            status_is_error: false,
            status_exiting: false,
            busy: false,
            status_synced_once: false,
            pending_refresh: false,
            gain_slider,
            gain_preview_db: 0.0,
            gain_display_from_db: 0.0,
            gain_glide_gen: 0,
            peq_bands: default_flat_bands(),
            peq_fader_gains_from: [0.0; RAYS_PEQ_BAND_COUNT],
            peq_pre_gain_db: 0.0,
            peq_pre_gain_slider,
            peq_ab: PeqAbCompare::default(),
            peq_history: PeqHistory::default(),
            peq_drag_start_snapshot: None,
            peq_pre_gain_drag_start: None,
            peq_curve_anim_from: vec![0.0; PEQ_CURVE_POINTS],
            peq_target_anim_from: None,
            peq_curve_anim_gen: 0,
            peq_drag_start_gen: 0,
            peq_drag_settle_band: None,
            peq_drag_settle_gen: 0,
            peq_hovered_chart_band: None,
            peq_chart_cursor_hz: None,
            peq_hover_anim_gen: 0,
            peq_dirty: false,
            peq_loaded_from_device: false,
            peq_fr_mode: true,
            peq_show_original_fr: true,
            peq_show_equalized_fr: true,
            peq_show_target_fr: true,
            peq_show_delta_curve: false,
            peq_show_band_curves: true,
            peq_target_curve_id: Some("vdsf_5128".to_string()),
            peq_selected_band: Some(0),
            peq_dragging_chart_band: None,
            peq_dragging_fader_band: None,
            peq_chart_bounds: Rc::new(Cell::new(Bounds::default())),
            peq_fader_bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            peq_stock_fr_db: rays_stock_fr_db(),
            peq_target_curves: target_fr_curves(),
            peq_preset_name_input,
            community_source: CommunitySource::UserShared,
            community_sort: CommunitySort::Download,
            community_search_input,
            community_page: CommunityPresetPage::default(),
            community_page_gen: 0,
            community_loading: false,
            community_loaded_once: false,
            community_error: None,
            community_applying_uuid: None,
            community_saving_uuid: None,
            game_exe_input,
            game_display_input,
            game_search_input,
            game_selected_preset: None,
            game_selected_saved_preset_id: None,
            game_picker_open: false,
            game_picker_open_gen: 0,
            game_picker_loading: false,
            running_exes: Vec::new(),
            last_added_game_rule_exe: None,
            game_rule_add_gen: 0,
            autostart_enabled,
            lightweight_mode,
            animations_enabled,
            font: prefs.font,
            auto_update_check: prefs.auto_update_check,
            update: UpdateState::Idle,
            default_tab,
            auto_pre_gain_enabled,
            game_poll_interval_secs,
            game_switch_toast_enabled,
            settings_confirm_reset: false,
            game_confirm_clear: false,
            icon_spec,
            icon_badge_input,
            icon_preview,
            main_scroll_handle: ScrollHandle::default(),
            main_smooth_scroll: motion::SmoothScrollState::default(),
            page_list_scroll_handle: ScrollHandle::default(),
            page_list_smooth_scroll: motion::SmoothScrollState::default(),
            presets_section: PresetsSection::default(),
            settings_section: SettingsSection::default(),
            quick_access_scroll_handle: ScrollHandle::default(),
            quick_access_smooth_scroll: motion::SmoothScrollState::default(),
            game_rules_scroll_handle: ScrollHandle::default(),
            game_rules_smooth_scroll: motion::SmoothScrollState::default(),
            running_exes_scroll_handle: ScrollHandle::default(),
            running_exes_smooth_scroll: motion::SmoothScrollState::default(),
            context_menu: None,
            context_menu_gen: 0,
            _subscriptions: vec![
                gain_sub,
                presets_search_sub,
                pre_gain_sub,
                community_search_sub,
                game_search_sub,
                game_exe_sub,
                game_display_sub,
                badge_sub,
                activation_sub,
            ],
        };

        view.refresh_all(window, cx);
        if initial_tab == NavTab::Community {
            view.fetch_community_page(1, window, cx);
        }
        view
    }

    fn push_toast(&mut self, msg: String, is_error: bool, cx: &mut Context<Self>) {
        self.status_message = Some(msg);
        self.status_is_error = is_error;
        self.status_exiting = false;
        self.status_seq = self.status_seq.wrapping_add(1);
        let seq = self.status_seq;
        let hold = if is_error {
            Duration::from_millis(5200)
        } else {
            Duration::from_millis(3800)
        };
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            let should_animate_exit = this
                .update(cx, |view, cx| {
                    if view.status_seq != seq || view.status_message.is_none() {
                        return false;
                    }
                    if cx.reduce_motion() {
                        view.status_message = None;
                        view.status_exiting = false;
                        cx.notify();
                        return false;
                    }
                    view.status_exiting = true;
                    cx.notify();
                    true
                })
                .unwrap_or(false);

            if should_animate_exit {
                cx.background_executor()
                    .timer(motion::DURATION_TOAST_EXIT)
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.status_seq == seq {
                        view.status_message = None;
                        view.status_exiting = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        if self.status_message.is_none() {
            return;
        }
        if cx.reduce_motion() {
            self.status_message = None;
            self.status_exiting = false;
            cx.notify();
            return;
        }
        let seq = self.status_seq;
        self.status_exiting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(motion::DURATION_TOAST_EXIT)
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.status_seq == seq {
                    view.status_message = None;
                    view.status_exiting = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn set_status_message(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.push_toast(msg.into(), false, cx);
    }

    pub(crate) fn set_error_message(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.push_toast(msg.into(), true, cx);
    }

    // --- Unified 1Terminal Floating Context Menu Engine ---

    pub(crate) fn open_context_menu(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        entries: Vec<context_menu::ContextMenuEntry<context_menu::ContextMenuAction>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entries.is_empty() {
            self.close_context_menu(cx);
            return;
        }
        self.context_menu_gen = self.context_menu_gen.wrapping_add(1);
        self.context_menu = Some(context_menu::ContextMenuState::new(
            (position.x.as_f32(), position.y.as_f32()),
            entries,
            self.context_menu_gen,
        ));
        if !self.focus_handle.is_focused(window) && !self.is_any_text_input_focused(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn context_menu_set_hover(&mut self, idx: Option<usize>, cx: &mut Context<Self>) {
        if let Some(menu) = self.context_menu.as_mut() {
            if menu.set_hover_index(idx) {
                cx.notify();
            }
        }
    }

    pub(crate) fn context_menu_move_selection(&mut self, delta: i32, cx: &mut Context<Self>) {
        if let Some(menu) = self.context_menu.as_mut() {
            if menu.move_selection(delta) {
                cx.notify();
            }
        }
    }

    pub(crate) fn context_menu_activate_selected(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = self
            .context_menu
            .as_ref()
            .and_then(|menu| menu.selected_action().cloned());
        if let Some(action) = action {
            self.invoke_context_menu_action(action, window, cx);
        } else {
            self.close_context_menu(cx);
        }
    }

    pub(crate) fn invoke_context_menu_action(
        &mut self,
        action: context_menu::ContextMenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        cx.notify();
        match action {
            context_menu::ContextMenuAction::ApplyHardwarePreset { preset_index } => {
                self.apply_preset(preset_index, window, cx);
            }
            context_menu::ContextMenuAction::ApplySavedPreset { id, title } => {
                self.apply_saved_preset(id, title, window, cx);
            }
            context_menu::ContextMenuAction::ToggleFavorite { key, label } => {
                self.toggle_favorite(key, label, cx);
            }
            context_menu::ContextMenuAction::UnpinFavorite { key, label } => {
                if self.is_favorite(&key) {
                    self.toggle_favorite(key, label, cx);
                }
            }
            context_menu::ContextMenuAction::MoveFavorite { key, target } => {
                self.move_favorite(&key, &target, cx);
            }
            context_menu::ContextMenuAction::OpenHardwareInPeq => {
                self.open_hardware_in_custom_eq(window, cx);
            }
            context_menu::ContextMenuAction::OpenSavedInPeq { id } => {
                self.load_saved_preset_to_peq(&id, window, cx);
            }
            context_menu::ContextMenuAction::CopySavedApo { id } => {
                self.copy_saved_preset_apo_to_clipboard(&id, cx);
            }
            context_menu::ContextMenuAction::DeleteSavedPreset { id } => {
                self.remove_saved_preset(&id, cx);
            }
            context_menu::ContextMenuAction::CommunityApply { uuid, title, file } => {
                self.apply_community_preset(uuid, title, file, true, window, cx);
            }
            context_menu::ContextMenuAction::CommunitySave { item, source_label } => {
                self.save_community_preset(item, source_label, window, cx);
            }
            context_menu::ContextMenuAction::CommunityLoadPeq { uuid, title, file } => {
                self.apply_community_preset(uuid, title, file, false, window, cx);
            }
            context_menu::ContextMenuAction::CommunityCopyApo { uuid, title, file } => {
                self.copy_community_preset_apo_to_clipboard(uuid, title, file, window, cx);
            }
            context_menu::ContextMenuAction::GameRuleTestApply {
                preset_index,
                saved_preset_id,
            } => {
                self.test_apply_game_rule(preset_index, saved_preset_id, window, cx);
            }
            context_menu::ContextMenuAction::GameRuleToggleEnabled {
                exe_name,
                display_name,
                preset_index,
                saved_preset_id,
                next_enabled,
            } => {
                self.toggle_game_rule(
                    &exe_name,
                    &display_name,
                    preset_index,
                    saved_preset_id,
                    next_enabled,
                    cx,
                );
            }
            context_menu::ContextMenuAction::GameRuleCopyExe { exe_name } => {
                self.copy_exe_name_to_clipboard(&exe_name, cx);
            }
            context_menu::ContextMenuAction::GameRuleDelete { exe_name } => {
                self.delete_game_rule(&exe_name, cx);
            }
            context_menu::ContextMenuAction::PeqResetBand { band_idx } => {
                self.reset_peq_band_to_zero(band_idx, window, cx);
            }
            context_menu::ContextMenuAction::PeqToggleAb => {
                self.toggle_peq_ab_compare(window, cx);
            }
            context_menu::ContextMenuAction::PeqUndo => {
                self.undo_peq(window, cx);
            }
            context_menu::ContextMenuAction::PeqRedo => {
                self.redo_peq(window, cx);
            }
            context_menu::ContextMenuAction::PeqResetAll => {
                self.reset_peq_flat(window, cx);
            }
            context_menu::ContextMenuAction::PeqCopyApo => {
                self.export_peq_apo_to_clipboard(cx);
            }
        }
    }

    pub(crate) fn open_hardware_preset_context_menu(
        &mut self,
        preset_index: u8,
        title: String,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let connected = self.device_status.connected;
        let busy = self.busy;
        let fav_key = hardware_favorite_key(preset_index);
        let is_fav = self.is_favorite(&fav_key);

        let entries = vec![
            E::Item(
                Item::new(
                    "ctx-hw-apply",
                    s.ctx_apply_rays,
                    I::Play,
                    A::ApplyHardwarePreset { preset_index },
                )
                .disabled(!connected || busy),
            ),
            E::Item(Item::new(
                "ctx-hw-pin",
                if is_fav {
                    s.ctx_unpin_quick_access
                } else {
                    s.ctx_pin_quick_access
                },
                if is_fav { I::Unpin } else { I::Pin },
                A::ToggleFavorite {
                    key: fav_key,
                    label: title,
                },
            )),
            E::Item(Item::new(
                "ctx-hw-peq",
                s.ctx_open_custom_eq,
                I::Sliders,
                A::OpenHardwareInPeq,
            )),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_saved_preset_context_menu(
        &mut self,
        id: String,
        title: String,
        allow_delete: bool,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let connected = self.device_status.connected;
        let busy = self.busy;
        let is_fav = self.is_favorite(&id);

        let mut entries = vec![
            E::Item(
                Item::new(
                    "ctx-preset-apply",
                    s.ctx_apply_rays,
                    I::Play,
                    A::ApplySavedPreset {
                        id: id.clone(),
                        title: title.clone(),
                    },
                )
                .disabled(!connected || busy),
            ),
            E::Item(Item::new(
                "ctx-preset-pin",
                if is_fav {
                    s.ctx_unpin_quick_access
                } else {
                    s.ctx_pin_quick_access
                },
                if is_fav { I::Unpin } else { I::Pin },
                A::ToggleFavorite {
                    key: id.clone(),
                    label: title,
                },
            )),
            E::Item(Item::new(
                "ctx-preset-peq",
                s.ctx_open_custom_eq,
                I::Sliders,
                A::OpenSavedInPeq { id: id.clone() },
            )),
            E::Item(Item::new(
                "ctx-preset-copy-apo",
                s.ctx_copy_apo,
                I::Copy,
                A::CopySavedApo { id: id.clone() },
            )),
        ];
        if allow_delete {
            entries.push(E::Divider);
            entries.push(E::Item(
                Item::new(
                    "ctx-preset-delete",
                    s.ctx_delete_preset,
                    I::Trash,
                    A::DeleteSavedPreset { id },
                )
                .danger(),
            ));
        }
        self.open_context_menu(position, entries, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open_quick_access_context_menu(
        &mut self,
        fav_key: String,
        label: String,
        target: &EqChoice,
        title: String,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let connected = self.device_status.connected;
        let busy = self.busy;

        let (apply_action, peq_action) = match target {
            EqChoice::Hardware(preset_index) => (
                A::ApplyHardwarePreset {
                    preset_index: *preset_index,
                },
                A::OpenHardwareInPeq,
            ),
            EqChoice::Saved(id) => (
                A::ApplySavedPreset {
                    id: id.clone(),
                    title,
                },
                A::OpenSavedInPeq { id: id.clone() },
            ),
        };
        let position_in_list = self.favorites.iter().position(|key| *key == fav_key);
        let neighbour = |offset: isize| {
            position_in_list
                .and_then(|index| index.checked_add_signed(offset))
                .and_then(|index| self.favorites.get(index).cloned())
        };
        let move_item = |id: &'static str, label, icon, target: Option<String>| {
            E::Item(
                Item::new(
                    id,
                    label,
                    icon,
                    A::MoveFavorite {
                        key: fav_key.clone(),
                        target: target.clone().unwrap_or_default(),
                    },
                )
                .disabled(target.is_none()),
            )
        };
        let move_up = move_item(
            "ctx-qa-up",
            self.language.favorite_move_up(),
            I::ArrowUp,
            neighbour(-1),
        );
        let move_down = move_item(
            "ctx-qa-down",
            self.language.favorite_move_down(),
            I::ArrowDown,
            neighbour(1),
        );

        let entries = vec![
            E::Item(
                Item::new("ctx-qa-apply", s.ctx_apply, I::Play, apply_action)
                    .disabled(!connected || busy),
            ),
            E::Item(Item::new(
                "ctx-qa-peq",
                s.ctx_open_custom_eq,
                I::Sliders,
                peq_action,
            )),
            E::Divider,
            move_up,
            move_down,
            E::Item(Item::new(
                "ctx-qa-unpin",
                s.ctx_unpin_quick_access,
                I::Unpin,
                A::UnpinFavorite {
                    key: fav_key,
                    label,
                },
            )),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_community_preset_context_menu(
        &mut self,
        item: CommunityPresetItem,
        source_label: &'static str,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let connected = self.device_status.connected;
        let busy = self.busy;
        let applying = self.community_applying_uuid.is_some();
        let saving = self.community_saving_uuid.is_some();
        let is_saved = self.saved_presets.iter().any(|p| p.id == item.uuid);

        let entries = vec![
            E::Item(
                Item::new(
                    "ctx-comm-apply",
                    s.ctx_apply_device,
                    I::Play,
                    A::CommunityApply {
                        uuid: item.uuid.clone(),
                        title: item.title.clone(),
                        file: item.file.clone(),
                    },
                )
                .disabled(!connected || busy || applying),
            ),
            E::Item(
                Item::new(
                    "ctx-comm-save",
                    if is_saved {
                        s.ctx_already_saved
                    } else {
                        s.ctx_save_to_presets
                    },
                    if is_saved { I::Check } else { I::Save },
                    A::CommunitySave {
                        item: item.clone(),
                        source_label,
                    },
                )
                .disabled(is_saved || saving),
            ),
            E::Item(
                Item::new(
                    "ctx-comm-load-peq",
                    s.ctx_load_custom_eq,
                    I::Sliders,
                    A::CommunityLoadPeq {
                        uuid: item.uuid.clone(),
                        title: item.title.clone(),
                        file: item.file.clone(),
                    },
                )
                .disabled(applying),
            ),
            E::Item(Item::new(
                "ctx-comm-copy-apo",
                s.ctx_copy_apo_short,
                I::Copy,
                A::CommunityCopyApo {
                    uuid: item.uuid,
                    title: item.title,
                    file: item.file,
                },
            )),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_game_rule_context_menu(
        &mut self,
        rule: crate::game_detector::GameRule,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let connected = self.device_status.connected;
        let busy = self.busy;
        let next_enabled = !rule.enabled;

        let entries = vec![
            E::Item(
                Item::new(
                    "ctx-rule-test",
                    s.ctx_test_apply_rule,
                    I::Play,
                    A::GameRuleTestApply {
                        preset_index: rule.preset_index,
                        saved_preset_id: rule.saved_preset_id.clone(),
                    },
                )
                .disabled(!connected || busy),
            ),
            E::Item(Item::new(
                "ctx-rule-toggle",
                if rule.enabled {
                    s.ctx_disable_rule
                } else {
                    s.ctx_enable_rule
                },
                I::Power,
                A::GameRuleToggleEnabled {
                    exe_name: rule.exe_name.clone(),
                    display_name: rule.display_name,
                    preset_index: rule.preset_index,
                    saved_preset_id: rule.saved_preset_id,
                    next_enabled,
                },
            )),
            E::Item(Item::new(
                "ctx-rule-copy-exe",
                s.ctx_copy_exe,
                I::Copy,
                A::GameRuleCopyExe {
                    exe_name: rule.exe_name.clone(),
                },
            )),
            E::Divider,
            E::Item(
                Item::new(
                    "ctx-rule-delete",
                    s.ctx_delete_rule,
                    I::Trash,
                    A::GameRuleDelete {
                        exe_name: rule.exe_name,
                    },
                )
                .danger(),
            ),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_peq_band_context_menu(
        &mut self,
        band_idx: usize,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        if band_idx >= self.peq_bands.len() {
            return;
        }
        self.peq_selected_band = Some(band_idx);
        let s = self.strings();
        let busy = self.busy;
        let comparing_flat = self.peq_ab.is_comparing_flat();
        let gain_unused = matches!(
            self.peq_bands[band_idx].filter_type,
            FilterType::Disabled | FilterType::LowPass | FilterType::HighPass
        );

        let entries = vec![
            E::Item(
                Item::new(
                    "ctx-peq-reset-band",
                    s.ctx_reset_band_zero,
                    I::Reset,
                    A::PeqResetBand { band_idx },
                )
                .badge(format!("B{}", band_idx + 1))
                .disabled(busy || comparing_flat || gain_unused),
            ),
            E::Item(
                Item::new("ctx-peq-ab", s.ctx_toggle_ab, I::Compare, A::PeqToggleAb)
                    .shortcut("B")
                    .disabled(busy),
            ),
            E::Item(
                Item::new(
                    "ctx-peq-reset-all",
                    s.ctx_reset_all_bands,
                    I::Reset,
                    A::PeqResetAll,
                )
                .disabled(busy || comparing_flat),
            ),
            E::Item(Item::new(
                "ctx-peq-copy-apo",
                s.ctx_copy_apo_short,
                I::Copy,
                A::PeqCopyApo,
            )),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_peq_chart_context_menu(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use context_menu::{
            ContextMenuAction as A, ContextMenuEntry as E, ContextMenuIcon as I,
            ContextMenuItem as Item,
        };
        let s = self.strings();
        let busy = self.busy;
        let comparing_flat = self.peq_ab.is_comparing_flat();
        let has_undo = self.peq_history.has_undo();
        let has_redo = self.peq_history.has_redo();

        let entries = vec![
            E::Item(
                Item::new("ctx-chart-ab", s.ctx_toggle_ab, I::Compare, A::PeqToggleAb)
                    .shortcut("B")
                    .disabled(busy),
            ),
            E::Item(
                Item::new("ctx-chart-undo", s.ctx_undo, I::Undo, A::PeqUndo)
                    .shortcut("Ctrl+Z")
                    .disabled(!has_undo || busy),
            ),
            E::Item(
                Item::new("ctx-chart-redo", s.ctx_redo, I::Redo, A::PeqRedo)
                    .shortcut("Ctrl+Y")
                    .disabled(!has_redo || busy),
            ),
            E::Divider,
            E::Item(
                Item::new(
                    "ctx-chart-reset-all",
                    s.ctx_reset_all_bands,
                    I::Reset,
                    A::PeqResetAll,
                )
                .disabled(busy || comparing_flat),
            ),
            E::Item(Item::new(
                "ctx-chart-copy-apo",
                s.ctx_copy_apo_short,
                I::Copy,
                A::PeqCopyApo,
            )),
        ];
        self.open_context_menu(position, entries, window, cx);
    }

    pub(crate) fn open_hardware_in_custom_eq(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switch_to_tab(NavTab::Peq, window, cx);
        if self.device_status.connected && !self.busy {
            self.read_peq_from_device(window, cx);
        }
    }

    pub(crate) fn copy_saved_preset_apo_to_clipboard(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(preset) = self
            .saved_presets
            .iter()
            .chain(self.official_presets.iter())
            .find(|p| p.id == id)
            .cloned()
        else {
            return;
        };
        let pre_gain = self
            .backend
            .compute_auto_pre_gain_if_enabled(&preset.bands)
            .unwrap_or(0.0);
        let text = format_apo_text(&preset.bands, pre_gain);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let label = compact_preset_title(&preset.title);
        let prefix = self.strings().toast_copied_apo;
        self.set_status_message(format!("{prefix} · {label}"), cx);
    }

    pub(crate) fn copy_community_preset_apo_to_clipboard(
        &mut self,
        uuid: String,
        title: String,
        file_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .saved_presets
            .iter()
            .chain(self.official_presets.iter())
            .any(|p| p.id == uuid)
        {
            self.copy_saved_preset_apo_to_clipboard(&uuid, cx);
            return;
        }
        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bands = download_community_preset_bands(&file_path)?;
                    let pre_gain = backend
                        .compute_auto_pre_gain_if_enabled(&bands)
                        .unwrap_or(0.0);
                    Ok::<String, String>(format_apo_text(&bands, pre_gain))
                })
                .await;

            let _ = this.update_in(cx, |view, _window, cx| match result {
                Ok(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    let label = compact_preset_title(&title);
                    let prefix = view.strings().toast_copied_apo;
                    view.set_status_message(format!("{prefix} · {label}"), cx);
                }
                Err(err) => {
                    view.set_error_message(view.language.msg_apo_export_failed(&err), cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn copy_exe_name_to_clipboard(&mut self, exe_name: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(exe_name.to_string()));
        let prefix = self.strings().toast_copied_exe;
        self.set_status_message(format!("{prefix}: {exe_name}"), cx);
    }

    pub(crate) fn test_apply_game_rule(
        &mut self,
        preset_index: u8,
        saved_preset_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = saved_preset_id {
            if let Some(title) = self.saved_preset_title(&id).map(str::to_string) {
                self.apply_saved_preset(id, title, window, cx);
                return;
            }
        }
        self.apply_preset(preset_index, window, cx);
    }

    pub(crate) fn reset_peq_band_to_zero(
        &mut self,
        band_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if band_idx >= self.peq_bands.len() || self.busy || self.peq_ab.is_comparing_flat() {
            return;
        }
        self.ensure_custom_a_for_edit(window, cx);
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        self.peq_bands[band_idx].gain = 0.0;
        self.peq_selected_band = Some(band_idx);
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        let toast_label = self.strings().toast_band_reset;
        self.set_status_message(format!("B{} · {toast_label}", band_idx + 1), cx);
    }

    pub(crate) fn current_peq_snapshot(&self) -> PeqSnapshot {
        PeqSnapshot::new(self.peq_bands, self.peq_pre_gain_db)
    }

    pub(crate) fn is_any_text_input_focused(&self, window: &Window, cx: &App) -> bool {
        [
            &self.presets_search_input,
            &self.peq_preset_name_input,
            &self.community_search_input,
            &self.game_exe_input,
            &self.game_display_input,
            &self.game_search_input,
            &self.icon_badge_input,
        ]
        .into_iter()
        .any(|input| input.focus_handle(cx).is_focused(window))
    }

    pub(crate) fn clear_presets_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.presets_search_input.read(cx).value().is_empty() {
            self.presets_search_input
                .update(cx, |s, cx| s.set_value("", window, cx));
            self.presets_filter_gen = self.presets_filter_gen.wrapping_add(1);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    fn handle_shortcut_action(
        &mut self,
        action: ShortcutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ShortcutAction::SwitchTab(tab) => {
                window.focus(&self.focus_handle, cx);
                self.switch_to_tab(tab, window, cx);
            }
            ShortcutAction::Refresh => {
                if self.active_tab == NavTab::Community {
                    let page = self.community_page.page_index.max(1);
                    self.fetch_community_page(page, window, cx);
                } else {
                    self.refresh_all(window, cx);
                }
            }
            ShortcutAction::FocusSearch => match self.active_tab {
                NavTab::Presets => {
                    let handle = self.presets_search_input.focus_handle(cx);
                    window.focus(&handle, cx);
                }
                NavTab::Community => {
                    let handle = self.community_search_input.focus_handle(cx);
                    window.focus(&handle, cx);
                }
                NavTab::GameMode => {
                    let handle = self.game_search_input.focus_handle(cx);
                    window.focus(&handle, cx);
                }
                _ => {}
            },
            ShortcutAction::UndoPeq => self.undo_peq(window, cx),
            ShortcutAction::RedoPeq => self.redo_peq(window, cx),
            ShortcutAction::TogglePeqAb => self.toggle_peq_ab_compare(window, cx),
            ShortcutAction::Escape => {
                if self.active_tab == NavTab::Presets
                    && !self.presets_search_input.read(cx).value().is_empty()
                {
                    self.clear_presets_search(window, cx);
                } else if self.active_tab == NavTab::Community
                    && !self.community_search_input.read(cx).value().is_empty()
                {
                    self.community_search_input
                        .update(cx, |s, cx| s.set_value("", window, cx));
                    window.focus(&self.focus_handle, cx);
                    self.fetch_community_page(1, window, cx);
                } else if self.active_tab == NavTab::GameMode && self.game_confirm_clear {
                    self.game_confirm_clear = false;
                    cx.notify();
                } else if self.active_tab == NavTab::GameMode && self.game_picker_open {
                    self.game_picker_open = false;
                    cx.notify();
                } else if self.active_tab == NavTab::GameMode
                    && !self.game_search_input.read(cx).value().is_empty()
                {
                    self.game_search_input
                        .update(cx, |s, cx| s.set_value("", window, cx));
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                } else if self.is_any_text_input_focused(window, cx) {
                    window.focus(&self.focus_handle, cx);
                } else if self.status_message.is_some() {
                    self.dismiss_toast(cx);
                }
            }
        }
    }

    fn handle_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = &event.keystroke.modifiers;
        let primary_mod = mods.control || mods.platform;
        let input_focused = self.is_any_text_input_focused(window, cx);
        let Some(action) = classify_shortcut(
            &event.keystroke.key,
            primary_mod,
            mods.shift,
            mods.alt,
            self.active_tab,
            input_focused,
        ) else {
            return;
        };
        cx.stop_propagation();
        self.handle_shortcut_action(action, window, cx);
    }

    fn current_target_curve_points(&self) -> Option<Vec<f32>> {
        self.peq_target_curve_id
            .as_deref()
            .and_then(|id| self.peq_target_curves.iter().find(|c| c.id == id))
            .map(|c| c.points_db.clone())
    }

    pub(crate) fn select_peq_target_curve(&mut self, target_id: String, cx: &mut Context<Self>) {
        if self.peq_target_curve_id.as_deref() == Some(target_id.as_str())
            && self.peq_show_target_fr
        {
            return;
        }
        self.peq_target_anim_from = self.current_target_curve_points();
        let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
        self.peq_curve_anim_from =
            evaluate_response_curve_db(&self.peq_bands, self.peq_pre_gain_db, &freqs);
        self.peq_target_curve_id = Some(target_id);
        self.peq_show_target_fr = true;
        self.peq_curve_anim_gen = self.peq_curve_anim_gen.wrapping_add(1);
        cx.notify();
    }

    fn snapshot_peq_curve_before_change(&mut self) {
        let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
        self.peq_curve_anim_from =
            evaluate_response_curve_db(&self.peq_bands, self.peq_pre_gain_db, &freqs);
        self.peq_fader_gains_from = std::array::from_fn(|i| self.peq_bands[i].gain);
        self.peq_target_anim_from = None;
        self.peq_curve_anim_gen = self.peq_curve_anim_gen.wrapping_add(1);
    }

    /// Computes a stable identity key for the top "Active EQ" summary stat card so subtle
    /// value-change transitions fire only when the displayed EQ actually changes after initial load.
    fn compute_stat_active_eq_key(&self) -> String {
        if !self.device_status.connected {
            return "offline".to_string();
        }
        if self.device_status.active_eq_index == RAYS_PEQ_INDEX {
            format!(
                "peq:{}",
                self.active_saved_preset_id.as_deref().unwrap_or("custom")
            )
        } else {
            format!("hw:{}", self.device_status.active_eq_index)
        }
    }

    /// Updates stat-card change generations only after initial sync and only when a value changed.
    fn sync_stat_change_trackers(&mut self, allow_animate: bool) {
        let next_eq_key = self.compute_stat_active_eq_key();
        if self.stat_active_eq_key.is_empty() {
            self.stat_active_eq_key = next_eq_key;
        } else if self.stat_active_eq_key != next_eq_key {
            self.stat_active_eq_key = next_eq_key;
            if allow_animate && self.status_synced_once {
                self.stat_active_eq_gen = self.stat_active_eq_gen.wrapping_add(1);
            }
        }

        let enabled_rules = self.game_status.rules.iter().filter(|r| r.enabled).count();
        let total_rules = self.game_status.rules.len();
        let next_counts = (enabled_rules, total_rules);
        if self.stat_game_rules_counts != next_counts {
            self.stat_game_rules_counts = next_counts;
            if allow_animate && self.status_synced_once {
                self.stat_game_rules_gen = self.stat_game_rules_gen.wrapping_add(1);
            }
        }
    }

    /// Cleanly exits Flat (B) compare mode back to preserved Custom (A) before a band/fader edit.
    pub(crate) fn ensure_custom_a_for_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(custom_a) = self.peq_ab.exit_to_custom_a() {
            self.peq_bands = custom_a.bands;
            self.sync_pre_gain_slider(custom_a.pre_gain_db, window, cx);
            self.set_status_message(self.language.msg_exited_flat(), cx);
            return true;
        }
        false
    }

    /// One-click A/B Quick Compare (`A: Custom` ↔ `B: Flat / Bypass`).
    /// Preserves Custom A intact, morphs the B&K 5128 curve smoothly, and previews on USB-HID when connected.
    pub(crate) fn toggle_peq_ab_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let current = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        let (next_slot, next_snap) = self.peq_ab.toggle(current);
        self.peq_bands = next_snap.bands;
        self.sync_pre_gain_slider(next_snap.pre_gain_db, window, cx);

        let label = match next_slot {
            PeqCompareSlot::FlatB => self.language.msg_comparing_flat(),
            PeqCompareSlot::CustomA => self.language.msg_active_custom(),
        };
        self.set_status_message(label, cx);

        if self.device_status.connected {
            let preview_bands = self.peq_bands;
            let preview_pre = self.peq_pre_gain_db;
            let backend = self.backend.clone();
            cx.spawn_in(window, async move |this, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move { backend.write_peq_preview(&preview_bands, preview_pre) })
                    .await;
                if let Err(err) = res {
                    let _ = this.update_in(cx, |view, _w, cx| {
                        view.set_error_message(
                            view.language
                                .msg_ab_preview_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    });
                }
            })
            .detach();
        }
    }

    pub(crate) fn undo_peq(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.peq_history.has_undo() || self.busy {
            return;
        }
        if let Some(custom_a) = self.peq_ab.exit_to_custom_a() {
            self.peq_bands = custom_a.bands;
            self.sync_pre_gain_slider(custom_a.pre_gain_db, window, cx);
        }
        let current = self.current_peq_snapshot();
        let Some(prev) = self.peq_history.undo(current) else {
            return;
        };
        self.snapshot_peq_curve_before_change();
        self.peq_bands = prev.bands;
        self.sync_pre_gain_slider(prev.pre_gain_db, window, cx);
        self.peq_dirty = true;
        self.set_status_message(self.language.msg_peq_undone(), cx);
    }

    pub(crate) fn redo_peq(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.peq_history.has_redo() || self.busy {
            return;
        }
        if let Some(custom_a) = self.peq_ab.exit_to_custom_a() {
            self.peq_bands = custom_a.bands;
            self.sync_pre_gain_slider(custom_a.pre_gain_db, window, cx);
        }
        let current = self.current_peq_snapshot();
        let Some(next) = self.peq_history.redo(current) else {
            return;
        };
        self.snapshot_peq_curve_before_change();
        self.peq_bands = next.bands;
        self.sync_pre_gain_slider(next.pre_gain_db, window, cx);
        self.peq_dirty = true;
        self.set_status_message(self.language.msg_peq_redone(), cx);
    }

    /// Opens native save dialog and writes a versioned JSON backup of Custom EQ, favourites,
    /// saved presets, and Auto Game Mode mappings.
    pub(crate) fn export_backup_via_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_context_menu(cx);
        let peq_to_export = self
            .peq_ab
            .saved_custom_a()
            .cloned()
            .unwrap_or_else(|| self.current_peq_snapshot());
        let backup = self
            .backend
            .export_user_backup(Some(CustomPeqBackup::from_array(
                peq_to_export.bands,
                peq_to_export.pre_gain_db,
            )));
        let json = match serialize_backup_json(&backup) {
            Ok(j) => j,
            Err(err) => {
                self.set_error_message(self.language.msg_backup_export_failed(&err), cx);
                return;
            }
        };
        let summary = BackupImportSummary {
            favourites_count: backup.favourites.len(),
            saved_presets_count: backup.saved_presets.len(),
            game_mappings_count: backup.game_mappings.len(),
            restored_peq: Some((peq_to_export.bands, peq_to_export.pre_gain_db)),
        };
        let toast_msg = summary.format_toast(self.language, false);
        let dir = default_backup_directory();
        let rx = cx.prompt_for_new_path(&dir, Some("moondrop-hub-backup.json"));

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = rx.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("json");
            }
            let write_res = cx
                .background_executor()
                .spawn(async move { std::fs::write(&path, json) })
                .await;
            let _ = this.update_in(cx, |view, _w, cx| match write_res {
                Ok(()) => view.set_status_message(toast_msg, cx),
                Err(err) => {
                    view.set_error_message(view.language.msg_backup_export_failed(&err), cx)
                }
            });
        })
        .detach();
    }

    /// Opens native open dialog, validates a JSON backup file, and imports it safely without
    /// ever corrupting existing user data on error.
    pub(crate) fn import_backup_via_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_context_menu(cx);
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.language.backup_import_prompt().into()),
        });
        let backend = self.backend.clone();

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let parsed = parse_backup_json(&raw)?;
                    backend
                        .import_user_backup(&parsed)
                        .map_err(|e| e.to_string())
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| match result {
                Ok(summary) => {
                    view.refresh_game_status(cx);
                    view.sync_preferences_from_backend(window, cx);
                    if let Some((bands, pre_gain)) = summary.restored_peq {
                        view.peq_ab.reset();
                        let before = view.current_peq_snapshot();
                        view.snapshot_peq_curve_before_change();
                        view.peq_bands = bands;
                        view.sync_pre_gain_slider(pre_gain, window, cx);
                        let after = view.current_peq_snapshot();
                        view.peq_history.push(before, &after);
                        view.peq_dirty = true;
                    }
                    view.set_status_message(summary.format_toast(view.language, true), cx);
                }
                Err(err) => {
                    view.set_error_message(view.language.msg_backup_import_failed(&err), cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn refresh_game_status(&mut self, cx: &mut Context<Self>) {
        if let Ok(status) = self.backend.game_mode_status() {
            self.game_status = status;
        }
        self.saved_presets = self.backend.saved_presets();
        self.favorites = self.backend.favorites();
        self.active_saved_preset_id = self.backend.active_saved_preset_id();
        self.language = self.backend.language();
        self.sync_stat_change_trackers(true);
        cx.notify();
    }

    pub(crate) fn strings(&self) -> &'static Strings {
        self.language.strings()
    }

    fn sync_input_placeholders(&self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.language.strings();
        self.presets_search_input.update(cx, |st, cx| {
            st.set_placeholder(s.presets_search_placeholder, window, cx)
        });
        self.community_search_input.update(cx, |st, cx| {
            st.set_placeholder(s.community_search_placeholder, window, cx)
        });
        self.peq_preset_name_input.update(cx, |st, cx| {
            st.set_placeholder(s.peq_save_placeholder, window, cx)
        });
        self.game_exe_input.update(cx, |st, cx| {
            st.set_placeholder(s.game_exe_placeholder, window, cx)
        });
        self.game_display_input.update(cx, |st, cx| {
            st.set_placeholder(s.game_display_placeholder, window, cx)
        });
        self.game_search_input.update(cx, |st, cx| {
            st.set_placeholder(s.game_search_placeholder, window, cx)
        });
    }

    fn sync_preferences_from_backend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prefs = self.backend.preferences();
        self.language = self.backend.language();
        self.animations_enabled = prefs.animations_enabled;
        self.default_tab = prefs.default_tab;
        self.sidebar_collapsed = self.backend.is_sidebar_collapsed();
        self.auto_pre_gain_enabled = prefs.auto_pre_gain_enabled;
        self.game_poll_interval_secs = self.backend.game_poll_interval_secs();
        self.game_switch_toast_enabled = prefs.game_switch_toast_enabled;
        apply_animations_preference(self.animations_enabled, cx);
        self.font = prefs.font;
        self.auto_update_check = prefs.auto_update_check;
        apply_font(self.font, self.language, cx);
        self.sync_input_placeholders(window, cx);
    }

    pub(crate) fn set_language(
        &mut self,
        lang: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.language == lang {
            return;
        }
        self.language = self.backend.set_language(lang);
        apply_font(self.font, self.language, cx);
        self.settings_confirm_reset = false;
        self.sync_input_placeholders(window, cx);
        let s = self.language.strings();
        self.set_status_message(
            format!("{}: {}", s.toast_language_updated, lang.native_name()),
            cx,
        );
    }

    pub(crate) fn is_favorite(&self, key: &str) -> bool {
        self.favorites.iter().any(|k| k == key)
    }

    pub(crate) fn toggle_favorite(&mut self, key: String, label: String, cx: &mut Context<Self>) {
        match self.backend.toggle_favorite(&key) {
            Ok((favs, is_fav)) => {
                self.last_toggled_fav_key = Some(key.clone());
                self.last_fav_was_added = is_fav;
                self.fav_star_anim_gen = self.fav_star_anim_gen.wrapping_add(1);

                if is_fav || cx.reduce_motion() {
                    self.fav_removing_key = None;
                    self.favorites = favs;
                } else {
                    // Keep the unpinned tile mounted briefly while it fades out smoothly,
                    // then commit the updated list cleanly without snapping.
                    self.fav_removing_key = Some(key.clone());
                    self.fav_remove_gen = self.fav_remove_gen.wrapping_add(1);
                    let remove_gen = self.fav_remove_gen;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(motion::DURATION_TOAST_EXIT)
                            .await;
                        let _ = this.update(cx, |view, cx| {
                            if view.fav_remove_gen == remove_gen {
                                view.fav_removing_key = None;
                                view.favorites = view.backend.favorites();
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }

                self.set_status_message(
                    if is_fav {
                        self.language.msg_fav_added(&label)
                    } else {
                        self.language.msg_fav_removed(&label)
                    },
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_fav_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    /// Toggles favourite for a Community EQ preset; if not yet saved offline, downloads & saves
    /// its 8 PEQ bands automatically so it works offline in Favourites & Tray Popover.
    pub(crate) fn favorite_community_preset(
        &mut self,
        item: CommunityPresetItem,
        source_label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already_offline = self.saved_presets.iter().any(|p| p.id == item.uuid)
            || self.official_presets.iter().any(|p| p.id == item.uuid);
        if already_offline {
            self.toggle_favorite(item.uuid, item.title, cx);
            return;
        }
        if self.community_saving_uuid.is_some() {
            return;
        }
        let title = item.title.clone();
        self.community_saving_uuid = Some(item.uuid.clone());
        self.status_message = Some(self.language.msg_saving_and_starring(&title));
        self.status_is_error = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bands = download_community_preset_bands(&item.file)?;
                    let preset = SavedPreset {
                        id: item.uuid,
                        title: item.title,
                        author: item.author,
                        desc: item.desc,
                        source: source_label.to_string(),
                        tags: item.tags,
                        bands: bands.to_vec(),
                    };
                    backend
                        .save_preset_and_favorite(preset)
                        .map_err(|e| e.to_string())
                })
                .await;

            let _ = this.update_in(cx, |view, _window, cx| {
                view.community_saving_uuid = None;
                match result {
                    Ok((presets, favs)) => {
                        view.saved_presets = presets;
                        view.favorites = favs;
                        view.set_status_message(view.language.msg_saved_and_pinned(&title), cx);
                    }
                    Err(err) => {
                        view.set_error_message(view.language.msg_fav_failed(&err), cx);
                    }
                }
            });
        })
        .detach();
    }

    pub(crate) fn saved_preset_title(&self, id: &str) -> Option<&str> {
        self.saved_presets
            .iter()
            .chain(self.official_presets.iter())
            .find(|p| p.id == id)
            .map(|p| p.title.as_str())
    }

    pub(crate) fn switch_to_tab(
        &mut self,
        tab: NavTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_context_menu(cx);
        if self.active_tab != tab {
            self.active_tab = tab;
            if let Some(idx) = tab.primary_index() {
                self.last_primary_nav_index = idx;
            }
            self.settings_confirm_reset = false;
            self.game_confirm_clear = false;
            self.tab_transition_gen = self.tab_transition_gen.wrapping_add(1);
            self.main_scroll_handle.set_offset(point(px(0.0), px(0.0)));
            self.main_smooth_scroll.reset();
            self.reset_page_list_scroll();
            self.game_rules_smooth_scroll.reset();
            self.running_exes_smooth_scroll.reset();
            if tab == NavTab::Community && !self.community_loaded_once {
                self.fetch_community_page(1, window, cx);
            } else {
                cx.notify();
            }
        }
    }

    /// Returns the page's list to the top, e.g. after switching section or loading another page.
    pub(crate) fn reset_page_list_scroll(&mut self) {
        self.page_list_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        self.page_list_smooth_scroll.reset();
    }

    pub(crate) fn set_presets_section(&mut self, section: PresetsSection, cx: &mut Context<Self>) {
        if self.presets_section != section {
            self.presets_section = section;
            self.reset_page_list_scroll();
            cx.notify();
        }
    }

    pub(crate) fn set_settings_section(
        &mut self,
        section: SettingsSection,
        cx: &mut Context<Self>,
    ) {
        if self.settings_section != section {
            self.settings_section = section;
            self.settings_confirm_reset = false;
            cx.notify();
        }
    }

    fn scroll_pair_mut(
        &mut self,
        target: ScrollTarget,
    ) -> (&ScrollHandle, &mut motion::SmoothScrollState, f32) {
        match target {
            ScrollTarget::Main => (&self.main_scroll_handle, &mut self.main_smooth_scroll, 1.15),
            ScrollTarget::PageList => (
                &self.page_list_scroll_handle,
                &mut self.page_list_smooth_scroll,
                1.15,
            ),
            ScrollTarget::QuickAccess => (
                &self.quick_access_scroll_handle,
                &mut self.quick_access_smooth_scroll,
                1.05,
            ),
            ScrollTarget::GameRules => (
                &self.game_rules_scroll_handle,
                &mut self.game_rules_smooth_scroll,
                1.08,
            ),
            ScrollTarget::RunningExes => (
                &self.running_exes_scroll_handle,
                &mut self.running_exes_smooth_scroll,
                1.05,
            ),
        }
    }

    pub(crate) fn handle_scroll_wheel_for(
        &mut self,
        target: ScrollTarget,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_context_menu(cx);
        if cx.reduce_motion() || event.delta.precise() {
            return;
        }
        let line_height = window.line_height();
        let delta_y: f32 = event.delta.pixel_delta(line_height).y.into();
        let (handle, state, wheel_scale) = self.scroll_pair_mut(target);
        let current_y: f32 = handle.offset().y.into();
        let max_y: f32 = handle.max_offset().y.into();
        if max_y <= 0.5 {
            return;
        }
        // For nested secondary lists, let wheel events bubble to the main page once already
        // resting at the scroll boundary in the requested direction.
        if target != ScrollTarget::Main {
            let can_scroll_in_dir =
                (delta_y < 0.0 && current_y > -max_y + 0.5) || (delta_y > 0.0 && current_y < -0.5);
            if !can_scroll_in_dir && !state.animating {
                return;
            }
        }
        cx.stop_propagation();
        let started = state.push_wheel_delta(current_y, max_y, delta_y * wheel_scale);
        if started {
            self.schedule_scroll_frame(target, window, cx);
        }
    }

    fn schedule_scroll_frame(
        &mut self,
        target: ScrollTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                let now = std::time::Instant::now();
                let (handle, state, _) = this.scroll_pair_mut(target);
                let dt = state
                    .last_tick
                    .map(|t| now.saturating_duration_since(t).as_secs_f32())
                    .unwrap_or(1.0 / 60.0);
                state.last_tick = Some(now);

                let offset = handle.offset();
                let current_y: f32 = offset.y.into();
                let max_y: f32 = handle.max_offset().y.into();

                if let Some(next_y) = state.step(current_y, max_y, dt) {
                    let still_animating = state.animating;
                    handle.set_offset(point(offset.x, px(next_y)));
                    cx.notify();
                    if still_animating {
                        this.schedule_scroll_frame(target, window, cx);
                    }
                }
            });
        });
    }

    pub(crate) fn sync_global_gain_slider(
        &mut self,
        gain_db: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped = clamp_global_gain_db(gain_db);
        self.gain_preview_db = clamped;
        self.gain_slider
            .update(cx, |slider, cx| slider.set_value(clamped, window, cx));
    }

    pub(crate) fn sync_pre_gain_slider(
        &mut self,
        pre_gain_db: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped = clamp_pre_gain_db(pre_gain_db);
        self.peq_pre_gain_db = clamped;
        self.peq_pre_gain_slider
            .update(cx, |slider, cx| slider.set_value(clamped, window, cx));
    }

    fn finish_busy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        cx.notify();
        if self.pending_refresh {
            self.pending_refresh = false;
            self.refresh_all(window, cx);
        }
    }

    /// Queries USB-HID device status off the UI thread and refreshes in-memory game mode state.
    pub fn refresh_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_all_internal(true, window, cx);
    }

    /// Called by the main poll loop when Auto Game Mode detects a game change or switches EQ.
    /// Emits a localized toast only when `game_switch_toast_enabled` is enabled in Settings.
    pub fn on_game_detector_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending_ev = self.backend.take_pending_game_switch_event();
        self.refresh_all_internal(false, window, cx);
        if self.game_switch_toast_enabled {
            if let Some(ev) = pending_ev {
                let target_name = ev
                    .saved_preset_id
                    .as_deref()
                    .and_then(|id| self.saved_preset_title(id))
                    .map(compact_preset_title)
                    .unwrap_or_else(|| {
                        self.language.preset_short_name(ev.preset_index).to_string()
                    });
                let msg = self.language.format_toast_game_switched(
                    ev.game_name.as_deref(),
                    &target_name,
                    ev.reverted,
                );
                self.set_status_message(msg, cx);
            }
        }
    }

    fn refresh_all_internal(
        &mut self,
        show_sync_toast: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_context_menu(cx);
        self.refresh_game_status(cx);
        if self.busy {
            self.pending_refresh = true;
            return;
        }
        self.pending_refresh = false;
        self.busy = true;
        if show_sync_toast {
            self.status_message = Some(self.language.msg_scanning_devices().to_string());
        }
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.get_status() })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                let was_synced = view.status_synced_once;
                view.status_synced_once = true;
                match result {
                    Ok(status) => {
                        let gain = status.global_gain_db;
                        let connected = status.connected;
                        view.device_status = status;
                        view.sync_global_gain_slider(gain, window, cx);
                        view.sync_stat_change_trackers(was_synced);
                        if show_sync_toast {
                            let msg = if connected {
                                view.strings().toast_device_synced
                            } else {
                                view.strings().toast_no_device
                            };
                            view.set_status_message(msg, cx);
                        }
                    }
                    Err(err) => {
                        view.set_error_message(
                            view.language
                                .msg_status_error(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Switches hardware EQ preset off the UI thread with immediate optimistic highlight
    /// (rolls back cleanly with an error shake if the HID write fails).
    pub(crate) fn apply_preset(
        &mut self,
        preset_index: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let prev_eq_index = self.device_status.active_eq_index;
        self.device_status.active_eq_index = preset_index;
        self.busy = true;
        self.status_message = Some(
            self.language
                .msg_applying_preset(self.language.preset_short_name(preset_index)),
        );
        self.status_is_error = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.set_eq_preset(preset_index) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.status_synced_once = true;
                match result {
                    Ok(status) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_global_gain_slider(gain, window, cx);
                        view.last_applied_preset_key = Some(hardware_favorite_key(preset_index));
                        view.preset_apply_confirm_gen =
                            view.preset_apply_confirm_gen.wrapping_add(1);
                        view.sync_stat_change_trackers(true);
                        view.set_status_message(
                            view.language
                                .msg_preset_saved(view.language.preset_short_name(preset_index)),
                            cx,
                        );
                    }
                    Err(err) => {
                        view.device_status.active_eq_index = prev_eq_index;
                        view.set_error_message(
                            view.language
                                .msg_preset_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Writes DAC global gain (`-18.0` to `0.0 dB`) to device flash off the UI thread.
    pub(crate) fn apply_global_gain(
        &mut self,
        gain_db: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let clamped = clamp_global_gain_db(gain_db);
        if (self.gain_preview_db - clamped).abs() > 0.05 {
            self.gain_display_from_db = self.gain_preview_db;
            self.gain_glide_gen = self.gain_glide_gen.wrapping_add(1);
        }
        self.sync_global_gain_slider(clamped, window, cx);
        self.busy = true;
        self.status_message = Some(self.language.msg_saving_gain(clamped));
        self.status_is_error = false;
        self.status_exiting = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.set_global_gain(clamped) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.status_synced_once = true;
                match result {
                    Ok(status) => {
                        let actual = status.global_gain_db;
                        view.device_status = status;
                        view.sync_global_gain_slider(actual, window, cx);
                        view.set_status_message(view.language.msg_gain_saved(actual), cx);
                    }
                    Err(err) => {
                        let fallback = view.device_status.global_gain_db;
                        view.sync_global_gain_slider(fallback, window, cx);
                        view.set_error_message(
                            view.language
                                .msg_gain_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Reads all 8 PEQ bands and pre-gain from hardware off the UI thread.
    pub(crate) fn read_peq_from_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status_message = Some(self.language.msg_reading_peq().to_string());
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bands = backend.read_peq_bands()?;
                    let pre_gain = backend.read_pre_gain().unwrap_or(0.0);
                    Ok::<(Vec<PeqBand>, f32), crate::error::HidError>((bands, pre_gain))
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.status_synced_once = true;
                match result {
                    Ok((bands, pre_gain)) => {
                        view.peq_ab.reset();
                        let before = view.current_peq_snapshot();
                        view.snapshot_peq_curve_before_change();
                        for (idx, band) in bands.into_iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
                            view.peq_bands[idx] = band.sanitized();
                        }
                        view.sync_pre_gain_slider(pre_gain, window, cx);
                        let after = view.current_peq_snapshot();
                        view.peq_history.push(before, &after);
                        view.peq_dirty = false;
                        view.peq_loaded_from_device = true;
                        view.set_status_message(view.language.msg_peq_loaded_from_device(), cx);
                    }
                    Err(err) => {
                        view.set_error_message(
                            view.language
                                .msg_peq_read_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Writes pre-gain and all 8 PEQ bands to Custom PEQ (slot 7) and saves to flash off the UI thread.
    pub(crate) fn apply_peq_to_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.peq_ab.is_comparing_flat() {
            self.set_status_message(self.language.msg_switch_to_custom_before_write(), cx);
            return;
        }
        let bands = self.peq_bands;
        let pre_gain = clamp_pre_gain_db(self.peq_pre_gain_db);

        self.busy = true;
        self.status_message = Some(self.language.msg_writing_peq().to_string());
        self.status_is_error = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let applied_pre = backend.set_pre_gain(pre_gain)?;
                    backend.write_peq_bands(&bands, true)?;
                    let status = backend.get_status()?;
                    Ok::<(DeviceStatusDto, f32), crate::error::HidError>((status, applied_pre))
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.status_synced_once = true;
                match result {
                    Ok((status, applied_pre)) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_global_gain_slider(gain, window, cx);
                        view.sync_pre_gain_slider(applied_pre, window, cx);
                        view.peq_dirty = false;
                        view.peq_loaded_from_device = true;
                        view.set_status_message(view.language.msg_peq_written(), cx);
                    }
                    Err(err) => {
                        view.set_error_message(
                            view.language
                                .msg_peq_write_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Resets local PEQ bands and pre-gain to flat 0.0 dB immediately (curve morphs smoothly).
    pub(crate) fn reset_peq_flat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.peq_ab.is_comparing_flat() {
            return;
        }
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        self.peq_bands = default_flat_bands();
        self.sync_pre_gain_slider(0.0, window, cx);
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        self.set_status_message(self.language.msg_peq_reset_flat(), cx);
    }

    pub(crate) fn cycle_band_filter(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if idx < self.peq_bands.len() {
            self.ensure_custom_a_for_edit(window, cx);
            let before = self.current_peq_snapshot();
            self.snapshot_peq_curve_before_change();
            self.peq_bands[idx].filter_type = next_filter_type(self.peq_bands[idx].filter_type);
            let after = self.current_peq_snapshot();
            self.peq_history.push(before, &after);
            self.peq_dirty = true;
            cx.notify();
        }
    }

    pub(crate) fn nudge_band_frequency(
        &mut self,
        idx: usize,
        delta_steps: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if idx < self.peq_bands.len() {
            self.ensure_custom_a_for_edit(window, cx);
            let before = self.current_peq_snapshot();
            self.snapshot_peq_curve_before_change();
            self.peq_bands[idx].frequency =
                step_band_frequency(self.peq_bands[idx].frequency, delta_steps);
            let after = self.current_peq_snapshot();
            self.peq_history.push(before, &after);
            self.peq_dirty = true;
            cx.notify();
        }
    }

    pub(crate) fn nudge_band_q(
        &mut self,
        idx: usize,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if idx < self.peq_bands.len() {
            self.ensure_custom_a_for_edit(window, cx);
            let before = self.current_peq_snapshot();
            self.snapshot_peq_curve_before_change();
            self.peq_bands[idx].q = step_band_q(self.peq_bands[idx].q, delta);
            let after = self.current_peq_snapshot();
            self.peq_history.push(before, &after);
            self.peq_dirty = true;
            cx.notify();
        }
    }

    pub(crate) fn nudge_band_gain(
        &mut self,
        idx: usize,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if idx < self.peq_bands.len() {
            self.ensure_custom_a_for_edit(window, cx);
            let before = self.current_peq_snapshot();
            self.snapshot_peq_curve_before_change();
            self.peq_bands[idx].gain = step_band_gain(self.peq_bands[idx].gain, delta);
            let after = self.current_peq_snapshot();
            self.peq_history.push(before, &after);
            self.peq_dirty = true;
            cx.notify();
        }
    }

    pub(crate) fn nudge_pre_gain(
        &mut self,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_custom_a_for_edit(window, cx);
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        let next = clamp_pre_gain_db(self.peq_pre_gain_db + delta);
        self.sync_pre_gain_slider(next, window, cx);
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        cx.notify();
    }

    pub(crate) fn zero_pre_gain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_custom_a_for_edit(window, cx);
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        self.sync_pre_gain_slider(0.0, window, cx);
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        cx.notify();
    }

    pub(crate) fn apply_auto_pre_gain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_custom_a_for_edit(window, cx);
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        let auto_db = calculate_auto_pre_gain_db(&self.peq_bands);
        self.sync_pre_gain_slider(auto_db, window, cx);
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        self.set_status_message(self.language.msg_auto_pre_gain_set(auto_db), cx);
    }

    /// Runs the built-in 8-band AutoEQ solver to match MOONDROP Rays Stock FR to the active Target Curve.
    pub(crate) fn run_auto_eq_to_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.peq_ab.is_comparing_flat() {
            return;
        }
        let target_curve = self
            .peq_target_curve_id
            .as_deref()
            .and_then(|id| self.peq_target_curves.iter().find(|c| c.id == id))
            .or_else(|| self.peq_target_curves.first())
            .cloned();

        let Some(target) = target_curve else {
            self.set_error_message(self.language.msg_no_target_curve(), cx);
            return;
        };

        let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        self.peq_bands = auto_eq_to_target(&self.peq_stock_fr_db, &target.points_db, &freqs);
        let auto_pre = self
            .backend
            .compute_auto_pre_gain_if_enabled(&self.peq_bands);
        if let Some(db) = auto_pre {
            self.sync_pre_gain_slider(db, window, cx);
        }
        self.peq_fr_mode = true;
        self.peq_show_target_fr = true;
        self.peq_target_curve_id = Some(target.id.clone());
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_dirty = true;
        let msg = self
            .language
            .with_auto_pre_gain(self.language.msg_auto_eq_fitted(&target.name), auto_pre);
        self.set_status_message(msg, cx);
    }

    /// Copies the current 8-band PEQ settings to the system clipboard in Equalizer APO format.
    pub(crate) fn export_peq_apo_to_clipboard(&mut self, cx: &mut Context<Self>) {
        let snap = self
            .peq_ab
            .saved_custom_a()
            .cloned()
            .unwrap_or_else(|| self.current_peq_snapshot());
        let text = format_apo_text(&snap.bands, snap.pre_gain_db);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let msg = self.strings().toast_copied_apo;
        self.set_status_message(msg, cx);
    }

    /// Reads Equalizer APO text (e.g. from squig.link / AutoEQ) from clipboard and loads it into PEQ.
    pub(crate) fn import_peq_apo_from_clipboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.peq_ab.is_comparing_flat() {
            return;
        }
        let Some(raw) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.set_error_message(self.language.msg_clipboard_empty(), cx);
            return;
        };
        match parse_apo_text(&raw) {
            Ok((bands, pre_opt)) => {
                let before = self.current_peq_snapshot();
                self.snapshot_peq_curve_before_change();
                self.peq_bands = bands;
                let next_pre = pre_opt.unwrap_or_else(|| {
                    self.backend
                        .compute_auto_pre_gain_if_enabled(&bands)
                        .unwrap_or(self.peq_pre_gain_db)
                });
                self.sync_pre_gain_slider(next_pre, window, cx);
                let after = self.current_peq_snapshot();
                self.peq_history.push(before, &after);
                self.peq_dirty = true;
                self.set_status_message(self.language.msg_apo_imported(next_pre), cx);
            }
            Err(err) => self.set_error_message(self.language.msg_apo_import_failed(&err), cx),
        }
    }

    /// Starts direct interactive dragging of the nearest PEQ band node on the FR graph.
    pub(crate) fn begin_peq_chart_drag(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_custom_a_for_edit(window, cx);
        let bounds = self.peq_chart_bounds.get();
        let Some(band_idx) = peq_view::pick_chart_band_at_position(bounds, event.position, self)
        else {
            return;
        };
        self.peq_drag_start_snapshot = Some(self.current_peq_snapshot());
        self.peq_selected_band = Some(band_idx);
        self.peq_dragging_chart_band = Some(band_idx);
        self.peq_hovered_chart_band = None;
        self.peq_drag_settle_band = None;
        self.peq_drag_start_gen = self.peq_drag_start_gen.wrapping_add(1);
        // Disable 180ms morph during live drag so the curve tracks the pointer 1:1 with zero lag.
        self.peq_curve_anim_gen = 0;
        self.apply_chart_pointer_position(band_idx, event.position, cx);
    }

    /// Updates dragged band's frequency & gain smoothly while dragging, or tracks node hover when idle.
    pub(crate) fn update_peq_chart_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(band_idx) = self.peq_dragging_chart_band {
            if event.pressed_button != Some(MouseButton::Left) {
                self.end_peq_chart_drag(cx);
                return;
            }
            self.apply_chart_pointer_position(band_idx, event.position, cx);
            return;
        }
        let bounds = self.peq_chart_bounds.get();
        let hovered = peq_view::pick_hovered_chart_band(bounds, event.position, self);
        let cursor_hz = peq_view::chart_cursor_freq_hz(bounds, event.position.x);
        if self.peq_chart_cursor_hz != cursor_hz {
            self.peq_chart_cursor_hz = cursor_hz;
            cx.notify();
        }
        if self.peq_hovered_chart_band != hovered {
            self.peq_hovered_chart_band = hovered;
            if hovered.is_some() {
                self.peq_hover_anim_gen = self.peq_hover_anim_gen.wrapping_add(1);
            }
            cx.notify();
        }
    }

    pub(crate) fn clear_peq_chart_hover(&mut self, cx: &mut Context<Self>) {
        let had_cursor = self.peq_chart_cursor_hz.take().is_some();
        if self.peq_hovered_chart_band.take().is_some() || had_cursor {
            cx.notify();
        }
    }

    pub(crate) fn end_peq_chart_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(band_idx) = self.peq_dragging_chart_band.take() {
            if let Some(before) = self.peq_drag_start_snapshot.take() {
                let after = self.current_peq_snapshot();
                self.peq_history.push(before, &after);
            }
            self.peq_drag_settle_band = Some(band_idx);
            self.peq_drag_settle_gen = self.peq_drag_settle_gen.wrapping_add(1);
            cx.notify();
        }
    }

    fn apply_chart_pointer_position(
        &mut self,
        band_idx: usize,
        pos: gpui_kit::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.peq_chart_bounds.get();
        if let Some((freq, gain)) = peq_view::chart_position_to_band_params(bounds, pos, self) {
            if let Some(band) = self.peq_bands.get_mut(band_idx) {
                band.frequency = freq;
                if !matches!(
                    band.filter_type,
                    FilterType::Disabled | FilterType::LowPass | FilterType::HighPass
                ) {
                    band.gain = gain;
                }
                self.peq_dirty = true;
                cx.notify();
            }
        }
    }

    /// Starts vertical fader drag for channel `band_idx` (`0..8`) in the 8-band mixer strip.
    pub(crate) fn begin_peq_fader_drag(
        &mut self,
        band_idx: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if band_idx >= self.peq_bands.len() {
            return;
        }
        self.ensure_custom_a_for_edit(window, cx);
        if matches!(
            self.peq_bands[band_idx].filter_type,
            FilterType::Disabled | FilterType::LowPass | FilterType::HighPass
        ) {
            self.peq_selected_band = Some(band_idx);
            cx.notify();
            return;
        }
        self.peq_drag_start_snapshot = Some(self.current_peq_snapshot());
        self.peq_selected_band = Some(band_idx);
        self.peq_dragging_fader_band = Some(band_idx);
        self.peq_curve_anim_gen = 0;
        self.apply_fader_pointer_y(band_idx, event.position.y, cx);
    }

    pub(crate) fn update_peq_fader_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(band_idx) = self.peq_dragging_fader_band else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_peq_fader_drag(cx);
            return;
        }
        self.apply_fader_pointer_y(band_idx, event.position.y, cx);
    }

    pub(crate) fn end_peq_fader_drag(&mut self, cx: &mut Context<Self>) {
        if self.peq_dragging_fader_band.take().is_some() {
            if let Some(before) = self.peq_drag_start_snapshot.take() {
                let after = self.current_peq_snapshot();
                self.peq_history.push(before, &after);
            }
            cx.notify();
        }
    }

    fn apply_fader_pointer_y(
        &mut self,
        band_idx: usize,
        pointer_y: Pixels,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.peq_fader_bounds[band_idx].get();
        let h = bounds.size.height.as_f32();
        if h <= 4.0 {
            return;
        }
        let ny = ((pointer_y.as_f32() - bounds.origin.y.as_f32()) / h).clamp(0.0, 1.0);
        // Top = +15.0 dB, Middle = 0.0 dB, Bottom = -15.0 dB
        let raw_gain = 15.0 - ny * 30.0;
        let snapped = ((raw_gain * 10.0).round() / 10.0).clamp(-15.0, 15.0);
        let clean = if snapped.abs() < 0.05 { 0.0 } else { snapped };
        self.peq_bands[band_idx].gain = clean;
        self.peq_dirty = true;
        cx.notify();
    }

    pub(crate) fn save_current_peq_as_preset(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.peq_ab.is_comparing_flat() {
            self.set_status_message(self.language.msg_switch_to_custom_before_save(), cx);
            return;
        }
        let raw_name = self.peq_preset_name_input.read(cx).value().to_string();
        let title = if raw_name.trim().is_empty() {
            self.language.custom_peq_title(self.saved_presets.len() + 1)
        } else {
            raw_name.trim().to_string()
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let preset = SavedPreset {
            id: format!("custom-{stamp}"),
            title: title.clone(),
            author: self.language.preset_author_self().to_string(),
            desc: self.language.preset_desc_self().to_string(),
            source: "Custom".to_string(),
            tags: vec!["Custom".to_string()],
            bands: self.peq_bands.to_vec(),
        };
        match self.backend.save_preset(preset) {
            Ok(presets) => {
                self.saved_presets = presets;
                self.peq_preset_name_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.set_status_message(self.language.msg_saved_offline(&title), cx);
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_save_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    // --- Community Shared Configs actions ---

    pub(crate) fn set_community_source(
        &mut self,
        source: CommunitySource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_source != source {
            self.community_source = source;
            self.fetch_community_page(1, window, cx);
        }
    }

    pub(crate) fn set_community_sort(
        &mut self,
        sort: CommunitySort,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_sort != sort {
            self.community_sort = sort;
            self.fetch_community_page(1, window, cx);
        }
    }

    pub(crate) fn fetch_community_page(
        &mut self,
        page_index: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_loading {
            return;
        }
        let product_uuid = product_uuid_for_pid(self.device_status.product_id).to_string();
        let source = self.community_source;
        let sort = self.community_sort;
        let search = self.community_search_input.read(cx).value().to_string();

        self.community_loading = true;
        self.community_loaded_once = true;
        self.reset_page_list_scroll();
        self.community_error = None;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    fetch_community_presets(
                        &product_uuid,
                        source,
                        sort,
                        &search,
                        page_index,
                        COMMUNITY_PAGE_SIZE,
                    )
                })
                .await;

            let _ = this.update_in(cx, |view, _window, cx| {
                view.community_loading = false;
                match result {
                    Ok(page) => {
                        view.community_page = page;
                        view.community_page_gen = view.community_page_gen.wrapping_add(1);
                        view.community_error = None;
                    }
                    Err(err) => {
                        view.community_error = Some(err.clone());
                        view.set_error_message(view.language.msg_community_fetch_failed(&err), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Downloads a community `.txt` PEQ preset and either loads it into the native PEQ editor
    /// (`flash_to_device = false`) or flashes it directly to hardware (`flash_to_device = true`).
    pub(crate) fn apply_community_preset(
        &mut self,
        uuid: String,
        title: String,
        file_path: String,
        flash_to_device: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_applying_uuid.is_some() || (flash_to_device && self.busy) {
            return;
        }
        self.community_applying_uuid = Some(uuid);
        if flash_to_device {
            self.busy = true;
        }
        self.status_message = Some(if flash_to_device {
            self.language.msg_downloading_and_flashing(&title)
        } else {
            self.language.msg_downloading(&title)
        });
        self.status_is_error = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bands = download_community_preset_bands(&file_path)?;
                    if flash_to_device {
                        let applied_pre = backend
                            .write_peq_bands_auto_pre_gain(&bands, true)
                            .map_err(|e| e.to_string())?;
                        let status = backend.get_status().map_err(|e| e.to_string())?;
                        Ok::<
                            (
                                [PeqBand; RAYS_PEQ_BAND_COUNT],
                                Option<(DeviceStatusDto, f32)>,
                            ),
                            String,
                        >((bands, Some((status, applied_pre))))
                    } else {
                        Ok((bands, None))
                    }
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.community_applying_uuid = None;
                match result {
                    Ok((bands, status_opt)) => {
                        view.peq_ab.reset();
                        let before = view.current_peq_snapshot();
                        view.snapshot_peq_curve_before_change();
                        view.peq_bands = bands;
                        view.peq_loaded_from_device = true;
                        if let Some((status, applied_pre)) = status_opt {
                            let gain = status.global_gain_db;
                            view.device_status = status;
                            view.sync_global_gain_slider(gain, window, cx);
                            view.sync_pre_gain_slider(applied_pre, window, cx);
                            let after = view.current_peq_snapshot();
                            view.peq_history.push(before, &after);
                            view.peq_dirty = false;
                            let msg = view.language.with_auto_pre_gain(
                                view.language.msg_flashed(&title),
                                view.auto_pre_gain_enabled.then_some(applied_pre),
                            );
                            view.set_status_message(msg, cx);
                        } else {
                            let auto_pre = view
                                .backend
                                .compute_auto_pre_gain_if_enabled(&view.peq_bands);
                            if let Some(db) = auto_pre {
                                view.sync_pre_gain_slider(db, window, cx);
                            }
                            let after = view.current_peq_snapshot();
                            view.peq_history.push(before, &after);
                            view.peq_dirty = true;
                            view.active_tab = NavTab::Peq;
                            view.last_primary_nav_index = 1;
                            view.tab_transition_gen = view.tab_transition_gen.wrapping_add(1);
                            let msg = view.language.with_auto_pre_gain(
                                view.language.msg_loaded_into_editor(&title),
                                auto_pre,
                            );
                            view.set_status_message(msg, cx);
                        }
                    }
                    Err(err) => {
                        view.set_error_message(view.language.msg_preset_failed(&err), cx);
                    }
                }
                if flash_to_device {
                    view.finish_busy(window, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Downloads a website preset's 8 PEQ bands and saves it permanently in the local app library
    /// (`saved-presets.json`) so it works offline in Presets, Tray Popover, and Auto Game Mode.
    pub(crate) fn save_community_preset(
        &mut self,
        item: CommunityPresetItem,
        source_label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.community_saving_uuid.is_some() {
            return;
        }
        let title = item.title.clone();
        self.community_saving_uuid = Some(item.uuid.clone());
        self.status_message = Some(self.language.msg_saving_to_app(&title));
        self.status_is_error = false;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bands = download_community_preset_bands(&item.file)?;
                    let preset = SavedPreset {
                        id: item.uuid,
                        title: item.title,
                        author: item.author,
                        desc: item.desc,
                        source: source_label.to_string(),
                        tags: item.tags,
                        bands: bands.to_vec(),
                    };
                    backend.save_preset(preset).map_err(|e| e.to_string())
                })
                .await;

            let _ = this.update_in(cx, |view, _window, cx| {
                view.community_saving_uuid = None;
                match result {
                    Ok(presets) => {
                        view.saved_presets = presets;
                        view.set_status_message(view.language.msg_saved_to_app(&title), cx);
                    }
                    Err(err) => {
                        view.set_error_message(view.language.msg_save_failed(&err), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Removes an offline saved website preset from the app library (and clears any game rules using it).
    pub(crate) fn remove_saved_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        let removed_title = self
            .saved_preset_title(id)
            .unwrap_or(self.language.saved_preset_fallback())
            .to_string();
        match self.backend.remove_saved_preset(id) {
            Ok(presets) => {
                self.saved_presets = presets;
                self.favorites = self.backend.favorites();
                self.active_saved_preset_id = self.backend.active_saved_preset_id();
                if self.game_selected_saved_preset_id.as_deref() == Some(id) {
                    self.game_selected_saved_preset_id = None;
                }
                if let Ok(gs) = self.backend.game_mode_status() {
                    self.game_status = gs;
                }
                self.set_status_message(self.language.msg_removed_from_app(&removed_title), cx);
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_remove_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    /// Flashes an offline saved website preset directly to hardware (`Slot 7`) off the UI thread.
    pub(crate) fn apply_saved_preset(
        &mut self,
        id: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let prev_eq = self.device_status.active_eq_index;
        let prev_saved = self.active_saved_preset_id.clone();
        self.device_status.active_eq_index = RAYS_PEQ_INDEX;
        self.active_saved_preset_id = Some(id.clone());
        self.busy = true;
        self.status_message = Some(self.language.msg_flashing(&title));
        self.status_is_error = false;
        cx.notify();

        let id_confirm = id.clone();
        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.apply_saved_preset(&id) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.status_synced_once = true;
                match result {
                    Ok((status, bands)) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_global_gain_slider(gain, window, cx);
                        view.active_saved_preset_id = view.backend.active_saved_preset_id();
                        view.last_applied_preset_key = Some(id_confirm);
                        view.preset_apply_confirm_gen =
                            view.preset_apply_confirm_gen.wrapping_add(1);
                        view.sync_stat_change_trackers(true);
                        view.peq_ab.reset();
                        let before = view.current_peq_snapshot();
                        view.snapshot_peq_curve_before_change();
                        for (i, b) in bands.into_iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
                            view.peq_bands[i] = b;
                        }
                        let auto_pre = view
                            .backend
                            .compute_auto_pre_gain_if_enabled(&view.peq_bands);
                        if let Some(db) = auto_pre {
                            view.sync_pre_gain_slider(db, window, cx);
                        }
                        let after = view.current_peq_snapshot();
                        view.peq_history.push(before, &after);
                        view.peq_loaded_from_device = true;
                        view.peq_dirty = false;
                        let msg = view.language.with_auto_pre_gain(
                            view.language.msg_saved_preset_active(&title),
                            auto_pre,
                        );
                        view.set_status_message(msg, cx);
                    }
                    Err(err) => {
                        view.device_status.active_eq_index = prev_eq;
                        view.active_saved_preset_id = prev_saved;
                        view.set_error_message(
                            view.language
                                .msg_flash_failed(&view.language.describe_error(&err)),
                            cx,
                        );
                    }
                }
                view.finish_busy(window, cx);
            });
        })
        .detach();
    }

    /// Loads an offline saved or bundled Official MOONDROP preset into the native PEQ editor.
    pub(crate) fn load_saved_preset_to_peq(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) = self
            .saved_presets
            .iter()
            .chain(self.official_presets.iter())
            .find(|p| p.id == id)
            .cloned()
        else {
            return;
        };
        self.peq_ab.reset();
        let before = self.current_peq_snapshot();
        self.snapshot_peq_curve_before_change();
        for (i, b) in preset
            .bands
            .into_iter()
            .take(RAYS_PEQ_BAND_COUNT)
            .enumerate()
        {
            self.peq_bands[i] = b;
        }
        let auto_pre = self
            .backend
            .compute_auto_pre_gain_if_enabled(&self.peq_bands);
        if let Some(db) = auto_pre {
            self.sync_pre_gain_slider(db, window, cx);
        }
        let after = self.current_peq_snapshot();
        self.peq_history.push(before, &after);
        self.peq_loaded_from_device = true;
        self.peq_dirty = true;
        self.active_tab = NavTab::Peq;
        self.last_primary_nav_index = 1;
        self.tab_transition_gen = self.tab_transition_gen.wrapping_add(1);
        self.main_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.main_smooth_scroll.reset();
        let msg = self.language.with_auto_pre_gain(
            self.language.msg_loaded_into_editor(&preset.title),
            auto_pre,
        );
        self.set_status_message(msg, cx);
    }

    // --- Auto Game Mode actions ---

    pub(crate) fn set_game_mode_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        match self.backend.set_game_mode_enabled(enabled) {
            Ok(status) => {
                self.game_status = status;
                self.set_status_message(
                    if enabled {
                        self.language.msg_game_mode_on()
                    } else {
                        self.language.msg_game_mode_off()
                    },
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_game_mode_error(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn set_game_mode_revert_on_exit(&mut self, revert: bool, cx: &mut Context<Self>) {
        match self.backend.set_game_mode_revert_on_exit(revert) {
            Ok(status) => {
                self.game_status = status;
                self.set_status_message(
                    if revert {
                        self.language.msg_revert_on()
                    } else {
                        self.language.msg_revert_off()
                    },
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_game_mode_error(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn set_game_mode_default_preset(
        &mut self,
        preset_index: u8,
        cx: &mut Context<Self>,
    ) {
        match self.backend.set_game_mode_default_preset(preset_index) {
            Ok(status) => {
                self.game_status = status;
                self.set_status_message(
                    self.language
                        .msg_exit_preset_set(self.language.preset_short_name(preset_index)),
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_game_mode_error(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn submit_game_rule_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_exe = self.game_exe_input.read(cx).value().to_string();
        let norm_exe = normalize_exe_name(&raw_exe);
        if norm_exe.is_empty() {
            self.set_status_message(self.language.msg_enter_exe_first(), cx);
            return;
        }
        let saved_id = self.game_selected_saved_preset_id.clone();
        let preset_idx = if saved_id.is_some() {
            RAYS_PEQ_INDEX
        } else if let Some(idx) = self.game_selected_preset {
            idx
        } else {
            self.set_status_message(self.language.msg_choose_eq_first(), cx);
            return;
        };
        let raw_display = self.game_display_input.read(cx).value().to_string();
        let display_name = derive_display_name(&norm_exe, &raw_display);
        let target_label = saved_id
            .as_deref()
            .and_then(|id| self.saved_preset_title(id))
            .map(|t| format!("★ {t}"))
            .unwrap_or_else(|| self.language.preset_short_name(preset_idx).to_string());

        match self.backend.upsert_game_rule_with_saved(
            &norm_exe,
            &display_name,
            preset_idx,
            saved_id,
            true,
        ) {
            Ok(status) => {
                self.game_status = status;
                self.last_added_game_rule_exe = Some(norm_exe.clone());
                self.game_rule_add_gen = self.game_rule_add_gen.wrapping_add(1);
                self.sync_stat_change_trackers(true);
                self.game_exe_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.game_display_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.game_selected_preset = None;
                self.game_selected_saved_preset_id = None;
                self.set_status_message(
                    self.language
                        .msg_rule_assigned(&display_name, &norm_exe, &target_label),
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_rule_save_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn toggle_game_rule(
        &mut self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        saved_preset_id: Option<String>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        match self.backend.upsert_game_rule_with_saved(
            exe_name,
            display_name,
            preset_index,
            saved_preset_id,
            enabled,
        ) {
            Ok(status) => {
                self.game_status = status;
                self.sync_stat_change_trackers(true);
                self.set_status_message(
                    if enabled {
                        self.language.msg_rule_enabled(display_name)
                    } else {
                        self.language.msg_rule_disabled(display_name)
                    },
                    cx,
                );
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_rule_save_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn quick_fill_game(
        &mut self,
        exe_name: &str,
        display_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.game_exe_input
            .update(cx, |s, cx| s.set_value(exe_name.to_string(), window, cx));
        self.game_display_input.update(cx, |s, cx| {
            s.set_value(display_name.to_string(), window, cx)
        });
        self.set_status_message(self.language.msg_game_selected_pick_eq(display_name), cx);
    }

    pub(crate) fn load_rule_into_form(
        &mut self,
        exe_name: &str,
        display_name: &str,
        preset_index: u8,
        saved_preset_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.game_exe_input
            .update(cx, |s, cx| s.set_value(exe_name.to_string(), window, cx));
        self.game_display_input.update(cx, |s, cx| {
            s.set_value(display_name.to_string(), window, cx)
        });
        self.game_selected_preset = if saved_preset_id.is_some() {
            None
        } else {
            Some(preset_index)
        };
        self.game_selected_saved_preset_id = saved_preset_id;
        self.set_status_message(self.language.msg_rule_loaded(exe_name), cx);
    }

    pub(crate) fn delete_game_rule(&mut self, exe_name: &str, cx: &mut Context<Self>) {
        match self.backend.remove_game_rule(exe_name) {
            Ok(status) => {
                self.game_status = status;
                self.sync_stat_change_trackers(true);
                self.set_status_message(self.language.msg_rule_removed(exe_name), cx);
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_remove_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn reset_game_rules(&mut self, cx: &mut Context<Self>) {
        self.game_confirm_clear = false;
        match self.backend.reset_game_rules() {
            Ok(status) => {
                self.game_status = status;
                self.sync_stat_change_trackers(true);
                self.set_status_message(self.language.msg_rules_cleared(), cx);
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_remove_failed(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn toggle_running_exe_picker(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.game_picker_open = !self.game_picker_open;
        self.running_exes_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        self.running_exes_smooth_scroll.reset();
        if self.game_picker_open {
            self.game_picker_open_gen = self.game_picker_open_gen.wrapping_add(1);
            self.refresh_running_exes(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn refresh_running_exes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.game_picker_loading {
            return;
        }
        self.game_picker_loading = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { backend.list_running_exes() })
                .await;

            let _ = this.update_in(cx, |view, _window, cx| {
                view.game_picker_loading = false;
                view.running_exes = list;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn select_running_exe(
        &mut self,
        exe: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.game_exe_input
            .update(cx, |s, cx| s.set_value(exe.to_string(), window, cx));
        self.set_status_message(self.language.msg_exe_selected(exe), cx);
    }

    // --- Settings & Live Tray Icon Editor actions ---

    pub(crate) fn move_favorite(&mut self, key: &str, target: &str, cx: &mut Context<Self>) {
        self.favorites = self.backend.move_favorite(key, target);
        cx.notify();
    }

    pub(crate) fn set_font(&mut self, font: AppFont, cx: &mut Context<Self>) {
        self.backend.set_font(font);
        self.font = font;
        apply_font(font, self.language, cx);
        cx.notify();
    }

    pub(crate) fn set_auto_update_check(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.backend.set_auto_update_check(enabled);
        self.auto_update_check = enabled;
        cx.notify();
    }

    /// Looks for a new version shortly after the window opens, if the user allows it. Stays
    /// silent unless there is one.
    pub fn start_auto_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.auto_update_check {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.check_for_updates(true, window, cx);
            });
        })
        .detach();
    }

    pub(crate) fn check_for_updates(
        &mut self,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.update.is_busy() {
            return;
        }
        self.update = UpdateState::Checking;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { updater::check() })
                .await;
            let _ = this.update_in(cx, |view, _window, cx| {
                view.update = match result {
                    Ok(Some(release)) => {
                        if automatic {
                            let msg = view.language.update_available_toast(&release.version);
                            view.set_status_message(msg, cx);
                        }
                        UpdateState::Available(release)
                    }
                    Ok(None) => UpdateState::UpToDate,
                    // Being offline at startup is not worth an error.
                    Err(_) if automatic => UpdateState::Idle,
                    Err(err) => UpdateState::Failed(err),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Downloads and starts the installer, then closes the app so it can be replaced.
    pub(crate) fn install_update(
        &mut self,
        installer: updater::Installer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.update.is_busy() {
            return;
        }
        let received = Arc::new(AtomicU64::new(0));
        self.update = UpdateState::Downloading {
            received: received.clone(),
            total: installer.size,
        };
        cx.notify();

        // Repaints the percentage while the download runs.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let downloading = this.update(cx, |view, cx| {
                cx.notify();
                matches!(view.update, UpdateState::Downloading { .. })
            });
            if !downloading.unwrap_or(false) {
                break;
            }
        })
        .detach();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = updater::download(&installer, &received)?;
                    updater::launch_installer(&path)
                })
                .await;
            let _ = this.update_in(cx, |view, _window, cx| {
                view.update = match result {
                    Ok(()) => {
                        view.backend.request_quit();
                        UpdateState::Installing
                    }
                    Err(err) => UpdateState::Failed(err),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn set_animations_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let actual = self.backend.set_animations_enabled(enabled);
        self.animations_enabled = actual;
        apply_animations_preference(actual, cx);
        let s = self.strings();
        let msg = if actual {
            s.toast_animations_on
        } else {
            s.toast_animations_off
        };
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_sidebar_collapsed_pref(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.sidebar_collapsed = self.backend.set_sidebar_collapsed(collapsed);
        self.sidebar_toggle_gen = self.sidebar_toggle_gen.wrapping_add(1);
        cx.notify();
    }

    pub(crate) fn set_default_tab(&mut self, tab: DefaultTab, cx: &mut Context<Self>) {
        let actual = self.backend.set_default_tab(tab);
        self.default_tab = actual;
        let s = self.strings();
        let tab_label = nav_tab_for_default(actual).localized_label(s);
        let msg = self.language.format_toast_default_tab(tab_label);
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_auto_pre_gain_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let actual = self.backend.set_auto_pre_gain_enabled(enabled);
        self.auto_pre_gain_enabled = actual;
        let s = self.strings();
        let msg = if actual {
            s.toast_auto_pre_gain_on
        } else {
            s.toast_auto_pre_gain_off
        };
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_game_poll_interval_secs(&mut self, secs: u64, cx: &mut Context<Self>) {
        let actual = self.backend.set_game_poll_interval_secs(secs);
        self.game_poll_interval_secs = actual;
        let msg = self.language.format_toast_game_interval(actual);
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_game_switch_toast_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let actual = self.backend.set_game_switch_toast_enabled(enabled);
        self.game_switch_toast_enabled = actual;
        let s = self.strings();
        let msg = if actual {
            s.toast_game_toast_on
        } else {
            s.toast_game_toast_off
        };
        self.set_status_message(msg, cx);
    }

    pub(crate) fn open_config_folder(&mut self, cx: &mut Context<Self>) {
        let dir = self.backend.data_dir_path();
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(target_os = "windows")]
        let spawn_res = std::process::Command::new("explorer.exe").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let spawn_res = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let spawn_res = std::process::Command::new("xdg-open").arg(&dir).spawn();

        match spawn_res {
            Ok(_) => {
                let msg = self.strings().toast_opened_config_folder;
                self.set_status_message(msg, cx);
            }
            Err(err) => self.set_error_message(self.language.msg_open_folder_failed(&err), cx),
        }
    }

    pub(crate) fn reset_preferences_to_defaults(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _defaults = self.backend.reset_preferences_to_defaults();
        self.settings_confirm_reset = false;
        self.sync_preferences_from_backend(window, cx);
        let msg = self.strings().toast_prefs_reset;
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_autostart_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        match self.backend.set_autostart_enabled(enabled) {
            Ok(actual) => {
                self.autostart_enabled = actual;
                let s = self.strings();
                let msg = if actual {
                    s.toast_autostart_on
                } else {
                    s.toast_autostart_off
                };
                self.set_status_message(msg, cx);
            }
            Err(err) => self.set_error_message(
                self.language
                    .msg_autostart_error(&self.language.describe_error(&err)),
                cx,
            ),
        }
    }

    pub(crate) fn set_lightweight_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let actual = self.backend.set_lightweight_mode(enabled);
        self.lightweight_mode = actual;
        let s = self.strings();
        let msg = if actual {
            s.toast_lightweight_on
        } else {
            s.toast_lightweight_off
        };
        self.set_status_message(msg, cx);
    }

    pub(crate) fn set_icon_shape(&mut self, shape: IconShape, cx: &mut Context<Self>) {
        self.icon_spec.shape = shape;
        self.icon_preview = render_custom_icon(&self.icon_spec, 64);
        cx.notify();
    }

    pub(crate) fn set_icon_glyph(&mut self, glyph: IconGlyph, cx: &mut Context<Self>) {
        self.icon_spec.glyph = glyph;
        self.icon_preview = render_custom_icon(&self.icon_spec, 64);
        cx.notify();
    }

    pub(crate) fn set_icon_color(&mut self, color_rgb: [u8; 3], cx: &mut Context<Self>) {
        self.icon_spec.color_rgb = color_rgb;
        self.icon_preview = render_custom_icon(&self.icon_spec, 64);
        cx.notify();
    }

    pub(crate) fn apply_custom_tray_icon(&mut self, cx: &mut Context<Self>) {
        let img = render_custom_icon(&self.icon_spec, 64);
        match self.backend.save_custom_icon(&img) {
            Ok(()) => {
                self.icon_preview = img.clone();
                if let Some(tx) = &self.tray_icon_tx {
                    let _ = tx.send(img);
                }
                let msg = self.strings().toast_icon_applied;
                self.set_status_message(msg, cx);
            }
            Err(err) => {
                self.set_error_message(
                    self.language
                        .msg_icon_failed(&self.language.describe_error(&err)),
                    cx,
                );
            }
        }
    }

    pub(crate) fn reset_tray_icon(&mut self, cx: &mut Context<Self>) {
        match self.backend.reset_custom_icon() {
            Ok(default_img) => {
                self.icon_preview = default_img.clone();
                if let Some(tx) = &self.tray_icon_tx {
                    let _ = tx.send(default_img);
                }
                let msg = self.strings().toast_icon_reset;
                self.set_status_message(msg, cx);
            }
            Err(err) => {
                self.set_error_message(
                    self.language
                        .msg_icon_failed(&self.language.describe_error(&err)),
                    cx,
                );
            }
        }
    }

    pub(crate) fn toggle_sidebar_collapsed(&mut self, cx: &mut Context<Self>) {
        self.close_context_menu(cx);
        let next = !self.sidebar_collapsed;
        self.sidebar_collapsed = self.backend.set_sidebar_collapsed(next);
        self.sidebar_toggle_gen = self.sidebar_toggle_gen.wrapping_add(1);
        cx.notify();
    }

    pub(crate) fn open_web_hub_backup(&self) {
        if let Some(tx) = &self.open_backup_webview_tx {
            let _ = tx.send(());
        }
    }

    /// 1Terminal-inspired 40px integrated top bar on `#0b0c0e` canvas with native Windows
    /// `WindowControlArea::Drag / Min / Max / Close` hit-testing.
    fn render_top_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let status = &self.device_status;
        let connected = status.connected;
        let busy = self.busy;
        let sidebar_collapsed = self.sidebar_collapsed;
        let is_maximized = window.is_maximized();
        let active_tab = self.active_tab;
        let current_lang = self.language;

        let detected_game = self
            .game_status
            .detected_game_name
            .clone()
            .or_else(|| self.game_status.detected_exe.clone());

        let device_pill_text = if connected {
            format!("{} · FW {}", status.product_name, status.firmware_version)
        } else {
            s.offline_local_mode.to_string()
        };

        div()
            .w_full()
            .h(px(40.0))
            .flex_shrink_0()
            .bg(rgb(palette::BG_APP))
            .pl(px(8.0))
            .flex()
            .items_center()
            // Left cluster (outside Drag region so clicks always route to GPUI)
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        // Sidebar collapse toggle button (28×28)
                        div()
                            .id("topbar-sidebar-toggle")
                            .size(px(28.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette::BG_TOPBAR_CONTROL))
                            .border_1()
                            .border_color(if sidebar_collapsed {
                                rgba(palette::ACCENT_BORDER)
                            } else {
                                rgb(palette::BORDER_PANEL)
                            })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| {
                                s.bg(rgb(palette::BG_HOVER))
                                    .border_color(rgb(palette::BORDER))
                            })
                            .active(|s| s.bg(rgb(palette::BG_PANEL)))
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.toggle_sidebar_collapsed(cx);
                            }))
                            .child(
                                div().size(px(14.0)).child(
                                    canvas(
                                        |_b, _w, _cx| (),
                                        move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                            paint_sidebar_toggle_icon(
                                                bounds,
                                                sidebar_collapsed,
                                                if sidebar_collapsed {
                                                    palette::ACCENT
                                                } else {
                                                    palette::TEXT_SECONDARY
                                                },
                                                window,
                                            );
                                        },
                                    )
                                    .size_full(),
                                ),
                            ),
                    )
                    .child(
                        // Device / Environment status capsule pill
                        div()
                            .id("topbar-device-pill")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(rgb(palette::BG_TOPBAR_CONTROL))
                            .border_1()
                            .border_color(rgb(palette::BORDER_PANEL))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .hover(|s| {
                                s.bg(rgb(palette::BG_HOVER))
                                    .border_color(rgb(palette::BORDER))
                            })
                            .active(|s| s.bg(rgb(palette::BG_PANEL)))
                            .on_click(cx.listener(|this, _ev, window, cx| {
                                this.refresh_all(window, cx);
                            }))
                            .child(div().size(px(6.0)).flex_shrink_0().rounded(px(99.0)).bg(
                                if connected {
                                    rgb(palette::SUCCESS)
                                } else {
                                    rgb(palette::TEXT_MUTED)
                                },
                            ))
                            .child(
                                div()
                                    .max_w(px(200.0))
                                    .truncate()
                                    .text_size(px(11.5))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(if connected {
                                        rgb(palette::TEXT_PRIMARY)
                                    } else {
                                        rgb(palette::TEXT_SECONDARY)
                                    })
                                    .child(device_pill_text),
                            )
                            .when_some(detected_game, |pill, game_name| {
                                pill.child(
                                    div()
                                        .max_w(px(110.0))
                                        .px(px(6.0))
                                        .py(px(1.0))
                                        .rounded(px(99.0))
                                        .bg(rgba(0x2dd48f22))
                                        .border_1()
                                        .border_color(rgba(0x2dd48f55))
                                        .truncate()
                                        .text_size(px(10.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette::SUCCESS))
                                        .child(game_name),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child("⌄"),
                            ),
                    ),
            )
            // Center: Page icon + title inside native WindowControlArea::Drag region
            .child(
                div()
                    .id("topbar-drag-center")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(7.0))
                    .child(
                        div().size(px(14.0)).flex_shrink_0().child(
                            canvas(
                                |_b, _w, _cx| (),
                                move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                    paint_rail_icon(
                                        bounds,
                                        active_tab,
                                        palette::TEXT_SECONDARY,
                                        window,
                                    );
                                },
                            )
                            .size_full(),
                        ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(rgb(palette::TEXT_PRIMARY))
                            .child(active_tab.localized_label(s)),
                    ),
            )
            // Right cluster: Quick language switcher + Refresh icon button + native Windows caption controls
            .child(
                div()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id("topbar-lang-btn")
                            .h(px(26.0))
                            .px(px(8.0))
                            .mr(px(6.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette::BG_TOPBAR_CONTROL))
                            .border_1()
                            .border_color(rgb(palette::BORDER_PANEL))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(rgb(palette::TEXT_SECONDARY))
                            .hover(|st| {
                                st.bg(rgb(palette::BG_HOVER))
                                    .border_color(rgba(palette::ACCENT_BORDER))
                                    .text_color(rgb(palette::ACCENT))
                            })
                            .active(|st| st.bg(rgb(palette::BG_PANEL)))
                            .on_click(cx.listener(move |this, _ev, window, cx| {
                                this.switch_to_tab(NavTab::Settings, window, cx);
                                this.set_settings_section(SettingsSection::General, cx);
                            }))
                            .child(current_lang.short_code()),
                    )
                    .child(
                        div()
                            .id("topbar-refresh-btn")
                            .size(px(28.0))
                            .mr(px(6.0))
                            .rounded(px(7.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!busy, |el| {
                                el.hover(|s| s.bg(rgb(palette::BG_TILE)))
                                    .active(|s| s.bg(rgb(palette::BG_PANEL)))
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        if this.active_tab == NavTab::Community {
                                            let page = this.community_page.page_index.max(1);
                                            this.fetch_community_page(page, window, cx);
                                        } else {
                                            this.refresh_all(window, cx);
                                        }
                                    }))
                            })
                            .when(busy, |el| el.opacity(0.65))
                            .child(
                                div().size(px(14.0)).child(
                                    canvas(
                                        |_b, _w, _cx| (),
                                        move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                            paint_refresh_icon(
                                                bounds,
                                                if busy {
                                                    palette::ACCENT
                                                } else {
                                                    palette::TEXT_SECONDARY
                                                },
                                                window,
                                            );
                                        },
                                    )
                                    .size_full(),
                                ),
                            ),
                    )
                    .child(render_window_caption_button(
                        "win-caption-min",
                        WindowControlArea::Min,
                        CaptionKind::Minimize,
                    ))
                    .child(render_window_caption_button(
                        "win-caption-max",
                        WindowControlArea::Max,
                        if is_maximized {
                            CaptionKind::Restore
                        } else {
                            CaptionKind::Maximize
                        },
                    ))
                    .child(render_window_caption_button(
                        "win-caption-close",
                        WindowControlArea::Close,
                        CaptionKind::Close,
                    )),
            )
    }

    /// 1Terminal-style floating left navigation card (`204px` wide, `12px` radius, `#121316` surface,
    /// `1px #1e2026` border): brand badge, primary nav, Quick Access / Pinned panel, and Settings footer.
    fn render_floating_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        const TOP_TABS: [NavTab; 4] = [
            NavTab::Presets,
            NavTab::Peq,
            NavTab::Community,
            NavTab::GameMode,
        ];
        let s = self.strings();
        let active_tab = self.active_tab;
        let settings_active = active_tab == NavTab::Settings;
        let connected = self.device_status.connected;
        let active_eq_index = self.device_status.active_eq_index;
        let active_saved_id = self.active_saved_preset_id.as_deref();
        let busy = self.busy;
        let has_web_hub = self.open_backup_webview_tx.is_some();

        // Gather live auto-game + pinned favourites for Quick Access
        let detected_game = self
            .game_status
            .detected_game_name
            .clone()
            .or_else(|| self.game_status.detected_exe.clone());
        struct QuickAccessItem {
            key: String,
            /// Full title, needed to apply a saved preset and to find its icon.
            title: String,
            label: SharedString,
            is_active: bool,
            target: EqChoice,
        }

        let quick_items: Vec<QuickAccessItem> = self
            .favorites
            .iter()
            .filter_map(|key| {
                if let Some(hw_idx) = parse_hardware_favorite_key(key) {
                    let meta = PRESETS.iter().find(|p| p.index == hw_idx)?;
                    let title = s.hw_title(meta.index, meta.title);
                    return Some(QuickAccessItem {
                        key: key.clone(),
                        title: title.to_string(),
                        label: title.into(),
                        is_active: connected && active_eq_index == hw_idx,
                        target: EqChoice::Hardware(hw_idx),
                    });
                }
                let preset = self
                    .saved_presets
                    .iter()
                    .chain(self.official_presets.iter())
                    .find(|p| p.id == *key)?;
                Some(QuickAccessItem {
                    key: key.clone(),
                    title: preset.title.clone(),
                    label: compact_preset_title(&preset.title).into(),
                    is_active: connected
                        && active_eq_index == RAYS_PEQ_INDEX
                        && active_saved_id == Some(preset.id.as_str()),
                    target: EqChoice::Saved(preset.id.clone()),
                })
            })
            .collect();
        // Only worth saying while there is something to reorder and room to say it.
        let show_reorder_hint = (2..=5).contains(&quick_items.len());
        let lang = self.language;
        let has_quick_entries = detected_game.is_some() || !quick_items.is_empty();
        let sidebar_open_target = if self.sidebar_collapsed {
            0.0_f32
        } else {
            1.0_f32
        };
        let is_primary_active = active_tab.primary_index().is_some();
        let nav_pill_target_y = motion::nav_indicator_top_px(
            active_tab
                .primary_index()
                .unwrap_or(self.last_primary_nav_index),
        );
        let nav_pill_vis_target = if is_primary_active { 1.0_f32 } else { 0.0_f32 };

        let inner_stack = div()
            .w(px(motion::SIDEBAR_WIDTH_PX))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            // Brand Header: Electric Cyan 28x28 rounded square + MOONDROP HUB
            .child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .pt(px(14.0))
                    .pb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_shrink_0()
                            .rounded(px(7.0))
                            .bg(rgb(palette::ACCENT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div().size(px(16.0)).child(
                                    canvas(
                                        |_b, _w, _cx| (),
                                        move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                            paint_brand_mark(bounds, palette::BG_APP, window);
                                        },
                                    )
                                    .size_full(),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(rgb(palette::TEXT_PRIMARY))
                                    .child("MOONDROP"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(rgb(palette::ACCENT))
                                    .child("HUB"),
                            ),
                    ),
            )
            // Primary Navigation List with interruptible spring-driven sliding active backdrop
            .child(
                div().w_full().px(px(8.0)).pb(px(10.0)).child(
                    div()
                        .relative()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(motion::NAV_ITEM_GAP_PX))
                        // Interruptible sliding active row highlight (fades cleanly when on Settings)
                        .child(div().absolute().inset_0().with_spring(
                            "sidebar-nav-pill-vis",
                            SpringAnimation::new(motion::SPRING_SNAP).to(nav_pill_vis_target),
                            move |wrap, vis| {
                                wrap.opacity(vis.clamp(0.0, 1.0)).child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .h(px(motion::NAV_ITEM_HEIGHT_PX))
                                        .rounded(px(8.0))
                                        .bg(rgb(palette::BG_NAV_ACTIVE))
                                        .border_1()
                                        .border_color(rgba(palette::ACCENT_BORDER))
                                        .with_spring(
                                            "sidebar-nav-pill-y",
                                            SpringAnimation::new(motion::SPRING_INDICATOR)
                                                .to(nav_pill_target_y),
                                            |pill, y| pill.top(px(y)),
                                        ),
                                )
                            },
                        ))
                        .children(TOP_TABS.into_iter().map(|tab| {
                            let is_active = tab == active_tab;
                            render_sidebar_nav_item(tab, is_active, false, None, s, cx)
                        })),
                ),
            )
            // Hairline divider
            .child(
                div()
                    .mx(px(12.0))
                    .h(px(1.0))
                    .flex_shrink_0()
                    .bg(rgb(palette::BORDER_PANEL)),
            )
            // Middle Quick Access / Pinned Panel
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(8.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w_full()
                            .pl(px(10.0))
                            .pr(px(4.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child(s.quick_access),
                            )
                            .child(
                                div()
                                    .id("sidebar-quick-add")
                                    .size(px(22.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(14.0))
                                    .text_color(rgb(palette::TEXT_SECONDARY))
                                    .hover(|s| {
                                        s.bg(rgb(palette::BG_TILE))
                                            .text_color(rgb(palette::TEXT_PRIMARY))
                                    })
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        this.switch_to_tab(NavTab::Community, window, cx);
                                    }))
                                    .child("+"),
                            ),
                    )
                    .when(!has_quick_entries, |col| {
                        col.child(
                            div()
                                .flex_1()
                                .w_full()
                                .px(px(4.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .text_center()
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child(s.quick_access_empty),
                                ),
                        )
                    })
                    .when(has_quick_entries, |col| {
                        let qa_offset_y: f32 = self.quick_access_scroll_handle.offset().y.into();
                        let qa_max_y: f32 = self.quick_access_scroll_handle.max_offset().y.into();
                        let quick_list = div()
                            .w_full()
                            .flex_none()
                            .h_auto()
                            .min_h_full()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .on_scroll(cx.listener(|this, event, window, cx| {
                                this.handle_scroll_wheel_for(
                                    ScrollTarget::QuickAccess,
                                    event,
                                    window,
                                    cx,
                                );
                            }))
                            .when_some(detected_game, |list, game_name| {
                                list.child(
                                    div()
                                        .id("sidebar-quick-active-game")
                                        .w_full()
                                        .h(px(30.0))
                                        .px(px(8.0))
                                        .rounded(px(7.0))
                                        .bg(rgba(0x2dd48f18))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .hover(|s| s.bg(rgba(0x2dd48f26)))
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.switch_to_tab(NavTab::GameMode, window, cx);
                                        }))
                                        .child(
                                            div()
                                                .size(px(6.0))
                                                .flex_shrink_0()
                                                .rounded(px(99.0))
                                                .bg(rgb(palette::SUCCESS)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(rgb(palette::TEXT_PRIMARY))
                                                .child(game_name),
                                        ),
                                )
                            })
                            .children(quick_items.into_iter().enumerate().map(|(idx, item)| {
                                let QuickAccessItem {
                                    key,
                                    title,
                                    label,
                                    is_active,
                                    target,
                                } = item;
                                let icon = render_eq_icon(&target, &title);
                                let dragged = DraggedFavorite {
                                    key: key.clone(),
                                    index: idx,
                                    label: label.clone(),
                                };
                                let drop_key = key.clone();
                                let (key_ctx, title_ctx) = (key.clone(), title.clone());
                                let (label_ctx, target_ctx) = (label.clone(), target.clone());
                                div()
                                    .id(SharedString::from(format!("sidebar-quick-{key}")))
                                    .w_full()
                                    .h(px(motion::NAV_ITEM_HEIGHT_PX))
                                    .flex_shrink_0()
                                    .px(px(8.0))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(rgba(0x00000000))
                                    .bg(if is_active {
                                        rgb(palette::BG_NAV_ACTIVE)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .when(!is_active, |el| {
                                        el.hover(|s| s.bg(rgb(palette::BG_TILE)))
                                            .active(|s| s.bg(rgb(palette::BG_HOVER)))
                                    })
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(
                                            move |this, ev: &MouseDownEvent, window, cx| {
                                                cx.stop_propagation();
                                                this.open_quick_access_context_menu(
                                                    key_ctx.clone(),
                                                    label_ctx.to_string(),
                                                    &target_ctx,
                                                    title_ctx.clone(),
                                                    ev.position,
                                                    window,
                                                    cx,
                                                );
                                            },
                                        ),
                                    )
                                    .when(connected && !busy, |el| {
                                        el.cursor_pointer().on_click(cx.listener(
                                            move |this, _ev, window, cx| match &target {
                                                EqChoice::Hardware(hw_idx) => {
                                                    this.apply_preset(*hw_idx, window, cx);
                                                }
                                                EqChoice::Saved(id) => {
                                                    this.apply_saved_preset(
                                                        id.clone(),
                                                        title.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            },
                                        ))
                                    })
                                    .when(!connected || busy, |el| el.opacity(0.65))
                                    .on_drag(dragged, |dragged, _offset, _window, cx| {
                                        cx.new(|_| dragged.clone())
                                    })
                                    // The dragged row takes the highlighted row's place.
                                    .drag_over::<DraggedFavorite>(move |style, dragged, _, _| {
                                        match dragged.index.cmp(&idx) {
                                            std::cmp::Ordering::Equal => style,
                                            _ => style
                                                .bg(rgba(palette::ACCENT_SOFT))
                                                .border_color(rgba(palette::ACCENT_BORDER)),
                                        }
                                    })
                                    .on_drop(cx.listener(
                                        move |this, dragged: &DraggedFavorite, _window, cx| {
                                            this.move_favorite(&dragged.key, &drop_key, cx);
                                        },
                                    ))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(icon)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(12.5))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(if is_active {
                                                rgb(palette::ACCENT)
                                            } else {
                                                rgb(palette::TEXT_SECONDARY)
                                            })
                                            .child(label),
                                    )
                            }))
                            .when(show_reorder_hint, |list| {
                                list.child(
                                    div()
                                        .pt(px(6.0))
                                        .px(px(8.0))
                                        .text_size(px(11.0))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child(lang.quick_access_hint()),
                                )
                            });

                        let quick_scroll_inner = div()
                            .id("sidebar-quick-access-scroll-area")
                            .size_full()
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .track_scroll(&self.quick_access_scroll_handle)
                            .lock_scroll_axis()
                            .child(quick_list);

                        col.child(
                            div()
                                .id("sidebar-quick-access-scroll")
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(
                                    ScrollBounce::new(
                                        "sidebar-quick-scroll-bounce",
                                        &self.quick_access_scroll_handle,
                                        quick_scroll_inner,
                                    )
                                    .scroll_wheel(false)
                                    .enabled(!cx.reduce_motion()),
                                )
                                .child(render_scroll_edge_feathers(
                                    qa_offset_y,
                                    qa_max_y,
                                    palette::BG_PANEL,
                                    palette::BG_APP,
                                    true,
                                ))
                                .vertical_scrollbar(&self.quick_access_scroll_handle),
                        )
                    }),
            )
            // Bottom hairline divider
            .child(
                div()
                    .mx(px(12.0))
                    .h(px(1.0))
                    .flex_shrink_0()
                    .bg(rgb(palette::BORDER_PANEL)),
            )
            // Pinned Settings Footer (`Ctrl+,`)
            .child(
                div()
                    .w_full()
                    .p(px(8.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(motion::NAV_ITEM_GAP_PX))
                    .when(has_web_hub, |footer| {
                        footer.child(render_sidebar_web_hub_row(s.open_web_hub, cx))
                    })
                    .child(render_sidebar_nav_item(
                        NavTab::Settings,
                        settings_active,
                        true,
                        Some("Ctrl+,"),
                        s,
                        cx,
                    )),
            );

        // Outer interruptible spring container: smoothly interpolates width (204 <-> 0),
        // right margin (8 <-> 0), and inner fixed-width content opacity (1 <-> 0) with zero
        // text reflow or layout squish, and snaps cleanly when `cx.reduce_motion()` is enabled.
        div()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .with_spring(
                "sidebar-collapse-spring",
                SpringAnimation::new(motion::SPRING_SIDEBAR).to(sidebar_open_target),
                move |outer, progress| {
                    let (w_px, mr_px, content_opacity) = motion::sidebar_layout_metrics(progress);
                    if w_px <= 0.5 {
                        outer.w(px(0.0)).mr(px(0.0))
                    } else {
                        outer
                            .w(px(w_px))
                            .mr(px(mr_px))
                            .rounded(px(12.0))
                            .bg(rgb(palette::BG_PANEL))
                            .border_1()
                            .border_color(rgb(palette::BORDER_PANEL))
                            .child(inner_stack.opacity(content_opacity))
                    }
                },
            )
    }

    /// Persistent bottom floating `DAC Output Gain` dock bar (`40px` tall, `10px` radius,
    /// `#121316` surface, `1px #1e2026` border) sitting `8px` below the dual panels.
    fn render_bottom_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let status = &self.device_status;
        let connected = status.connected;
        let busy = self.busy;
        let gain_db = self.gain_preview_db;
        let vid_pid = format_vid_pid(status.vendor_id, status.product_id);

        div()
            .w_full()
            .h(px(40.0))
            .flex_shrink_0()
            .px(px(14.0))
            .rounded(px(10.0))
            .bg(rgb(palette::BG_PANEL))
            .border_1()
            .border_color(rgb(palette::BORDER_PANEL))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(rgb(palette::TEXT_SECONDARY))
                            .child(s.dac_output_gain),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(100.0))
                            .max_w(px(240.0))
                            .child(Slider::new(&self.gain_slider).disabled(!connected || busy)),
                    )
                    .child({
                        let from_db = self.gain_display_from_db;
                        let glide_gen = self.gain_glide_gen;
                        let base_badge = div()
                            .flex_shrink_0()
                            .w(px(64.0))
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(rgb(palette::BG_TILE))
                            .border_1()
                            .border_color(if connected {
                                rgba(palette::ACCENT_BORDER)
                            } else {
                                rgb(palette::BORDER)
                            })
                            .text_right()
                            .text_size(px(11.5))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(if connected {
                                rgb(palette::TEXT_PRIMARY)
                            } else {
                                rgb(palette::TEXT_MUTED)
                            });
                        if glide_gen == 0 {
                            base_badge.child(format_db(gain_db)).into_any_element()
                        } else {
                            base_badge
                                .with_animation(
                                    ("dock-gain-glide", glide_gen),
                                    motion::enter_animation(motion::DURATION_MICRO),
                                    move |badge, t| {
                                        let v = motion::lerp_f32(from_db, gain_db, t);
                                        badge.child(format_db(v))
                                    },
                                )
                                .into_any_element()
                        }
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .children(QUICK_GAIN_PRESETS_DB.into_iter().map(|target_db| {
                                let is_selected = connected && (gain_db - target_db).abs() < 0.25;
                                let label = if target_db == 0.0 {
                                    "0 dB".to_string()
                                } else {
                                    format!("{target_db:.0}")
                                };
                                div()
                                    .id(SharedString::from(format!(
                                        "dock-gain-{}",
                                        target_db as i32
                                    )))
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .border_1()
                                    .bg(if is_selected {
                                        rgba(palette::ACCENT_SOFT)
                                    } else {
                                        rgb(palette::BG_TILE)
                                    })
                                    .border_color(if is_selected {
                                        rgba(palette::ACCENT_BORDER_STRONG)
                                    } else {
                                        rgb(palette::BORDER)
                                    })
                                    .text_size(px(11.0))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(if is_selected {
                                        rgb(palette::ACCENT)
                                    } else if connected {
                                        rgb(palette::TEXT_SECONDARY)
                                    } else {
                                        rgb(palette::TEXT_MUTED)
                                    })
                                    .when(connected && !busy, |el| {
                                        el.cursor_pointer()
                                            .hover(|s| {
                                                s.bg(rgb(palette::BG_HOVER))
                                                    .text_color(rgb(palette::TEXT_PRIMARY))
                                            })
                                            .active(|s| s.bg(rgb(palette::BG_PANEL)))
                                            .on_click(cx.listener(move |this, _ev, window, cx| {
                                                this.apply_global_gain(target_db, window, cx);
                                            }))
                                    })
                                    .when(!connected || busy, |el| el.opacity(0.55))
                                    .child(label)
                            })),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(palette::TEXT_MUTED))
                            .child(if connected {
                                format!("USB {vid_pid}")
                            } else {
                                s.no_device.to_string()
                            }),
                    )
                    .when(self.open_backup_webview_tx.is_some(), |row| {
                        row.child(
                            Button::new("open-backup-webview")
                                .ghost()
                                .xsmall()
                                .label(s.web_hub_backup)
                                .on_click(cx.listener(|this, _ev, _w, _cx| {
                                    this.open_web_hub_backup();
                                })),
                        )
                    }),
            )
    }
}

impl Render for MoondropAppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_content = match self.active_tab {
            NavTab::Presets => {
                presets_view::render_presets_view(self, window, cx).into_any_element()
            }
            NavTab::Peq => peq_view::render_peq_view(self, window, cx).into_any_element(),
            NavTab::Community => {
                community_view::render_community_view(self, window, cx).into_any_element()
            }
            NavTab::GameMode => {
                game_mode_view::render_game_mode_view(self, window, cx).into_any_element()
            }
            NavTab::Settings => {
                settings_view::render_settings_view(self, window, cx).into_any_element()
            }
        };

        let tab_gen = self.tab_transition_gen;
        let animated_content = if tab_gen == 0 {
            // Rule (Page load): no entrance animation on initial load.
            page_slot().child(active_content).into_any_element()
        } else {
            page_slot()
                .relative()
                .child(active_content)
                .with_animation(
                    ("tab-content-enter", tab_gen),
                    motion::enter_animation(motion::DURATION_POPOVER),
                    |el, t| el.opacity(t).top(px(motion::SLIDE_TAB_PX * (1.0 - t))),
                )
                .into_any_element()
        };

        let scroll_offset_y: f32 = self.main_scroll_handle.offset().y.into();
        let scroll_max_y: f32 = self.main_scroll_handle.max_offset().y.into();

        let scroll_inner = div()
            .id("main-content-scroll-area")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.main_scroll_handle)
            .lock_scroll_axis()
            .child(
                // Fills the panel, and only grows past it (so the panel scrolls) when the
                // window is too small for the page's fixed controls.
                page_slot()
                    .on_scroll(cx.listener(|this, event, window, cx| {
                        this.handle_scroll_wheel_for(ScrollTarget::Main, event, window, cx);
                    }))
                    .child(animated_content),
            );

        let vp = window.viewport_size();
        let viewport_size = (vp.width.as_f32(), vp.height.as_f32());

        div()
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.context_menu.is_some() {
                    match event.keystroke.key.to_ascii_lowercase().as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_context_menu(cx);
                            return;
                        }
                        "down" | "arrowdown" => {
                            cx.stop_propagation();
                            this.context_menu_move_selection(1, cx);
                            return;
                        }
                        "up" | "arrowup" => {
                            cx.stop_propagation();
                            this.context_menu_move_selection(-1, cx);
                            return;
                        }
                        "enter" | "return" => {
                            cx.stop_propagation();
                            this.context_menu_activate_selected(window, cx);
                            return;
                        }
                        _ => {}
                    }
                }
                let mods = &event.keystroke.modifiers;
                let primary_mod = mods.control || mods.platform;
                let input_focused = this.is_any_text_input_focused(window, cx);
                if let Some(action) = classify_shortcut(
                    &event.keystroke.key,
                    primary_mod,
                    mods.shift,
                    mods.alt,
                    this.active_tab,
                    input_focused,
                ) {
                    if matches!(
                        action,
                        ShortcutAction::SwitchTab(_)
                            | ShortcutAction::Refresh
                            | ShortcutAction::FocusSearch
                            | ShortcutAction::Escape
                    ) {
                        cx.stop_propagation();
                        this.handle_shortcut_action(action, window, cx);
                    }
                }
            }))
            .on_key_down(cx.listener(Self::handle_global_key_down))
            .flex()
            .flex_col()
            .bg(rgb(palette::BG_APP))
            .text_color(rgb(palette::TEXT_PRIMARY))
            .child(self.render_top_bar(window, cx))
            .child(
                // Padded outer shell (`8px` gutter, `8px` gaps) hosting dual floating panels + bottom dock
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(8.0))
                    .pb(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_stretch()
                            .child(self.render_floating_sidebar(cx))
                            .child(
                                // Right floating main content panel (`12px` radius, `#121316`, `1px #1e2026`)
                                div()
                                    .id("main-content-scroll")
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .rounded(px(12.0))
                                    .bg(rgb(palette::BG_PANEL))
                                    .border_1()
                                    .border_color(rgb(palette::BORDER_PANEL))
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        ScrollBounce::new(
                                            "main-scroll-bounce",
                                            &self.main_scroll_handle,
                                            scroll_inner,
                                        )
                                        .scroll_wheel(false)
                                        .enabled(!cx.reduce_motion()),
                                    )
                                    .child(render_scroll_edge_feathers(
                                        scroll_offset_y,
                                        scroll_max_y,
                                        palette::BG_PANEL,
                                        palette::BG_APP,
                                        false,
                                    ))
                                    .vertical_scrollbar(&self.main_scroll_handle)
                                    // Non-layout-shifting floating toast in bottom-right of main panel
                                    .when_some(self.status_message.clone(), |el, msg| {
                                        let is_error = self.status_is_error;
                                        let is_exiting = self.status_exiting;
                                        let seq = self.status_seq;
                                        let toast = div()
                                            .max_w(px(380.0))
                                            .px(px(12.0))
                                            .py(px(7.0))
                                            .rounded(px(8.0))
                                            .border_1()
                                            .text_size(px(11.5))
                                            .truncate()
                                            .when(is_error, |s| {
                                                s.bg(rgba(0x2a1215f2))
                                                    .border_color(rgba(0xef444488))
                                                    .text_color(rgb(palette::DANGER))
                                            })
                                            .when(!is_error, |s| {
                                                s.bg(rgba(0x191b1ff5))
                                                    .border_color(rgba(palette::ACCENT_BORDER))
                                                    .text_color(rgb(palette::TEXT_PRIMARY))
                                            })
                                            .child(msg);

                                        let animated = if is_exiting {
                                            toast
                                                .relative()
                                                .with_animation(
                                                    ("status-pill-exit", seq),
                                                    motion::enter_animation(
                                                        motion::DURATION_TOAST_EXIT,
                                                    ),
                                                    |badge, t| {
                                                        badge
                                                            .opacity((1.0 - t).clamp(0.0, 1.0))
                                                            .top(px(motion::SLIDE_PANEL_PX * t))
                                                    },
                                                )
                                                .into_any_element()
                                        } else if is_error {
                                            toast
                                                .relative()
                                                .with_animation(
                                                    ("status-error-shake", seq),
                                                    Animation::new(motion::DURATION_ERROR_SHAKE),
                                                    |badge, t| {
                                                        badge.left(px(
                                                            motion::error_shake_offset_px(t),
                                                        ))
                                                    },
                                                )
                                                .into_any_element()
                                        } else {
                                            toast
                                                .relative()
                                                .with_animation(
                                                    ("status-pill-enter", seq),
                                                    motion::enter_animation(motion::DURATION_PANEL),
                                                    |badge, t| {
                                                        badge.opacity(t).top(px(
                                                            motion::SLIDE_PANEL_PX * (1.0 - t),
                                                        ))
                                                    },
                                                )
                                                .into_any_element()
                                        };

                                        el.child(
                                            div()
                                                .absolute()
                                                .right(px(16.0))
                                                .bottom(px(12.0))
                                                .child(animated),
                                        )
                                    }),
                            ),
                    )
                    .child(self.render_bottom_dock(cx)),
            )
            .when_some(self.context_menu.as_ref(), |root, menu| {
                root.child(context_menu::render_context_menu_overlay(
                    menu,
                    viewport_size,
                    |this, _window, cx| this.close_context_menu(cx),
                    |this, idx, cx| this.context_menu_set_hover(idx, cx),
                    |this, action, window, cx| this.invoke_context_menu_action(action, window, cx),
                    cx,
                ))
            })
    }
}

/// Full-height column that never shrinks below its content's natural height.
pub(crate) fn page_slot() -> gpui_kit::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .flex_grow_1()
        .flex_shrink_0()
}

#[derive(Clone, Copy)]
enum CaptionKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn render_window_caption_button(
    id: &'static str,
    area: WindowControlArea,
    kind: CaptionKind,
) -> impl IntoElement {
    let is_close = matches!(kind, CaptionKind::Close);
    div()
        .id(id)
        .w(px(42.0))
        .h_full()
        .flex_shrink_0()
        .window_control_area(area)
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| {
            if is_close {
                s.bg(rgb(palette::DANGER))
            } else {
                s.bg(rgb(palette::BG_TILE))
            }
        })
        .child(
            div().size(px(10.0)).child(
                canvas(
                    |_b, _w, _cx| (),
                    move |bounds: Bounds<Pixels>, _s, window, _cx| {
                        paint_caption_icon(bounds, kind, 0xd4d4d8, window);
                    },
                )
                .size_full(),
            ),
        )
}

fn render_sidebar_nav_item(
    tab: NavTab,
    is_active: bool,
    own_surface_highlight: bool,
    shortcut_hint: Option<&'static str>,
    s: &'static Strings,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let icon_color = if is_active {
        palette::ACCENT
    } else {
        palette::TEXT_SECONDARY
    };

    let row = div()
        .id(SharedString::from(format!("nav-tab-{:?}", tab)))
        .relative()
        .w_full()
        .h(px(motion::NAV_ITEM_HEIGHT_PX))
        .px(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgba(0x00000000))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_color(if is_active {
            rgb(palette::ACCENT)
        } else {
            rgb(palette::TEXT_SECONDARY)
        })
        .when(!is_active, |el| {
            el.hover(|s| {
                s.bg(rgb(palette::BG_TILE))
                    .text_color(rgb(palette::TEXT_PRIMARY))
            })
            .active(|s| s.bg(rgb(palette::BG_HOVER)))
        })
        .on_click(cx.listener(move |this, _ev, window, cx| {
            this.switch_to_tab(tab, window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(
                    div().size(px(15.0)).flex_shrink_0().child(
                        canvas(
                            |_b, _w, _cx| (),
                            move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                paint_rail_icon(bounds, tab, icon_color, window);
                            },
                        )
                        .size_full(),
                    ),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(tab.localized_label(s)),
                ),
        )
        .when_some(shortcut_hint, |row, hint| {
            row.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.5))
                    .text_color(if is_active {
                        rgb(palette::ACCENT)
                    } else {
                        rgb(palette::TEXT_MUTED)
                    })
                    .child(hint),
            )
        });

    if own_surface_highlight {
        let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
        row.with_spring(
            SharedString::from(format!("nav-own-spring-{:?}", tab)),
            SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
            |el, emphasis| {
                let t = emphasis.clamp(0.0, 1.0);
                let bg = motion::lerp_rgb_alpha(
                    palette::BG_PANEL,
                    0x00,
                    palette::BG_NAV_ACTIVE,
                    0xFF,
                    t,
                );
                let border =
                    motion::lerp_rgb_alpha(palette::BG_PANEL, 0x00, palette::ACCENT, 0x59, t);
                el.bg(bg).border_color(border)
            },
        )
        .into_any_element()
    } else {
        row.into_any_element()
    }
}

/// A favourite being dragged in the sidebar; also draws itself under the pointer.
#[derive(Clone)]
struct DraggedFavorite {
    key: String,
    index: usize,
    label: SharedString,
}

impl Render for DraggedFavorite {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(8.0))
            .bg(rgb(palette::BG_HOVER))
            .border_1()
            .border_color(rgba(palette::ACCENT_BORDER))
            .shadow_md()
            .text_size(px(12.5))
            .text_color(rgb(palette::TEXT_PRIMARY))
            .child(self.label.clone())
    }
}

/// Opens the classic web version; looks like the navigation rows but leaves the app window.
fn render_sidebar_web_hub_row(
    label: &'static str,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    div()
        .id("sidebar-open-web-hub")
        .w_full()
        .h(px(motion::NAV_ITEM_HEIGHT_PX))
        .px(px(10.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(10.0))
        .text_color(rgb(palette::TEXT_SECONDARY))
        .hover(|s| {
            s.bg(rgb(palette::BG_TILE))
                .text_color(rgb(palette::TEXT_PRIMARY))
        })
        .active(|s| s.bg(rgb(palette::BG_HOVER)))
        .on_click(cx.listener(|this, _ev, _window, _cx| this.open_web_hub_backup()))
        .child(
            Icon::new(IconName::ExternalLink)
                .size(px(15.0))
                .flex_shrink_0(),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(12.5))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .child(label),
        )
}

fn paint_brand_mark(bounds: Bounds<Pixels>, color_hex: u32, window: &mut Window) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    // Crisp 4-bar equalizer / soundwave emblem inside the cyan brand square
    let bars = [
        (0.18, 0.36, 0.64),
        (0.39, 0.16, 0.84),
        (0.61, 0.28, 0.72),
        (0.82, 0.42, 0.58),
    ];
    for (x, y0, y1) in bars {
        let mut pb = PathBuilder::stroke(px(2.1));
        pb.move_to(p(x, y0));
        pb.line_to(p(x, y1));
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_sidebar_toggle_icon(
    bounds: Bounds<Pixels>,
    collapsed: bool,
    color_hex: u32,
    window: &mut Window,
) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    let mut frame = PathBuilder::stroke(px(1.25));
    frame.move_to(p(0.12, 0.16));
    frame.line_to(p(0.88, 0.16));
    frame.line_to(p(0.88, 0.84));
    frame.line_to(p(0.12, 0.84));
    frame.close();
    if let Ok(path) = frame.build() {
        window.paint_path(path, color);
    }

    let split_x = if collapsed { 0.32 } else { 0.40 };
    let mut div_line = PathBuilder::stroke(px(1.25));
    div_line.move_to(p(split_x, 0.16));
    div_line.line_to(p(split_x, 0.84));
    if let Ok(path) = div_line.build() {
        window.paint_path(path, color);
    }
}

fn paint_refresh_icon(bounds: Bounds<Pixels>, color_hex: u32, window: &mut Window) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    // Clean 270-degree circular arc + arrowhead
    let segs = 14usize;
    let start_deg = -40.0_f32;
    let sweep_deg = 275.0_f32;
    let mut arc = PathBuilder::stroke(px(1.3));
    for i in 0..=segs {
        let deg = start_deg + sweep_deg * (i as f32 / segs as f32);
        let rad = deg.to_radians();
        let pt = p(0.50 + 0.34 * rad.cos(), 0.50 + 0.34 * rad.sin());
        if i == 0 {
            arc.move_to(pt);
        } else {
            arc.line_to(pt);
        }
    }
    if let Ok(path) = arc.build() {
        window.paint_path(path, color);
    }

    let mut arrow = PathBuilder::stroke(px(1.3));
    arrow.move_to(p(0.64, 0.14));
    arrow.line_to(p(0.80, 0.28));
    arrow.line_to(p(0.62, 0.36));
    if let Ok(path) = arrow.build() {
        window.paint_path(path, color);
    }
}

fn paint_caption_icon(
    bounds: Bounds<Pixels>,
    kind: CaptionKind,
    color_hex: u32,
    window: &mut Window,
) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    match kind {
        CaptionKind::Minimize => {
            let mut pb = PathBuilder::stroke(px(1.15));
            pb.move_to(p(0.05, 0.50));
            pb.line_to(p(0.95, 0.50));
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        CaptionKind::Maximize => {
            let mut pb = PathBuilder::stroke(px(1.15));
            pb.move_to(p(0.10, 0.10));
            pb.line_to(p(0.90, 0.10));
            pb.line_to(p(0.90, 0.90));
            pb.line_to(p(0.10, 0.90));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
        CaptionKind::Restore => {
            let mut front = PathBuilder::stroke(px(1.15));
            front.move_to(p(0.08, 0.28));
            front.line_to(p(0.72, 0.28));
            front.line_to(p(0.72, 0.92));
            front.line_to(p(0.08, 0.92));
            front.close();
            if let Ok(path) = front.build() {
                window.paint_path(path, color);
            }
            let mut back = PathBuilder::stroke(px(1.15));
            back.move_to(p(0.28, 0.28));
            back.line_to(p(0.28, 0.08));
            back.line_to(p(0.92, 0.08));
            back.line_to(p(0.92, 0.72));
            back.line_to(p(0.72, 0.72));
            if let Ok(path) = back.build() {
                window.paint_path(path, color);
            }
        }
        CaptionKind::Close => {
            let mut l1 = PathBuilder::stroke(px(1.2));
            l1.move_to(p(0.12, 0.12));
            l1.line_to(p(0.88, 0.88));
            if let Ok(path) = l1.build() {
                window.paint_path(path, color);
            }
            let mut l2 = PathBuilder::stroke(px(1.2));
            l2.move_to(p(0.88, 0.12));
            l2.line_to(p(0.12, 0.88));
            if let Ok(path) = l2.build() {
                window.paint_path(path, color);
            }
        }
    }
}

fn paint_rail_icon(bounds: Bounds<Pixels>, tab: NavTab, color_hex: u32, window: &mut Window) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    let stroke_poly = |pts: &[gpui_kit::Point<Pixels>], close: bool, window: &mut Window| {
        if pts.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::stroke(px(1.35));
        pb.move_to(pts[0]);
        for &pt in &pts[1..] {
            pb.line_to(pt);
        }
        if close {
            pb.close();
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    };

    let stroke_rect = |x: f32, y: f32, rw: f32, rh: f32, window: &mut Window| {
        stroke_poly(
            &[p(x, y), p(x + rw, y), p(x + rw, y + rh), p(x, y + rh)],
            true,
            window,
        );
    };

    let stroke_circle = |cx: f32, cy: f32, rx: f32, ry: f32, segs: usize, window: &mut Window| {
        let pts: Vec<_> = (0..segs)
            .map(|i| {
                let a = std::f32::consts::TAU * (i as f32 / segs as f32);
                p(cx + rx * a.cos(), cy + ry * a.sin())
            })
            .collect();
        stroke_poly(&pts, true, window);
    };

    match tab {
        NavTab::Presets => {
            // Crisp 2x2 grid icon
            stroke_rect(0.14, 0.14, 0.28, 0.28, window);
            stroke_rect(0.58, 0.14, 0.28, 0.28, window);
            stroke_rect(0.14, 0.58, 0.28, 0.28, window);
            stroke_rect(0.58, 0.58, 0.28, 0.28, window);
        }
        NavTab::Peq => {
            // Smooth acoustic EQ curve + calibrated baseline
            let wave = [
                p(0.10, 0.62),
                p(0.24, 0.34),
                p(0.38, 0.28),
                p(0.52, 0.60),
                p(0.68, 0.30),
                p(0.80, 0.34),
                p(0.92, 0.48),
            ];
            stroke_poly(&wave, false, window);
            stroke_poly(&[p(0.10, 0.84), p(0.92, 0.84)], false, window);
        }
        NavTab::Community => {
            // Minimalist globe icon
            stroke_circle(0.50, 0.50, 0.38, 0.38, 20, window);
            stroke_circle(0.50, 0.50, 0.17, 0.38, 16, window);
            stroke_poly(&[p(0.14, 0.38), p(0.86, 0.38)], false, window);
            stroke_poly(&[p(0.14, 0.62), p(0.86, 0.62)], false, window);
        }
        NavTab::GameMode => {
            // Gamepad outline + D-pad + action dots
            stroke_rect(0.10, 0.26, 0.80, 0.48, window);
            stroke_poly(&[p(0.24, 0.50), p(0.42, 0.50)], false, window);
            stroke_poly(&[p(0.33, 0.41), p(0.33, 0.59)], false, window);
            stroke_circle(0.66, 0.45, 0.045, 0.045, 8, window);
            stroke_circle(0.76, 0.55, 0.045, 0.045, 8, window);
        }
        NavTab::Settings => {
            // Clean gear/sun center ring + 8 crisp radial spokes
            stroke_circle(0.50, 0.50, 0.17, 0.17, 14, window);
            for i in 0..8 {
                let a = std::f32::consts::TAU * (i as f32 / 8.0);
                stroke_poly(
                    &[
                        p(0.50 + 0.28 * a.cos(), 0.50 + 0.28 * a.sin()),
                        p(0.50 + 0.41 * a.cos(), 0.50 + 0.41 * a.sin()),
                    ],
                    false,
                    window,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens the real main view in a headless window of the given size.
    async fn open_test_view(
        cx: &mut gpui_kit::TestAppContext,
        lang: Language,
        width: f32,
        height: f32,
    ) -> (gpui_kit::AnyWindowHandle, Entity<MoondropAppView>) {
        let dir = std::env::temp_dir().join(format!(
            "moondrop_ui_{}_{}_{height}",
            std::process::id(),
            lang.code()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let hid = crate::hid::HidManager::new().expect("hid manager");
        let backend = Arc::new(AppBackend::new_with_data_dir(hid, Some(dir)));
        backend.set_language(lang);
        for exe in [
            "cs2.exe",
            "osu!.exe",
            "r5apex.exe",
            "eldenring.exe",
            "bf1.exe",
        ] {
            backend
                .upsert_game_rule_with_saved(exe, exe, 3, None, true)
                .unwrap();
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_dark_theme(cx);
        });
        let (handle, view) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    gpui_kit::WindowOptions {
                        window_bounds: Some(gpui_kit::WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            gpui_kit::size(px(width), px(height)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        cx.new(|cx| MoondropAppView::new(backend, None, None, window, cx))
                    },
                )
            })
            .await
            .expect("open test window");
        (handle, view)
    }

    /// Renders every page, section and state; returns `(name, page overflow, list box height)`.
    fn measure_pages(
        cx: &mut gpui_kit::TestAppContext,
        handle: gpui_kit::AnyWindowHandle,
        view: &Entity<MoondropAppView>,
    ) -> Vec<(String, f32, f32)> {
        use gpui_kit::test::TestWindowExt as _;
        type Setup = Box<dyn Fn(&mut MoondropAppView)>;
        let mut states: Vec<(String, Setup)> = Vec::new();
        for section in PresetsSection::ALL {
            states.push((
                format!("Presets/{section:?}"),
                Box::new(move |v| {
                    v.active_tab = NavTab::Presets;
                    v.presets_section = section;
                }),
            ));
        }
        for section in SettingsSection::ALL {
            states.push((
                format!("Settings/{section:?}"),
                Box::new(move |v| {
                    v.active_tab = NavTab::Settings;
                    v.settings_section = section;
                }),
            ));
        }
        for tab in [NavTab::Peq, NavTab::Community, NavTab::GameMode] {
            states.push((format!("{tab:?}"), Box::new(move |v| v.active_tab = tab)));
        }
        states.push((
            "GameMode/running+confirm".into(),
            Box::new(|v| {
                v.active_tab = NavTab::GameMode;
                v.game_picker_open = true;
                v.game_confirm_clear = true;
                v.running_exes = (0..80).map(|i| format!("program-{i}.exe")).collect();
            }),
        ));

        states
            .into_iter()
            .map(|(name, setup)| {
                cx.update_window(handle, |_, window, cx| {
                    view.update(cx, |v, cx| {
                        setup(v);
                        cx.notify();
                    });
                    window.render_frame(cx);
                    window.render_frame(cx);
                    let v = view.read(cx);
                    let list = if v.active_tab == NavTab::GameMode {
                        &v.game_rules_scroll_handle
                    } else {
                        &v.page_list_scroll_handle
                    };
                    (
                        name,
                        v.main_scroll_handle.max_offset().y.into(),
                        list.bounds().size.height.into(),
                    )
                })
                .unwrap()
            })
            .collect()
    }

    #[gpui_kit::test]
    async fn eq_dropdown_moves_smoothly_and_closes_every_way(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let (handle, view) = open_test_view(cx, Language::En, 1080.0, 740.0).await;
        cx.update(|cx| set_reduce_motion_preference(ReduceMotionPreference::Allow, cx));
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |v, cx| {
                v.active_tab = NavTab::GameMode;
                cx.notify();
            });
            window.render_frame(cx);
        })
        .unwrap();
        // Top edge of the menu after `ms` more milliseconds; `None` once it is gone.
        let step = |cx: &mut gpui_kit::TestAppContext, ms: u64| -> Option<f32> {
            cx.executor().advance_clock(Duration::from_millis(ms));
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window
                    .try_find("popup-menu")
                    .map(|menu| menu.bounds().top().into())
            })
            .unwrap()
        };
        let click = |cx: &mut gpui_kit::TestAppContext| {
            cx.update_window(handle, |_, window, cx| window.click("form-eq-select", cx))
                .unwrap();
        };

        // Opening: rises out of the button and settles.
        click(cx);
        let start = step(cx, 1).expect("menu is shown at once");
        let early = step(cx, 30).unwrap();
        let settled = step(cx, 400).unwrap();
        assert!(
            start > early && early > settled,
            "{start} {early} {settled}"
        );
        assert!((start - settled) <= 8.5, "travels a short way only");

        // A click on the button closes it instead of reopening it, and it leaves gradually.
        click(cx);
        let leaving = step(cx, 25).expect("still animating out");
        assert!(leaving > settled);

        // Changing your mind midway turns around from there, without a jump.
        click(cx);
        let reversed = step(cx, 1).expect("menu stays");
        assert!((reversed - leaving).abs() < 2.0, "{leaving} -> {reversed}");
        assert_eq!(step(cx, 400), Some(settled));

        click(cx);
        assert_eq!(step(cx, 400), None, "gone after the exit");

        // Escape is a keyboard action: no animation.
        click(cx);
        assert!(step(cx, 400).is_some());
        cx.update_window(handle, |_, window, cx| window.press("escape", cx))
            .unwrap();
        assert_eq!(step(cx, 1), None, "escape closes at once");
        assert_eq!(view.read_with(cx, |v, _| v.active_tab), NavTab::GameMode);
    }

    #[gpui_kit::test]
    async fn quick_access_menu_reorders_and_unpins(cx: &mut gpui_kit::TestAppContext) {
        use context_menu::ContextMenuAction as A;
        let (handle, view) = open_test_view(cx, Language::En, 1080.0, 740.0).await;
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |v, cx| {
                for index in [0, 3, 4] {
                    v.favorites = v
                        .backend
                        .toggle_favorite(&hardware_favorite_key(index))
                        .unwrap()
                        .0;
                }
                assert_eq!(v.favorites, ["hw:4", "hw:3", "hw:0"]);
                // Opens the menu for a favourite and returns its enabled actions.
                let mut actions = |v: &mut MoondropAppView, key: &str, index: u8| {
                    v.open_quick_access_context_menu(
                        key.into(),
                        key.into(),
                        &EqChoice::Hardware(index),
                        key.into(),
                        point(px(10.0), px(10.0)),
                        window,
                        cx,
                    );
                    let menu = v.context_menu.take().expect("menu opens");
                    menu.entries
                        .into_iter()
                        .filter_map(|entry| match entry {
                            context_menu::ContextMenuEntry::Item(i) if !i.disabled => {
                                Some(i.action)
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                };
                let targets = |actions: &[A]| -> Vec<String> {
                    actions
                        .iter()
                        .filter_map(|a| match a {
                            A::MoveFavorite { target, .. } => Some(target.clone()),
                            _ => None,
                        })
                        .collect()
                };
                // The first can only go down, the last only up.
                assert_eq!(targets(&actions(v, "hw:4", 4)), ["hw:3"]);
                assert_eq!(targets(&actions(v, "hw:3", 3)), ["hw:4", "hw:0"]);
                let last = actions(v, "hw:0", 0);
                assert_eq!(targets(&last), ["hw:3"]);

                for action in last {
                    if matches!(action, A::MoveFavorite { .. } | A::UnpinFavorite { .. }) {
                        let unpin = matches!(action, A::UnpinFavorite { .. });
                        v.invoke_context_menu_action(action, window, cx);
                        if !unpin {
                            assert_eq!(v.backend.favorites(), ["hw:4", "hw:0", "hw:3"]);
                        }
                    }
                }
                assert_eq!(v.backend.favorites(), ["hw:4", "hw:3"]);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn eq_dropdown_assigns_the_chosen_preset(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let (handle, view) = open_test_view(cx, Language::En, 1080.0, 740.0).await;
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |v, cx| {
                v.active_tab = NavTab::GameMode;
                cx.notify();
            });
            window.render_frame(cx);
            assert_eq!(view.read(cx).game_selected_preset, None);
            window.click("form-eq-select", cx);
            window.render_frame(cx);
            let item = window
                .within("popup-menu")
                .find_by_label("FPS 2")
                .bounds()
                .center();
            gpui_kit::test::TestEventExt::pointer_down(window, item, MouseButton::Left, cx);
            gpui_kit::test::TestEventExt::pointer_up(window, item, MouseButton::Left, cx);
            assert_eq!(view.read(cx).game_selected_preset, Some(4));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn every_page_fits_the_default_window_without_scrolling(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let mut overflowing = Vec::new();
        for lang in Language::ALL {
            let (handle, view) = open_test_view(cx, lang, 1080.0, 740.0).await;
            for (name, overflow, _list) in measure_pages(cx, handle, &view) {
                if overflow > 0.5 {
                    overflowing.push(format!("{} {name}: {overflow:.0}px", lang.code()));
                }
            }
        }
        assert!(overflowing.is_empty(), "pages scroll: {overflowing:#?}");
    }

    #[test]
    fn text_colors_meet_aa_contrast() {
        fn luminance(hex: u32) -> f32 {
            let channel = |shift: u32| {
                let c = ((hex >> shift) & 0xFF) as f32 / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        for text in [
            palette::TEXT_PRIMARY,
            palette::TEXT_SECONDARY,
            palette::TEXT_MUTED,
        ] {
            for surface in [
                palette::BG_APP,
                palette::BG_PANEL,
                palette::BG_TOPBAR_CONTROL,
                palette::BG_TILE,
                palette::BG_HOVER,
                palette::BG_NAV_ACTIVE,
            ] {
                let ratio = (luminance(text) + 0.05) / (luminance(surface) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "#{text:06x} on #{surface:06x} is {ratio:.2}:1"
                );
            }
        }
    }

    #[test]
    fn nav_tab_metadata_covers_all_four_views() {
        assert_eq!(NavTab::ALL.len(), 5);
        assert_eq!(NavTab::Presets.label(), "Presets & Gain");
        assert_eq!(NavTab::Peq.label(), "Parametric EQ");
        assert_eq!(NavTab::Community.label(), "Community EQ");
        assert_eq!(NavTab::GameMode.label(), "Auto Game Mode");
        assert_eq!(NavTab::Settings.label(), "Settings & Icon");
        for tab in NavTab::ALL {
            assert!(!tab.short_badge().is_empty());
            assert!(!tab.description().is_empty());
        }
    }

    #[test]
    fn classify_shortcut_routes_global_keys_without_hijacking_focused_inputs() {
        // Ctrl+1..5 switches tabs even when an input is focused
        assert_eq!(
            classify_shortcut("1", true, false, false, NavTab::Settings, true),
            Some(ShortcutAction::SwitchTab(NavTab::Presets))
        );
        assert_eq!(
            classify_shortcut("2", true, false, false, NavTab::Presets, false),
            Some(ShortcutAction::SwitchTab(NavTab::Peq))
        );
        assert_eq!(
            classify_shortcut("5", true, false, false, NavTab::Presets, false),
            Some(ShortcutAction::SwitchTab(NavTab::Settings))
        );
        // Ctrl+, / Cmd+, switches directly to Settings (matching 1Terminal)
        assert_eq!(
            classify_shortcut(",", true, false, false, NavTab::Presets, false),
            Some(ShortcutAction::SwitchTab(NavTab::Settings))
        );
        assert_eq!(
            classify_shortcut(",", true, false, false, NavTab::Peq, true),
            Some(ShortcutAction::SwitchTab(NavTab::Settings))
        );
        // Plain comma without modifier must never trigger shortcut
        assert_eq!(
            classify_shortcut(",", false, false, false, NavTab::Presets, false),
            None
        );

        // Refresh & Search
        assert_eq!(
            classify_shortcut("r", true, false, false, NavTab::Presets, false),
            Some(ShortcutAction::Refresh)
        );
        assert_eq!(
            classify_shortcut("f5", false, false, false, NavTab::Peq, false),
            Some(ShortcutAction::Refresh)
        );
        assert_eq!(
            classify_shortcut("f", true, false, false, NavTab::Presets, false),
            Some(ShortcutAction::FocusSearch)
        );

        // PEQ Undo / Redo / A/B Compare
        assert_eq!(
            classify_shortcut("z", true, false, false, NavTab::Peq, false),
            Some(ShortcutAction::UndoPeq)
        );
        assert_eq!(
            classify_shortcut("z", true, true, false, NavTab::Peq, false),
            Some(ShortcutAction::RedoPeq)
        );
        assert_eq!(
            classify_shortcut("y", true, false, false, NavTab::Peq, false),
            Some(ShortcutAction::RedoPeq)
        );
        assert_eq!(
            classify_shortcut("b", false, false, false, NavTab::Peq, false),
            Some(ShortcutAction::TogglePeqAb)
        );
        assert_eq!(
            classify_shortcut("b", true, false, false, NavTab::Peq, true),
            Some(ShortcutAction::TogglePeqAb)
        );

        // Never hijack Undo/Redo or plain 'B' while typing inside an Input
        assert_eq!(
            classify_shortcut("z", true, false, false, NavTab::Peq, true),
            None
        );
        assert_eq!(
            classify_shortcut("y", true, false, false, NavTab::Peq, true),
            None
        );
        assert_eq!(
            classify_shortcut("b", false, false, false, NavTab::Peq, true),
            None
        );
        // PEQ shortcuts stay scoped to PEQ tab
        assert_eq!(
            classify_shortcut("z", true, false, false, NavTab::Presets, false),
            None
        );
        assert_eq!(
            classify_shortcut("escape", false, false, false, NavTab::Presets, true),
            Some(ShortcutAction::Escape)
        );
    }
}
