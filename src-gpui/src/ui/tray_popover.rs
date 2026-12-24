use std::sync::mpsc::Sender;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::{
    canvas, div, point, prelude::FluentBuilder as _, px, rgb, rgba, Animation, AnimationExt as _,
    AppContext as _, Bounds, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollEvent, ScrollHandle, SharedString, SpringAnimation,
    StatefulInteractiveElement as _, Styled, Subscription, Window,
};

use crate::game_detector::{normalize_exe_name, GameModeConfig, GameModeStatusDto};
use crate::hid::DeviceStatusDto;
use crate::icon::{
    render_custom_icon, render_default_moondrop_icon, IconGlyph, IconShape, IconSpec, RgbaImage,
};
use crate::peq::RAYS_PEQ_INDEX;
use crate::saved_presets::{
    compact_preset_title, hardware_favorite_key, parse_hardware_favorite_key,
    preset_badge_and_accent, SavedPreset,
};
use crate::state::{AppBackend, PRESETS};

use super::eq_dropdown::EqDropdown;
use super::game_icons::{game_icon_for_preset, game_icon_for_rule, render_game_icon};
use super::game_mode_view::{derive_display_name, filter_running_exes};
use super::presets_view::{clamp_global_gain_db, format_db, format_vid_pid, QUICK_GAIN_PRESETS_DB};
use super::settings_view::{paint_rgba_preview, sanitize_badge_text, ACCENT_SWATCHES};
use super::{
    apply_dark_theme, list_box, motion, render_sliding_segmented_control, SegmentedOption,
    SegmentedTone,
};

pub const POPOVER_WIDTH: f32 = 340.0;
pub const POPOVER_HEIGHT: f32 = 520.0;
const SCREEN_MARGIN: f32 = 8.0;
const CURSOR_GAP: f32 = 12.0;

/// Unified 1Terminal × MOONDROP palette for the 4-tab `MOONDROP Rays` tray popover.
mod tray_palette {
    pub const BG: u32 = 0x0b0c0e;
    pub const BG_ELEVATED: u32 = 0x121316;
    pub const BG_HOVER: u32 = 0x191b1f;
    pub const BG_PILL_TRACK: u32 = 0x121316;
    pub const BG_PILL_ACTIVE: u32 = 0x22d3ee;
    pub const TEXT_PRIMARY: u32 = 0xf4f4f5;
    pub const TEXT_SECONDARY: u32 = 0xa1a1aa;
    pub const ACCENT: u32 = 0x22d3ee;
    pub const SUCCESS: u32 = 0x2dd48f;
    pub const DANGER: u32 = 0xef4444;
}

/// Active tab inside the 4-tab CC-Switch (`MOONDROP Switch`) tray popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayTab {
    Presets,
    AutoGame,
    Gain,
    Icon,
}

/// Section inside the popover's Presets tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraySection {
    Pinned,
    Modes,
    Games,
    Saved,
}

impl TraySection {
    pub const ALL: [Self; 4] = [Self::Pinned, Self::Modes, Self::Games, Self::Saved];
}

impl TrayTab {
    pub const ALL: [Self; 4] = [Self::Presets, Self::AutoGame, Self::Gain, Self::Icon];

    pub fn label(self) -> &'static str {
        match self {
            Self::Presets => "Presets",
            Self::AutoGame => "Auto Game",
            Self::Gain => "Gain",
            Self::Icon => "Icon",
        }
    }

    pub fn localized_label(self, s: &'static crate::i18n::Strings) -> &'static str {
        match self {
            Self::Presets => s.tray_tab_presets,
            Self::AutoGame => s.tray_tab_auto_game,
            Self::Gain => s.tray_tab_gain,
            Self::Icon => s.tray_tab_icon,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Presets => 0,
            Self::AutoGame => 1,
            Self::Gain => 2,
            Self::Icon => 3,
        }
    }
}

/// Actions triggered from the tray popover back to the application lifecycle controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverAction {
    OpenMainWindow,
    Quit,
    /// Emitted after the popover mutates backend state (EQ preset, global gain, or Auto Game Mode)
    /// so any open main window stays in sync.
    StateChanged,
}

/// Coalesced batch of popover actions drained by the main lifecycle loop in a single tick.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PopoverActionBatch {
    pub open_main_window: bool,
    pub quit: bool,
    pub state_changed: bool,
}

pub fn emit_state_changed(action_tx: &Sender<PopoverAction>) {
    let _ = action_tx.send(PopoverAction::StateChanged);
}

pub fn collect_popover_actions(
    actions: impl IntoIterator<Item = PopoverAction>,
) -> PopoverActionBatch {
    let mut batch = PopoverActionBatch::default();
    for action in actions {
        match action {
            PopoverAction::OpenMainWindow => batch.open_main_window = true,
            PopoverAction::Quit => batch.quit = true,
            PopoverAction::StateChanged => batch.state_changed = true,
        }
    }
    batch
}

/// Computes `(origin_x, origin_y, opens_upward)` for a tray popover near `(cursor_x, cursor_y)`
/// within the monitor work area. `opens_upward` is `true` when anchored above a bottom taskbar
/// and `false` when opening below a top taskbar.
#[allow(clippy::too_many_arguments)]
pub fn compute_popover_placement(
    cursor_x: f32,
    cursor_y: f32,
    popover_w: f32,
    popover_h: f32,
    work_x: f32,
    work_y: f32,
    work_w: f32,
    work_h: f32,
) -> (f32, f32, bool) {
    let safe_w = if work_w.is_finite() && work_w > 0.0 {
        work_w
    } else {
        1920.0
    };
    let safe_h = if work_h.is_finite() && work_h > 0.0 {
        work_h
    } else {
        1080.0
    };
    let safe_wx = if work_x.is_finite() { work_x } else { 0.0 };
    let safe_wy = if work_y.is_finite() { work_y } else { 0.0 };
    let cx = if cursor_x.is_finite() {
        cursor_x
    } else {
        safe_wx + safe_w - popover_w / 2.0 - SCREEN_MARGIN
    };
    let cy = if cursor_y.is_finite() {
        cursor_y
    } else {
        safe_wy + safe_h - SCREEN_MARGIN
    };

    let min_x = safe_wx + SCREEN_MARGIN;
    let max_x = (safe_wx + safe_w - popover_w - SCREEN_MARGIN).max(min_x);
    let x = (cx - popover_w / 2.0).clamp(min_x, max_x);

    let min_y = safe_wy + SCREEN_MARGIN;
    let max_y = (safe_wy + safe_h - popover_h - SCREEN_MARGIN).max(min_y);
    let above_y = cy - popover_h - CURSOR_GAP;
    let opens_upward = above_y >= min_y;
    let y = if opens_upward {
        above_y.clamp(min_y, max_y)
    } else {
        (cy + CURSOR_GAP).clamp(min_y, max_y)
    };

    (x, y, opens_upward)
}

/// Computes the top-left logical `(x, y)` origin for a popover of size `(popover_w, popover_h)`
/// triggered near `(cursor_x, cursor_y)` within the monitor work area `(work_x, work_y, work_w, work_h)`.
#[allow(clippy::too_many_arguments)]
pub fn compute_popover_origin(
    cursor_x: f32,
    cursor_y: f32,
    popover_w: f32,
    popover_h: f32,
    work_x: f32,
    work_y: f32,
    work_w: f32,
    work_h: f32,
) -> (f32, f32) {
    let (x, y, _) = compute_popover_placement(
        cursor_x, cursor_y, popover_w, popover_h, work_x, work_y, work_w, work_h,
    );
    (x, y)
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

fn preset_badge_symbol(index: u8) -> &'static str {
    match index {
        0 => "EQ",
        3 => "F1",
        4 => "F2",
        1 => "♪",
        2 => "★",
        _ => "MD",
    }
}

/// Exact 4-tab CC-Switch (`MOONDROP Switch`) compact GPUI tray popover (`340×520`).
pub struct TrayPopoverView {
    backend: Arc<AppBackend>,
    action_tx: Sender<PopoverAction>,
    tray_icon_tx: Option<Sender<RgbaImage>>,
    opens_upward: bool,
    active_tab: TrayTab,
    section: TraySection,
    tab_gen: u64,
    device_status: DeviceStatusDto,
    game_status: GameModeStatusDto,
    official_presets: Vec<SavedPreset>,
    saved_presets: Vec<SavedPreset>,
    favorites: Vec<String>,
    active_saved_preset_id: Option<String>,
    last_applied_key: Option<String>,
    apply_confirm_gen: u64,
    busy: bool,
    status_hint: Option<String>,
    status_is_error: bool,
    status_seq: u64,
    // Gain tab state
    gain_slider: Entity<SliderState>,
    gain_preview_db: f32,
    // Auto Game tab state
    exe_input: Entity<InputState>,
    new_rule_preset: Option<u8>,
    new_rule_saved_preset_id: Option<String>,
    /// `true` while the rules card asks the user to confirm "Clear All".
    confirm_clear_rules: bool,
    /// The Auto Game tab shows the "Add game" form instead of the rules list.
    adding_rule: bool,
    picker_loading: bool,
    running_exes: Vec<String>,
    // Icon tab state
    icon_spec: IconSpec,
    icon_badge_input: Entity<InputState>,
    icon_preview: RgbaImage,
    app_logo: RgbaImage,
    tab_scroll_handle: ScrollHandle,
    tab_smooth_scroll: motion::SmoothScrollState,
    // Footer toggles
    autostart_enabled: bool,
    lightweight_mode: bool,
    _subscriptions: Vec<Subscription>,
}

impl TrayPopoverView {
    pub fn new(
        backend: Arc<AppBackend>,
        action_tx: Sender<PopoverAction>,
        tray_icon_tx: Option<Sender<RgbaImage>>,
        opens_upward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if !cx.theme().is_dark() {
            apply_dark_theme(cx);
        }

        let lang = backend.language();
        let game_status = backend
            .game_mode_status()
            .unwrap_or_else(|_| fallback_game_status());
        let official_presets = backend.official_presets();
        let saved_presets = backend.saved_presets();
        let favorites = backend.favorites();
        let active_saved_preset_id = backend.active_saved_preset_id();
        let autostart_enabled = backend.is_autostart_enabled();
        let lightweight_mode = backend.is_lightweight_mode();
        let icon_spec = IconSpec::default();
        let icon_preview = backend.load_tray_icon();
        let app_logo = render_default_moondrop_icon(64);

        let gain_slider = cx.new(|_| {
            SliderState::new()
                .min(-18.0)
                .max(0.0)
                .step(0.5)
                .default_value(0.0)
        });
        let exe_input = cx
            .new(|cx| InputState::new(window, cx).placeholder(lang.strings().game_exe_placeholder));
        let icon_badge_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("MD")
                .default_value(icon_spec.badge_text.clone())
        });

        let gain_sub = cx.subscribe_in(
            &gain_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| match event {
                SliderEvent::Change(val) => {
                    this.gain_preview_db = clamp_global_gain_db(val.end());
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let db = clamp_global_gain_db(val.end());
                    this.gain_preview_db = db;
                    this.apply_gain(db, window, cx);
                }
            },
        );

        let exe_sub = cx.subscribe_in(
            &exe_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.add_game_rule(window, cx);
                }
                _ => {}
            },
        );

        let badge_sub = cx.subscribe_in(
            &icon_badge_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let raw = state.read(cx).value().to_string();
                    let clean = sanitize_badge_text(&raw);
                    if raw != clean {
                        state.update(cx, |s, cx| s.set_value(clean.clone(), window, cx));
                    }
                    this.icon_spec.badge_text = clean;
                    this.icon_preview = render_custom_icon(&this.icon_spec, 64);
                    cx.notify();
                }
            },
        );

        // Auto-dismiss popover when it loses window focus (matches old tray.html blur behavior).
        let blur_sub = cx.observe_window_activation(window, |_this, window, _cx| {
            if !window.is_window_active() {
                window.remove_window();
            }
        });

        let mut view = Self {
            backend,
            action_tx,
            tray_icon_tx,
            opens_upward,
            active_tab: TrayTab::Presets,
            section: if favorites.is_empty() {
                TraySection::Modes
            } else {
                TraySection::Pinned
            },
            tab_gen: 0,
            device_status: DeviceStatusDto::disconnected(),
            game_status,
            official_presets,
            saved_presets,
            favorites,
            active_saved_preset_id,
            last_applied_key: None,
            apply_confirm_gen: 0,
            busy: false,
            status_hint: None,
            status_is_error: false,
            status_seq: 0,
            gain_slider,
            gain_preview_db: 0.0,
            exe_input,
            new_rule_preset: None,
            new_rule_saved_preset_id: None,
            confirm_clear_rules: false,
            adding_rule: false,
            picker_loading: false,
            running_exes: Vec::new(),
            icon_spec,
            icon_badge_input,
            icon_preview,
            app_logo,
            tab_scroll_handle: ScrollHandle::default(),
            tab_smooth_scroll: motion::SmoothScrollState::default(),
            autostart_enabled,
            lightweight_mode,
            _subscriptions: vec![gain_sub, exe_sub, badge_sub, blur_sub],
        };
        view.refresh(window, cx);
        view
    }

    fn set_hint(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.status_hint = Some(msg.into());
        self.status_is_error = is_error;
        self.status_seq = self.status_seq.wrapping_add(1);
        cx.notify();
    }

    fn switch_tab(&mut self, tab: TrayTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.confirm_clear_rules = false;
            self.tab_gen = self.tab_gen.wrapping_add(1);
            self.reset_list_scroll();
            cx.notify();
        }
    }

    fn handle_tab_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx.reduce_motion() || event.delta.precise() {
            return;
        }
        let line_height = window.line_height();
        let delta_y: f32 = event.delta.pixel_delta(line_height).y.into();
        let current_y: f32 = self.tab_scroll_handle.offset().y.into();
        let max_y: f32 = self.tab_scroll_handle.max_offset().y.into();
        if max_y <= 0.5 {
            return;
        }
        cx.stop_propagation();
        let started = self
            .tab_smooth_scroll
            .push_wheel_delta(current_y, max_y, delta_y * 1.1);
        if started {
            self.schedule_tab_scroll_frame(window, cx);
        }
    }

    fn schedule_tab_scroll_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                let now = std::time::Instant::now();
                let dt = this
                    .tab_smooth_scroll
                    .last_tick
                    .map(|t| now.saturating_duration_since(t).as_secs_f32())
                    .unwrap_or(1.0 / 60.0);
                this.tab_smooth_scroll.last_tick = Some(now);

                let offset = this.tab_scroll_handle.offset();
                let current_y: f32 = offset.y.into();
                let max_y: f32 = this.tab_scroll_handle.max_offset().y.into();

                if let Some(next_y) = this.tab_smooth_scroll.step(current_y, max_y, dt) {
                    this.tab_scroll_handle
                        .set_offset(point(offset.x, px(next_y)));
                    cx.notify();
                    if this.tab_smooth_scroll.animating {
                        this.schedule_tab_scroll_frame(window, cx);
                    }
                }
            });
        });
    }

    fn sync_gain_slider(&mut self, db: f32, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = clamp_global_gain_db(db);
        self.gain_preview_db = clamped;
        self.gain_slider
            .update(cx, |s, cx| s.set_value(clamped, window, cx));
    }

    /// Refreshes device status, game mode state, and footer toggles off the UI thread.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(gs) = self.backend.game_mode_status() {
            self.game_status = gs;
        }
        self.saved_presets = self.backend.saved_presets();
        self.favorites = self.backend.favorites();
        self.active_saved_preset_id = self.backend.active_saved_preset_id();
        self.autostart_enabled = self.backend.is_autostart_enabled();
        self.lightweight_mode = self.backend.is_lightweight_mode();

        if self.busy {
            cx.notify();
            return;
        }
        self.busy = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.get_status() })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(status) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_gain_slider(gain, window, cx);
                    }
                    Err(err) => {
                        let lang = view.backend.language();
                        view.set_hint(lang.msg_status_error(&lang.describe_error(&err)), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_preset(&mut self, preset_index: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let prev_eq = self.device_status.active_eq_index;
        self.device_status.active_eq_index = preset_index;
        self.busy = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.set_eq_preset(preset_index) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(status) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_gain_slider(gain, window, cx);
                        view.last_applied_key = Some(hardware_favorite_key(preset_index));
                        view.apply_confirm_gen = view.apply_confirm_gen.wrapping_add(1);
                        let lang = view.backend.language();
                        view.set_hint(
                            format!(
                                "✓ {}",
                                lang.msg_preset_saved(lang.preset_short_name(preset_index))
                            ),
                            false,
                            cx,
                        );
                        emit_state_changed(&view.action_tx);
                    }
                    Err(err) => {
                        view.device_status.active_eq_index = prev_eq;
                        let lang = view.backend.language();
                        view.set_hint(lang.msg_preset_failed(&lang.describe_error(&err)), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_saved_preset(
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
        cx.notify();

        let id_confirm = id.clone();
        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.apply_saved_preset(&id) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok((status, _bands)) => {
                        let gain = status.global_gain_db;
                        view.device_status = status;
                        view.sync_gain_slider(gain, window, cx);
                        view.active_saved_preset_id = view.backend.active_saved_preset_id();
                        view.last_applied_key = Some(id_confirm);
                        view.apply_confirm_gen = view.apply_confirm_gen.wrapping_add(1);
                        let lang = view.backend.language();
                        view.set_hint(
                            format!("✓ {}", lang.msg_saved_preset_active(&title)),
                            false,
                            cx,
                        );
                        emit_state_changed(&view.action_tx);
                    }
                    Err(err) => {
                        view.device_status.active_eq_index = prev_eq;
                        view.active_saved_preset_id = prev_saved;
                        let lang = view.backend.language();
                        view.set_hint(lang.msg_preset_failed(&lang.describe_error(&err)), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_gain(&mut self, gain_db: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let clamped = clamp_global_gain_db(gain_db);
        self.sync_gain_slider(clamped, window, cx);
        self.busy = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.set_global_gain(clamped) })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(status) => {
                        let actual = status.global_gain_db;
                        view.device_status = status;
                        view.sync_gain_slider(actual, window, cx);
                        view.status_hint = None;
                        emit_state_changed(&view.action_tx);
                    }
                    Err(err) => {
                        let fallback = view.device_status.global_gain_db;
                        view.sync_gain_slider(fallback, window, cx);
                        let lang = view.backend.language();
                        view.set_hint(lang.msg_gain_failed(&lang.describe_error(&err)), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_game_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let lang = self.backend.language();
        match self.backend.set_game_mode_enabled(enabled) {
            Ok(status) => {
                self.game_status = status;
                self.set_hint(
                    if enabled {
                        lang.msg_game_mode_on()
                    } else {
                        lang.msg_game_mode_off()
                    },
                    false,
                    cx,
                );
                emit_state_changed(&self.action_tx);
            }
            Err(err) => self.set_hint(
                lang.msg_game_mode_error(&lang.describe_error(&err)),
                true,
                cx,
            ),
        }
    }

    fn toggle_revert_on_exit(&mut self, revert: bool, cx: &mut Context<Self>) {
        let lang = self.backend.language();
        match self.backend.set_game_mode_revert_on_exit(revert) {
            Ok(status) => {
                self.game_status = status;
                self.set_hint(
                    if revert {
                        lang.msg_revert_on()
                    } else {
                        lang.msg_revert_off()
                    },
                    false,
                    cx,
                );
                emit_state_changed(&self.action_tx);
            }
            Err(err) => self.set_hint(
                lang.msg_game_mode_error(&lang.describe_error(&err)),
                true,
                cx,
            ),
        }
    }

    fn add_game_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.backend.language();
        let raw_exe = self.exe_input.read(cx).value().to_string();
        let norm = normalize_exe_name(&raw_exe);
        if norm.is_empty() {
            self.set_hint(lang.msg_enter_exe_first(), true, cx);
            return;
        }
        let saved_id = self.new_rule_saved_preset_id.clone();
        let preset_idx = if saved_id.is_some() {
            RAYS_PEQ_INDEX
        } else if let Some(idx) = self.new_rule_preset {
            idx
        } else {
            self.set_hint(lang.msg_choose_eq_first(), true, cx);
            return;
        };
        let title = derive_display_name(&norm, "");
        let target = saved_id
            .as_deref()
            .and_then(|id| self.saved_preset_title(id))
            .unwrap_or(lang.preset_short_name(preset_idx))
            .to_string();
        match self
            .backend
            .upsert_game_rule_with_saved(&norm, &title, preset_idx, saved_id, true)
        {
            Ok(status) => {
                self.game_status = status;
                self.exe_input
                    .update(cx, |s, cx| s.set_value(String::new(), window, cx));
                self.new_rule_preset = None;
                self.new_rule_saved_preset_id = None;
                self.adding_rule = false;
                self.reset_list_scroll();
                self.set_hint(lang.msg_rule_assigned(&title, &norm, &target), false, cx);
                emit_state_changed(&self.action_tx);
            }
            Err(err) => self.set_hint(
                lang.msg_rule_save_failed(&lang.describe_error(&err)),
                true,
                cx,
            ),
        }
    }

    fn toggle_rule_enabled(
        &mut self,
        exe: &str,
        display_name: &str,
        preset_index: u8,
        saved_preset_id: Option<String>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        if let Ok(status) = self.backend.upsert_game_rule_with_saved(
            exe,
            display_name,
            preset_index,
            saved_preset_id,
            enabled,
        ) {
            self.game_status = status;
            emit_state_changed(&self.action_tx);
            cx.notify();
        }
    }

    fn delete_rule(&mut self, exe: &str, cx: &mut Context<Self>) {
        if let Ok(status) = self.backend.remove_game_rule(exe) {
            self.game_status = status;
            emit_state_changed(&self.action_tx);
            cx.notify();
        }
    }

    fn reset_rules(&mut self, cx: &mut Context<Self>) {
        self.confirm_clear_rules = false;
        if let Ok(status) = self.backend.reset_game_rules() {
            self.game_status = status;
            self.set_hint(self.backend.language().msg_rules_cleared(), false, cx);
            emit_state_changed(&self.action_tx);
        }
    }

    fn set_section(&mut self, section: TraySection, cx: &mut Context<Self>) {
        if self.section != section {
            self.section = section;
            self.reset_list_scroll();
            cx.notify();
        }
    }

    fn reset_list_scroll(&mut self) {
        self.tab_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.tab_smooth_scroll.reset();
    }

    /// Switches the Auto Game tab between its rules and the "Add game" form, which lists the
    /// programs running right now.
    fn set_adding_rule(&mut self, adding: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.adding_rule == adding {
            return;
        }
        self.adding_rule = adding;
        self.confirm_clear_rules = false;
        self.reset_list_scroll();
        if !adding {
            cx.notify();
            return;
        }
        if self.picker_loading {
            cx.notify();
            return;
        }
        self.picker_loading = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn_in(window, async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { backend.list_running_exes() })
                .await;
            let _ = this.update_in(cx, |view, _window, cx| {
                view.picker_loading = false;
                view.running_exes = list;
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_custom_icon(&mut self, cx: &mut Context<Self>) {
        let img = render_custom_icon(&self.icon_spec, 64);
        match self.backend.save_custom_icon(&img) {
            Ok(()) => {
                self.icon_preview = img.clone();
                if let Some(tx) = &self.tray_icon_tx {
                    let _ = tx.send(img);
                }
                let msg = self.backend.language().strings().toast_icon_applied;
                self.set_hint(msg, false, cx);
            }
            Err(err) => self.set_hint(self.backend.language().msg_icon_failed(&err), true, cx),
        }
    }

    fn reset_custom_icon(&mut self, cx: &mut Context<Self>) {
        match self.backend.reset_custom_icon() {
            Ok(default_img) => {
                self.icon_preview = default_img.clone();
                if let Some(tx) = &self.tray_icon_tx {
                    let _ = tx.send(default_img);
                }
                let msg = self.backend.language().strings().toast_icon_reset;
                self.set_hint(msg, false, cx);
            }
            Err(err) => self.set_hint(self.backend.language().msg_icon_failed(&err), true, cx),
        }
    }

    fn toggle_favorite(&mut self, key: String, cx: &mut Context<Self>) {
        if let Ok((favs, _is_fav)) = self.backend.toggle_favorite(&key) {
            self.favorites = favs;
            emit_state_changed(&self.action_tx);
            cx.notify();
        }
    }

    fn is_favorite(&self, key: &str) -> bool {
        self.favorites.iter().any(|k| k == key)
    }

    fn render_star_toggle(
        &self,
        id: SharedString,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_fav = self.is_favorite(&key);
        div()
            .id(id)
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(if is_fav {
                rgb(0xf59e0b)
            } else {
                rgb(tray_palette::TEXT_SECONDARY)
            })
            .opacity(if is_fav { 1.0 } else { 0.55 })
            .hover(|s| {
                s.bg(rgba(0xf59e0b22))
                    .text_color(rgb(0xf59e0b))
                    .opacity(1.0)
            })
            .on_click(cx.listener(move |this, _ev, _window, cx| {
                cx.stop_propagation();
                this.toggle_favorite(key.clone(), cx);
            }))
            .child(if is_fav { "★" } else { "☆" })
    }

    fn render_presets_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.backend.language();
        let s = lang.strings();
        let connected = self.device_status.connected;
        let active_eq = self.device_status.active_eq_index;
        let busy = self.busy;
        let active_saved = self.active_saved_preset_id.as_deref();

        let section = self.section;
        let section_options = TraySection::ALL
            .into_iter()
            .map(|target| SegmentedOption {
                id: SharedString::from(format!("tray-section-{target:?}")),
                label: SharedString::from(match target {
                    TraySection::Pinned => lang.tray_section_pinned(),
                    TraySection::Modes => lang.tray_section_modes(),
                    TraySection::Games => lang.tray_section_games(),
                    TraySection::Saved => lang.presets_section_saved(),
                }),
                disabled: false,
                on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                    this.set_section(target, cx);
                })),
            })
            .collect();
        let empty_note = |text: &'static str| {
            div()
                .w_full()
                .px(px(16.0))
                .py(px(24.0))
                .text_center()
                .text_size(px(12.0))
                .text_color(rgb(tray_palette::TEXT_SECONDARY))
                .child(text)
        };

        let rows =
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .when(
                    section == TraySection::Pinned && self.favorites.is_empty(),
                    |col| col.child(empty_note(lang.tray_pinned_empty())),
                )
                .when(
                    section == TraySection::Saved && self.saved_presets.is_empty(),
                    |col| col.child(empty_note(s.saved_presets_empty)),
                )
                .when(section == TraySection::Pinned, |col| {
                    col.children(self.favorites.iter().enumerate().filter_map(
                        |(f_idx, fav_key)| {
                            if let Some(hw_idx) = parse_hardware_favorite_key(fav_key) {
                                let preset = PRESETS.iter().find(|p| p.index == hw_idx)?;
                                let is_active = connected && active_eq == preset.index;
                                let accent_hex = preset.accent_hex;
                                let key_star = fav_key.clone();

                                Some(
                                    div()
                                        .id(SharedString::from(format!("cc-fav-row-{f_idx}")))
                                        .w_full()
                                        .px(px(10.0))
                                        .py(px(7.0))
                                        .rounded(px(10.0))
                                        .bg(if is_active {
                                            rgba((accent_hex << 8) | 0x1e)
                                        } else {
                                            rgba(0xf59e0b0d)
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .when(connected && !busy, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| s.bg(rgb(tray_palette::BG_HOVER)))
                                                .active(|s| s.bg(rgb(tray_palette::BG_PILL_TRACK)))
                                                .on_click(cx.listener(
                                                    move |this, _ev, window, cx| {
                                                        this.apply_preset(hw_idx, window, cx);
                                                    },
                                                ))
                                        })
                                        .when(!connected || busy, |el| el.opacity(0.6))
                                        .child(
                                            div()
                                                .size(px(32.0))
                                                .flex_shrink_0()
                                                .rounded(px(99.0))
                                                .bg(rgb(tray_palette::BG_ELEVATED))
                                                .border_1()
                                                .border_color(if is_active {
                                                    rgb(accent_hex)
                                                } else {
                                                    rgba(0xf59e0b44)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(accent_hex))
                                                .child(preset_badge_symbol(preset.index)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(1.5))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                                        .child(
                                                            s.hw_title(preset.index, preset.title),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .text_size(px(11.0))
                                                        .text_color(rgb(
                                                            tray_palette::TEXT_SECONDARY,
                                                        ))
                                                        .child(s.hw_subtitle(
                                                            preset.index,
                                                            preset.subtitle,
                                                        ))
                                                        .when(is_active, |row| {
                                                            row.child(
                                                                div()
                                                                    .text_color(rgb(accent_hex))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .child(format!(
                                                                        "• {}",
                                                                        s.active_badge
                                                                    )),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .child(self.render_star_toggle(
                                            SharedString::from(format!("cc-fav-star-{f_idx}")),
                                            key_star,
                                            cx,
                                        ))
                                        .into_any_element(),
                                )
                            } else {
                                let preset = self
                                    .saved_presets
                                    .iter()
                                    .chain(self.official_presets.iter())
                                    .find(|p| p.id == *fav_key)?;
                                let is_active = connected
                                    && active_eq == RAYS_PEQ_INDEX
                                    && active_saved == Some(preset.id.as_str());
                                let (badge, accent_hex) = preset_badge_and_accent(&preset.id);
                                let id_click = preset.id.clone();
                                let title_click = preset.title.clone();
                                let key_star = fav_key.clone();

                                Some(
                                    div()
                                        .id(SharedString::from(format!("cc-fav-row-{f_idx}")))
                                        .w_full()
                                        .px(px(10.0))
                                        .py(px(7.0))
                                        .rounded(px(10.0))
                                        .bg(if is_active {
                                            rgba((accent_hex << 8) | 0x1e)
                                        } else {
                                            rgba(0xf59e0b0d)
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .when(connected && !busy, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| s.bg(rgb(tray_palette::BG_HOVER)))
                                                .active(|s| s.bg(rgb(tray_palette::BG_PILL_TRACK)))
                                                .on_click(cx.listener(
                                                    move |this, _ev, window, cx| {
                                                        this.apply_saved_preset(
                                                            id_click.clone(),
                                                            title_click.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                ))
                                        })
                                        .when(!connected || busy, |el| el.opacity(0.6))
                                        .child(
                                            if let Some(icon) =
                                                game_icon_for_preset(&preset.id, &preset.title)
                                            {
                                                render_game_icon(
                                                    icon,
                                                    32.0,
                                                    8.0,
                                                    if is_active {
                                                        (accent_hex << 8) | 0xcc
                                                    } else {
                                                        0xf59e0b55
                                                    },
                                                )
                                                .into_any_element()
                                            } else {
                                                div()
                                                    .size(px(32.0))
                                                    .flex_shrink_0()
                                                    .rounded(px(99.0))
                                                    .bg(rgb(tray_palette::BG_ELEVATED))
                                                    .border_1()
                                                    .border_color(if is_active {
                                                        rgb(accent_hex)
                                                    } else {
                                                        rgba(0xf59e0b44)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(9.5))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(accent_hex))
                                                    .child(badge)
                                                    .into_any_element()
                                            },
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .flex()
                                                .flex_col()
                                                .gap(px(1.5))
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                                        .child(preset.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .text_size(px(11.0))
                                                        .text_color(rgb(
                                                            tray_palette::TEXT_SECONDARY,
                                                        ))
                                                        .child(div().min_w_0().truncate().child(
                                                            if preset.desc.is_empty() {
                                                                lang.preset_source_label(
                                                                    &preset.source,
                                                                )
                                                                .to_string()
                                                            } else {
                                                                preset.desc.clone()
                                                            },
                                                        ))
                                                        .when(is_active, |row| {
                                                            row.child(
                                                                div()
                                                                    .text_color(rgb(accent_hex))
                                                                    .font_weight(FontWeight::MEDIUM)
                                                                    .child(format!(
                                                                        "• {}",
                                                                        s.active_badge
                                                                    )),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .child(self.render_star_toggle(
                                            SharedString::from(format!("cc-fav-star-{f_idx}")),
                                            key_star,
                                            cx,
                                        ))
                                        .into_any_element(),
                                )
                            }
                        },
                    ))
                })
                .when(section == TraySection::Modes, |col| {
                    col.children(PRESETS.iter().map(|preset| {
                        let is_active = connected && active_eq == preset.index;
                        let preset_idx = preset.index;
                        let accent_hex = preset.accent_hex;
                        let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
                        let fav_key = hardware_favorite_key(preset.index);
                        let just_applied = is_active
                            && self.apply_confirm_gen > 0
                            && self.last_applied_key.as_deref() == Some(fav_key.as_str());
                        let confirm_gen = self.apply_confirm_gen;

                        div()
                            .id(SharedString::from(format!(
                                "cc-preset-row-{}",
                                preset.index
                            )))
                            .w_full()
                            .px(px(10.0))
                            .py(px(5.5))
                            .rounded(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .when(connected && !busy, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(rgb(tray_palette::BG_HOVER)))
                                    .active(|s| s.bg(rgb(tray_palette::BG_PILL_TRACK)))
                                    .on_click(cx.listener(move |this, _ev, window, cx| {
                                        this.apply_preset(preset_idx, window, cx);
                                    }))
                            })
                            .when(!connected || busy, |el| el.opacity(0.6))
                            .child(
                                // 35x35 circular badge matching tray.html .preset-badge
                                div()
                                    .size(px(35.0))
                                    .flex_shrink_0()
                                    .rounded(px(99.0))
                                    .bg(rgb(tray_palette::BG_ELEVATED))
                                    .border_1()
                                    .border_color(if is_active {
                                        rgb(tray_palette::ACCENT)
                                    } else {
                                        rgba(0xffffff10)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(accent_hex))
                                    .child(preset_badge_symbol(preset.index)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                                    .child(s.hw_title(preset.index, preset.title)),
                                            )
                                            .when(just_applied, |row| {
                                                row.child(render_tray_confirm_check((
                                                    "tray-hw-check",
                                                    confirm_gen,
                                                )))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(px(11.5))
                                            .text_color(rgb(tray_palette::TEXT_SECONDARY))
                                            .child(s.hw_subtitle(preset.index, preset.subtitle))
                                            .when(is_active, |row| {
                                                row.child(
                                                    div()
                                                        .text_color(rgb(tray_palette::ACCENT))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child(format!("• {}", s.active_badge)),
                                                )
                                            }),
                                    ),
                            )
                            .child(self.render_star_toggle(
                                SharedString::from(format!("cc-hw-star-{}", preset.index)),
                                fav_key,
                                cx,
                            ))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .text_color(if is_active {
                                        rgb(tray_palette::ACCENT)
                                    } else {
                                        rgb(tray_palette::TEXT_SECONDARY)
                                    })
                                    .opacity(if is_active { 1.0 } else { 0.65 })
                                    .child("›"),
                            )
                            .with_spring(
                                ("cc-preset-spring", preset.index as usize),
                                SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                                |row, emphasis| {
                                    let bg = motion::lerp_rgb_alpha(
                                        tray_palette::BG,
                                        0x00,
                                        tray_palette::ACCENT,
                                        0x18,
                                        emphasis,
                                    );
                                    row.bg(bg)
                                },
                            )
                    }))
                })
                .when(section == TraySection::Games, |col| {
                    col.children(self.official_presets.chunks(2).enumerate().map(
                        |(row_idx, pair)| {
                            div().w_full().flex().gap(px(4.0)).children(
                                pair.iter().enumerate().map(|(col_idx, preset)| {
                                    self.render_game_tile(row_idx * 2 + col_idx, preset, cx)
                                }),
                            )
                        },
                    ))
                })
                .when(section == TraySection::Saved, |col| {
                    let active_saved = self.active_saved_preset_id.as_deref();
                    col.children(self.saved_presets.iter().enumerate().map(|(s_idx, saved)| {
                        let is_active = connected
                            && active_eq == RAYS_PEQ_INDEX
                            && active_saved == Some(saved.id.as_str());
                        let id_click = saved.id.clone();
                        let title_click = saved.title.clone();
                        let fav_key = saved.id.clone();

                        div()
                            .id(SharedString::from(format!("cc-saved-row-{s_idx}")))
                            .w_full()
                            .px(px(10.0))
                            .py(px(7.5))
                            .rounded(px(10.0))
                            .bg(if is_active {
                                rgba(0x22d3ee24)
                            } else {
                                rgba(0x00000000)
                            })
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .when(connected && !busy, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(rgb(tray_palette::BG_HOVER)))
                                    .active(|s| s.bg(rgb(tray_palette::BG_PILL_TRACK)))
                                    .on_click(cx.listener(move |this, _ev, window, cx| {
                                        this.apply_saved_preset(
                                            id_click.clone(),
                                            title_click.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                            })
                            .when(!connected || busy, |el| el.opacity(0.6))
                            .child(
                                if let Some(icon) = game_icon_for_preset(&saved.id, &saved.title) {
                                    render_game_icon(
                                        icon,
                                        35.0,
                                        8.0,
                                        if is_active { 0x22d3eecc } else { 0xffffff22 },
                                    )
                                    .into_any_element()
                                } else {
                                    div()
                                        .size(px(35.0))
                                        .flex_shrink_0()
                                        .rounded(px(99.0))
                                        .bg(rgb(tray_palette::BG_ELEVATED))
                                        .border_1()
                                        .border_color(if is_active {
                                            rgb(tray_palette::ACCENT)
                                        } else {
                                            rgba(0xffffff10)
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(tray_palette::ACCENT))
                                        .child("★")
                                        .into_any_element()
                                },
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                            .child(saved.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(px(11.0))
                                            .text_color(rgb(tray_palette::TEXT_SECONDARY))
                                            .child(format!(
                                                "{} • {}",
                                                lang.preset_source_label(&saved.source),
                                                saved.author
                                            ))
                                            .when(is_active, |row| {
                                                row.child(
                                                    div()
                                                        .text_color(rgb(tray_palette::ACCENT))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child(format!("• {}", s.active_badge)),
                                                )
                                            }),
                                    ),
                            )
                            .child(self.render_star_toggle(
                                SharedString::from(format!("cc-saved-star-{s_idx}")),
                                fav_key,
                                cx,
                            ))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .text_color(if is_active {
                                        rgb(tray_palette::ACCENT)
                                    } else {
                                        rgb(tray_palette::TEXT_SECONDARY)
                                    })
                                    .opacity(if is_active { 1.0 } else { 0.65 })
                                    .child("›"),
                            )
                    }))
                });

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(render_sliding_segmented_control(
                "tray-section-seg",
                TraySection::ALL.iter().position(|&t| t == section),
                79.0,
                true,
                SegmentedTone::Cyan,
                section_options,
            ))
            .child(self.render_list("tray-presets-list", tray_palette::BG, 8.0, rows, cx))
    }

    /// Compact tile so all official games fit in the popover at once.
    fn render_game_tile(
        &self,
        index: usize,
        preset: &SavedPreset,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let connected = self.device_status.connected;
        let busy = self.busy;
        let is_active = connected
            && self.device_status.active_eq_index == RAYS_PEQ_INDEX
            && self.active_saved_preset_id.as_deref() == Some(preset.id.as_str());
        let (badge, accent_hex) = preset_badge_and_accent(&preset.id);
        let id_click = preset.id.clone();
        let title_click = preset.title.clone();
        let icon_border = if is_active {
            (accent_hex << 8) | 0xcc
        } else {
            0xffffff22
        };

        div()
            .id(SharedString::from(format!("cc-official-row-{index}")))
            .flex_1()
            .flex_basis(px(0.0))
            .min_w_0()
            .pl(px(8.0))
            .pr(px(4.0))
            .py(px(7.0))
            .rounded(px(10.0))
            .bg(if is_active {
                rgba((accent_hex << 8) | 0x1e)
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(connected && !busy, |el| {
                el.cursor_pointer()
                    .hover(|s| s.bg(rgb(tray_palette::BG_HOVER)))
                    .active(|s| s.bg(rgb(tray_palette::BG_PILL_TRACK)))
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.apply_saved_preset(id_click.clone(), title_click.clone(), window, cx);
                    }))
            })
            .when(!connected || busy, |el| el.opacity(0.6))
            .child(
                if let Some(icon) = game_icon_for_preset(&preset.id, &preset.title) {
                    render_game_icon(icon, 26.0, 7.0, icon_border).into_any_element()
                } else {
                    div()
                        .size(px(26.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent_hex))
                        .child(badge)
                        .into_any_element()
                },
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_active {
                        rgb(tray_palette::ACCENT)
                    } else {
                        rgb(tray_palette::TEXT_PRIMARY)
                    })
                    .child(compact_preset_title(&preset.title)),
            )
            .child(self.render_star_toggle(
                SharedString::from(format!("cc-off-star-{index}")),
                preset.id.clone(),
                cx,
            ))
    }

    /// The one scrollable region a tab may have; see [`list_box`].
    fn render_list(
        &self,
        id: &'static str,
        base_rgb: u32,
        gutter_px: f32,
        content: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        list_box(
            id,
            &self.tab_scroll_handle,
            gutter_px,
            base_rgb,
            base_rgb,
            content,
            cx.listener(|this, event, window, cx| {
                this.handle_tab_scroll_wheel(event, window, cx);
            }),
        )
    }

    fn saved_preset_title(&self, id: &str) -> Option<&str> {
        self.saved_presets
            .iter()
            .chain(self.official_presets.iter())
            .find(|p| p.id == id)
            .map(|p| p.title.as_str())
    }

    fn render_auto_game_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.backend.language();
        let s = lang.strings();
        let rule_count = self.game_status.rules.len();
        let enabled = self.game_status.enabled;
        let revert = self.game_status.revert_on_exit;
        let detected = self
            .game_status
            .detected_game_name
            .clone()
            .or_else(|| self.game_status.detected_exe.clone());
        let active_preset_label = self
            .game_status
            .active_rule_saved_preset_id
            .as_deref()
            .and_then(|id| self.saved_preset_title(id))
            .map(|t| format!("★ {t}"))
            .or_else(|| {
                self.game_status
                    .active_rule_preset
                    .map(|idx| lang.preset_short_name(idx).to_string())
            });
        let active_label = match (&detected, active_preset_label) {
            (Some(name), Some(preset)) => format!("{name} ({preset})"),
            (Some(name), None) => name.clone(),
            (None, _) if enabled => lang.tray_scanning().to_string(),
            _ => lang.tray_paused().to_string(),
        };
        let confirming = self.confirm_clear_rules && rule_count > 0;
        let view_options = [
            (
                false,
                "tray-game-rules",
                format!("{} ({rule_count})", s.game_rules_title),
            ),
            (true, "tray-game-add", lang.tray_add_game().to_string()),
        ]
        .into_iter()
        .map(|(adding, id, label)| SegmentedOption {
            id: SharedString::from(id),
            label: SharedString::from(label),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, window, cx| {
                this.set_adding_rule(adding, window, cx);
            })),
        })
        .collect();

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                // Card 1: Enable / Active / Revert
                div()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(s.game_title),
                            )
                            .child(Switch::new("tray-gm-enable").checked(enabled).on_click(
                                cx.listener(|this, checked: &bool, _w, cx| {
                                    this.toggle_game_mode(*checked, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(11.5))
                            .child(
                                div()
                                    .text_color(rgb(tray_palette::TEXT_SECONDARY))
                                    .child(lang.tray_active_game()),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if detected.is_some() {
                                        rgb(tray_palette::SUCCESS)
                                    } else {
                                        rgb(tray_palette::TEXT_SECONDARY)
                                    })
                                    .child(active_label),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(11.5))
                            .child(
                                div()
                                    .text_color(rgb(tray_palette::TEXT_SECONDARY))
                                    .child(s.game_revert_switch),
                            )
                            .child(Switch::new("tray-gm-revert").checked(revert).on_click(
                                cx.listener(|this, checked: &bool, _w, cx| {
                                    this.toggle_revert_on_exit(*checked, cx);
                                }),
                            )),
                    ),
            )
            .child(
                // Card 2: either the rules list or the "Add game" form
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(28.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            // The confirmation needs the whole row.
                            .when(!confirming, |row| {
                                row.child(render_sliding_segmented_control(
                                    "tray-game-seg",
                                    Some(usize::from(self.adding_rule)),
                                    98.0,
                                    true,
                                    SegmentedTone::Cyan,
                                    view_options,
                                ))
                            })
                            .child(div().flex_1())
                            .when(!self.adding_rule, |row| {
                                row.child(if confirming {
                                    // Cancel sits where "Clear All" was, so an accidental
                                    // double-click cancels instead of deleting everything.
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            Button::new("tray-confirm-clear-rules")
                                                .danger()
                                                .xsmall()
                                                .label(lang.game_confirm_clear(rule_count))
                                                .on_click(cx.listener(|this, _ev, _w, cx| {
                                                    this.reset_rules(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("tray-cancel-clear-rules")
                                                .secondary()
                                                .min_w(px(60.0))
                                                .xsmall()
                                                .label(s.settings_cancel_btn)
                                                .on_click(cx.listener(|this, _ev, _w, cx| {
                                                    this.confirm_clear_rules = false;
                                                    cx.notify();
                                                })),
                                        )
                                        .into_any_element()
                                } else {
                                    Button::new("tray-reset-rules")
                                        .secondary()
                                        .xsmall()
                                        .disabled(rule_count == 0)
                                        .label(s.game_clear_all)
                                        .on_click(cx.listener(|this, _ev, _w, cx| {
                                            this.confirm_clear_rules = true;
                                            cx.notify();
                                        }))
                                        .into_any_element()
                                })
                            }),
                    )
                    .map(|card| {
                        if self.adding_rule {
                            self.render_add_rule_form(card, cx).into_any_element()
                        } else {
                            let rules = div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .when(self.game_status.rules.is_empty(), |col| {
                                    col.child(
                                        div()
                                            .w_full()
                                            .py(px(10.0))
                                            .px(px(6.0))
                                            .text_size(px(11.0))
                                            .text_color(rgb(tray_palette::TEXT_SECONDARY))
                                            .child(lang.tray_rules_empty()),
                                    )
                                })
                                .children(self.game_status.rules.iter().enumerate().map(
                                    |(idx, rule)| {
                                        let exe_t = rule.exe_name.clone();
                                        let title_t = rule.display_name.clone();
                                        let preset_t = rule.preset_index;
                                        let saved_t = rule.saved_preset_id.clone();
                                        let exe_del = rule.exe_name.clone();
                                        let preset_desc = rule
                                            .saved_preset_id
                                            .as_deref()
                                            .and_then(|id| self.saved_preset_title(id))
                                            .map(|t| format!("★ {t}"))
                                            .unwrap_or_else(|| {
                                                lang.preset_short_name(rule.preset_index)
                                                    .to_string()
                                            });

                                        let rule_icon = game_icon_for_rule(
                                            rule.saved_preset_id.as_deref(),
                                            &rule.exe_name,
                                            &rule.display_name,
                                        );

                                        div()
                                        .w_full()
                                        .px(px(6.0))
                                        .py(px(4.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(tray_palette::BG))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(7.0))
                                                .when_some(rule_icon, |row, icon| {
                                                    row.child(render_game_icon(
                                                        icon, 22.0, 5.0, 0xffffff22,
                                                    ))
                                                })
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .flex()
                                                        .flex_col()
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(px(11.5))
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(rgb(
                                                                    tray_palette::TEXT_PRIMARY,
                                                                ))
                                                                .child(rule.display_name.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_size(px(10.0))
                                                                .text_color(rgb(
                                                                    tray_palette::TEXT_SECONDARY,
                                                                ))
                                                                .child(format!(
                                                                    "{} • {}",
                                                                    rule.exe_name, preset_desc
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(
                                                    Switch::new(SharedString::from(format!(
                                                        "tray-rule-sw-{idx}"
                                                    )))
                                                    .checked(rule.enabled)
                                                    .on_click(cx.listener(
                                                        move |this, checked: &bool, _w, cx| {
                                                            this.toggle_rule_enabled(
                                                                &exe_t,
                                                                &title_t,
                                                                preset_t,
                                                                saved_t.clone(),
                                                                *checked,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    Button::new(SharedString::from(format!(
                                                        "tray-rule-del-{idx}"
                                                    )))
                                                    .ghost()
                                                    .xsmall()
                                                    .label("×")
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _w, cx| {
                                                            this.delete_rule(&exe_del, cx);
                                                        },
                                                    )),
                                                ),
                                        )
                                    },
                                ));
                            card.child(self.render_list(
                                "tray-rules-list",
                                tray_palette::BG_ELEVATED,
                                10.0,
                                rules,
                                cx,
                            ))
                            .into_any_element()
                        }
                    }),
            )
    }

    /// Appends the "Add game" form: running programs, the `.exe` field, and the EQ to assign.
    fn render_add_rule_form(
        &self,
        card: gpui_kit::Div,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.backend.language();
        let s = lang.strings();
        let exe_filter = self.exe_input.read(cx).value().to_string();
        let programs = filter_running_exes(&self.running_exes, &exe_filter);
        let chips = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .when(self.picker_loading && programs.is_empty(), |list| {
                const CHIP_WIDTHS: [f32; 6] = [66.0, 88.0, 74.0, 96.0, 62.0, 80.0];
                list.children(CHIP_WIDTHS.into_iter().enumerate().map(|(idx, w)| {
                    div().w(px(w)).h(px(22.0)).rounded(px(5.0)).with_animation(
                        ("tray-run-skel", idx),
                        motion::skeleton_animation(),
                        move |chip, phase| chip.bg(motion::skeleton_shimmer_bg(phase, idx)),
                    )
                }))
            })
            .when(!self.picker_loading && programs.is_empty(), |list| {
                list.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(tray_palette::TEXT_SECONDARY))
                        .child(s.game_no_procs),
                )
            })
            .children(programs.into_iter().map(|exe| {
                let exe_click = exe.clone();
                Button::new(SharedString::from(format!("tray-run-{exe}")))
                    .secondary()
                    .xsmall()
                    .label(exe)
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.exe_input
                            .update(cx, |s, cx| s.set_value(exe_click.clone(), window, cx));
                        cx.notify();
                    }))
            }));
        let weak = cx.weak_entity();

        card.child(self.render_list(
            "tray-running-list",
            tray_palette::BG_ELEVATED,
            10.0,
            chips,
            cx,
        ))
        .child(Input::new(&self.exe_input).small())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().flex_1().min_w_0().child(EqDropdown::new(
                    "tray-eq-select",
                    lang,
                    self.new_rule_preset,
                    self.new_rule_saved_preset_id.as_deref(),
                    &self.official_presets,
                    &self.saved_presets,
                    move |choice, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            (this.new_rule_preset, this.new_rule_saved_preset_id) =
                                choice.into_selection();
                            cx.notify();
                        });
                    },
                )))
                .child(
                    Button::new("tray-add-rule")
                        .primary()
                        .small()
                        .disabled(
                            normalize_exe_name(&exe_filter).is_empty()
                                || (self.new_rule_preset.is_none()
                                    && self.new_rule_saved_preset_id.is_none()),
                        )
                        .label(s.game_assign_btn)
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.add_game_rule(window, cx);
                        })),
                ),
        )
    }

    fn render_gain_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.backend.language();
        let connected = self.device_status.connected;
        let busy = self.busy;
        let vid_pid = format_vid_pid(self.device_status.vendor_id, self.device_status.product_id);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(lang.strings().dac_output_gain),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::ACCENT))
                                    .child(format_db(self.gain_preview_db)),
                            ),
                    )
                    .child(Slider::new(&self.gain_slider).disabled(!connected || busy))
                    .child(div().w_full().flex().items_center().gap(px(5.0)).children(
                        QUICK_GAIN_PRESETS_DB.into_iter().map(|db| {
                            let is_cur = connected && (self.gain_preview_db - db).abs() < 0.15;
                            let btn = Button::new(SharedString::from(format!(
                                "tray-gain-btn-{}",
                                db as i32
                            )))
                            .xsmall()
                            .flex_1()
                            .disabled(!connected || busy)
                            .label(format!("{db:.0} dB"))
                            .on_click(cx.listener(
                                move |this, _ev, window, cx| {
                                    this.apply_gain(db, window, cx);
                                },
                            ));
                            if is_cur {
                                btn.primary()
                            } else {
                                btn.secondary()
                            }
                        }),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(info_row(
                        lang.tray_device(),
                        self.device_status.product_name.clone(),
                    ))
                    .child(info_row(
                        lang.tray_connection(),
                        if connected {
                            lang.tray_usb_direct().to_string()
                        } else {
                            lang.tray_disconnected().to_string()
                        },
                    ))
                    .child(info_row(
                        lang.tray_firmware(),
                        self.device_status.firmware_version.clone(),
                    ))
                    .child(info_row("USB VID : PID", vid_pid)),
            )
    }

    fn render_icon_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.backend.language();
        let s = lang.strings();
        let preview = self.icon_preview.clone();
        let active_shape = self.icon_spec.shape;
        let active_glyph = self.icon_spec.glyph;
        let active_rgb = self.icon_spec.color_rgb;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(lang.tray_icon_preview()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::ACCENT))
                                    .child("64×64"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .size(px(64.0))
                                    .flex_shrink_0()
                                    .rounded(px(10.0))
                                    .bg(rgb(tray_palette::BG))
                                    .border_1()
                                    .border_color(rgba(0xffffff18))
                                    .overflow_hidden()
                                    .child(
                                        canvas(
                                            |_b, _w, _cx| (),
                                            move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                                paint_rgba_preview(bounds, &preview, window);
                                            },
                                        )
                                        .size_full(),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div().flex().gap(px(4.0)).children(
                                            [
                                                (IconShape::Circle, s.shape_circle),
                                                (IconShape::Squircle, s.shape_squircle),
                                                (IconShape::None, s.shape_clear),
                                            ]
                                            .into_iter()
                                            .map(
                                                |(shape, label)| {
                                                    let btn = Button::new(SharedString::from(
                                                        format!("tray-shape-{shape:?}"),
                                                    ))
                                                    .xsmall()
                                                    .flex_1()
                                                    .label(label)
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _w, cx| {
                                                            this.icon_spec.shape = shape;
                                                            this.icon_preview = render_custom_icon(
                                                                &this.icon_spec,
                                                                64,
                                                            );
                                                            cx.notify();
                                                        },
                                                    ));
                                                    if active_shape == shape {
                                                        btn.primary()
                                                    } else {
                                                        btn.secondary()
                                                    }
                                                },
                                            ),
                                        ),
                                    )
                                    .child(
                                        div().flex().gap(px(4.0)).children(
                                            [
                                                (IconGlyph::Headphone, s.glyph_iem),
                                                (IconGlyph::Bolt, s.glyph_bolt),
                                                (IconGlyph::Wave, s.glyph_eq),
                                                (IconGlyph::Text, s.glyph_text),
                                            ]
                                            .into_iter()
                                            .map(
                                                |(glyph, label)| {
                                                    let btn = Button::new(SharedString::from(
                                                        format!("tray-glyph-{glyph:?}"),
                                                    ))
                                                    .xsmall()
                                                    .flex_1()
                                                    .label(label)
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _w, cx| {
                                                            this.icon_spec.glyph = glyph;
                                                            this.icon_preview = render_custom_icon(
                                                                &this.icon_spec,
                                                                64,
                                                            );
                                                            cx.notify();
                                                        },
                                                    ));
                                                    if active_glyph == glyph {
                                                        btn.primary()
                                                    } else {
                                                        btn.secondary()
                                                    }
                                                },
                                            ),
                                        ),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgb(tray_palette::BG_ELEVATED))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(lang.tray_accent_badge()),
                            )
                            .child(
                                div()
                                    .w(px(64.0))
                                    .child(Input::new(&self.icon_badge_input).xsmall()),
                            ),
                    )
                    .child(div().flex().items_center().gap(px(7.0)).children(
                        ACCENT_SWATCHES.iter().map(|&(name, rgb_arr, hex)| {
                            let selected = active_rgb == rgb_arr;
                            div()
                                .id(SharedString::from(format!("tray-swatch-{name}")))
                                .size(px(22.0))
                                .rounded(px(99.0))
                                .bg(rgb(hex))
                                .cursor_pointer()
                                .border_2()
                                .border_color(if selected {
                                    rgb(0xffffff)
                                } else {
                                    rgba(0x00000044)
                                })
                                .on_click(cx.listener(move |this, _ev, _w, cx| {
                                    this.icon_spec.color_rgb = rgb_arr;
                                    this.icon_preview = render_custom_icon(&this.icon_spec, 64);
                                    cx.notify();
                                }))
                        }),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        Button::new("tray-icon-reset")
                            .secondary()
                            .xsmall()
                            .flex_1()
                            .label(s.settings_reset_default)
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.reset_custom_icon(cx);
                            })),
                    )
                    .child(
                        Button::new("tray-icon-apply")
                            .primary()
                            .xsmall()
                            .flex_1()
                            .label(s.settings_apply_tray)
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.apply_custom_icon(cx);
                            })),
                    ),
            )
    }
}

fn render_tray_confirm_check(anim_id: (&'static str, u64)) -> impl IntoElement {
    div()
        .relative()
        .px(px(4.5))
        .py(px(1.0))
        .rounded(px(4.0))
        .bg(rgba(0x2dd48f22))
        .border_1()
        .border_color(rgba(0x2dd48f66))
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(tray_palette::SUCCESS))
        .child("✓")
        .with_animation(
            anim_id,
            motion::enter_animation(motion::DURATION_MICRO),
            |badge, t| badge.opacity(t).top(px(2.0 * (1.0 - t))),
        )
}

fn info_row(label: &'static str, value: String) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.5))
        .child(
            div()
                .text_color(rgb(tray_palette::TEXT_SECONDARY))
                .child(label),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(tray_palette::TEXT_PRIMARY))
                .child(value),
        )
}

impl Render for TrayPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let game_active = self.game_status.detected_exe.is_some();
        let header_title =
            if self.device_status.connected && !self.device_status.product_name.trim().is_empty() {
                self.device_status.product_name.clone()
            } else {
                "MOONDROP Hub".to_string()
            };
        let game_badge_text = if game_active {
            let game_name = self
                .game_status
                .detected_game_name
                .clone()
                .or_else(|| self.game_status.detected_exe.clone())
                .unwrap_or_else(|| "GAME".to_string())
                .to_ascii_uppercase();
            let preset_name = self
                .game_status
                .active_rule_saved_preset_id
                .as_deref()
                .and_then(|id| self.saved_preset_title(id))
                .map(compact_preset_title)
                .or_else(|| {
                    self.game_status
                        .active_rule_preset
                        .map(|i| self.backend.language().preset_short_name(i).to_string())
                });
            match preset_name {
                Some(p) => format!("{game_name} · {p}"),
                None => game_name,
            }
        } else {
            String::new()
        };
        let active_tab = self.active_tab;
        let tab_gen = self.tab_gen;

        // 340px total - 24px horizontal pad - 6px track pad = 310px inner -> 77.5px per tab
        let pill_w = 77.5_f32;
        let pill_target_x = px(active_tab.index() as f32 * pill_w);

        let body_inner = match active_tab {
            TrayTab::Presets => self.render_presets_tab(cx).into_any_element(),
            TrayTab::AutoGame => self.render_auto_game_tab(cx).into_any_element(),
            // These two fit as they are; the list box only covers unusually large text.
            TrayTab::Gain => {
                let content = self.render_gain_tab(cx).into_any_element();
                self.render_list("tray-gain", tray_palette::BG, 8.0, content, cx)
                    .into_any_element()
            }
            TrayTab::Icon => {
                let content = self.render_icon_tab(cx).into_any_element();
                self.render_list("tray-icon", tray_palette::BG, 8.0, content, cx)
                    .into_any_element()
            }
        };

        let body_column = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(8.0))
            .pb(px(6.0))
            .child(body_inner);
        let body = if tab_gen == 0 {
            body_column.into_any_element()
        } else {
            body_column
                .with_animation(
                    ("tray-tab-enter", tab_gen),
                    motion::enter_animation(motion::DURATION_POPOVER),
                    |el, t| el.opacity(t).top(px(motion::SLIDE_TAB_PX * (1.0 - t))),
                )
                .into_any_element()
        };

        let opens_upward = self.opens_upward;
        div()
            .relative()
            .size_full()
            .bg(rgb(tray_palette::BG))
            .border_1()
            .border_color(rgba(0xffffff16))
            .rounded(px(12.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .text_color(rgb(tray_palette::TEXT_PRIMARY))
            .with_animation(
                "tray-popover-enter",
                motion::enter_animation(motion::DURATION_POPOVER),
                move |shell, t| {
                    shell
                        .opacity(t)
                        .top(px(motion::popover_entrance_offset_px(t, opens_upward)))
                },
            )
            // Header ("MOONDROP Switch" + GAME pill + shortcut & refresh icons)
            .child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .pt(px(12.0))
                    .pb(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child({
                        let logo = self.app_logo.clone();
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .size(px(22.0))
                                    .flex_shrink_0()
                                    .rounded(px(99.0))
                                    .overflow_hidden()
                                    .child(
                                        canvas(
                                            |_b, _w, _cx| (),
                                            move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                                paint_rgba_preview(bounds, &logo, window);
                                            },
                                        )
                                        .size_full(),
                                    ),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(header_title),
                            )
                            .when(game_active, |row| {
                                row.child(
                                    div()
                                        .max_w(px(108.0))
                                        .flex_shrink_0()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(99.0))
                                        .bg(rgba(0x2dd48f22))
                                        .border_1()
                                        .border_color(rgba(0x2dd48f59))
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .size(px(5.5))
                                                .flex_shrink_0()
                                                .rounded(px(99.0))
                                                .bg(rgb(tray_palette::SUCCESS)),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(9.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(tray_palette::SUCCESS))
                                                .child(game_badge_text),
                                        ),
                                )
                            })
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                Button::new("tray-hdr-game")
                                    .ghost()
                                    .xsmall()
                                    .label(self.backend.language().strings().tray_tab_auto_game)
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.switch_tab(TrayTab::AutoGame, cx);
                                    })),
                            )
                            .child(
                                Button::new("tray-hdr-refresh")
                                    .ghost()
                                    .xsmall()
                                    .loading(self.busy)
                                    .disabled(self.busy)
                                    .label("↻")
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        this.refresh(window, cx);
                                    })),
                            ),
                    ),
            )
            // 4-tab segmented pill bar with spring-sliding active pill
            .child(
                div().w_full().px(px(12.0)).pb(px(8.0)).child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(30.0))
                        .p(px(3.0))
                        .rounded(px(99.0))
                        .bg(rgb(tray_palette::BG_PILL_TRACK))
                        .border_1()
                        .border_color(rgba(0x23262eff))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .absolute()
                                .top(px(2.0))
                                .w(px(pill_w))
                                .h(px(24.0))
                                .rounded(px(99.0))
                                .bg(rgb(tray_palette::BG_PILL_ACTIVE))
                                .with_spring(
                                    "tray-seg-pill-indicator",
                                    SpringAnimation::new(motion::SPRING_INDICATOR)
                                        .to(pill_target_x),
                                    |pill, x| pill.left(px(2.0) + x),
                                ),
                        )
                        .children(TrayTab::ALL.into_iter().map(|tab| {
                            let is_active = tab == active_tab;
                            div()
                                .id(SharedString::from(format!("tray-seg-{:?}", tab)))
                                .flex_1()
                                .h_full()
                                .rounded(px(99.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_active {
                                    rgb(tray_palette::BG)
                                } else {
                                    rgb(tray_palette::TEXT_SECONDARY)
                                })
                                .on_click(cx.listener(move |this, _ev, _w, cx| {
                                    this.switch_tab(tab, cx);
                                }))
                                .child(tab.localized_label(self.backend.language().strings()))
                        })),
                ),
            )
            // Optional transient error / status toast
            .when_some(self.status_hint.clone(), |shell, hint| {
                let is_err = self.status_is_error;
                let seq = self.status_seq;
                let pill = div()
                    .relative()
                    .mx(px(12.0))
                    .mb(px(4.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .text_size(px(11.0))
                    .when(is_err, |el| {
                        el.bg(rgba(0xf8717122))
                            .text_color(rgb(tray_palette::DANGER))
                    })
                    .when(!is_err, |el| {
                        el.bg(rgba(0x22d3ee24))
                            .text_color(rgb(tray_palette::ACCENT))
                    })
                    .child(hint);

                if is_err {
                    shell.child(pill.with_animation(
                        ("tray-err-shake", seq),
                        Animation::new(motion::DURATION_ERROR_SHAKE),
                        |el, t| el.left(px(motion::error_shake_offset_px(t))),
                    ))
                } else {
                    shell.child(pill.with_animation(
                        ("tray-hint-enter", seq),
                        motion::enter_animation(motion::DURATION_PANEL),
                        |el, t| el.opacity(t),
                    ))
                }
            })
            // Active tab: fills the space left, and only its list box scrolls
            .child(body)
            // Footer matching tray.html (Start with Windows, Lightweight mode, Open main window, Quit)
            .child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .pt(px(8.0))
                    .pb(px(10.0))
                    .border_t_1()
                    .border_color(rgba(0xffffff14))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(
                                        self.backend.language().strings().settings_autostart_title,
                                    ),
                            )
                            .child(
                                Switch::new("tray-footer-autostart")
                                    .checked(self.autostart_enabled)
                                    .on_click(cx.listener(|this, checked: &bool, _w, cx| {
                                        if let Ok(actual) =
                                            this.backend.set_autostart_enabled(*checked)
                                        {
                                            this.autostart_enabled = actual;
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(tray_palette::TEXT_PRIMARY))
                                    .child(
                                        self.backend
                                            .language()
                                            .strings()
                                            .settings_lightweight_title,
                                    ),
                            )
                            .child(
                                Switch::new("tray-footer-lightweight")
                                    .checked(self.lightweight_mode)
                                    .on_click(cx.listener(|this, checked: &bool, _w, cx| {
                                        this.lightweight_mode =
                                            this.backend.set_lightweight_mode(*checked);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(2.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Button::new("tray-open-main")
                                    .ghost()
                                    .xsmall()
                                    .label(self.backend.language().strings().tray_open_hub)
                                    .on_click(cx.listener(|this, _ev, window, _cx| {
                                        let _ = this.action_tx.send(PopoverAction::OpenMainWindow);
                                        window.remove_window();
                                    })),
                            )
                            .child(
                                Button::new("tray-quit-app")
                                    .ghost()
                                    .xsmall()
                                    .label(self.backend.language().strings().tray_quit)
                                    .on_click(cx.listener(|this, _ev, window, _cx| {
                                        let _ = this.action_tx.send(PopoverAction::Quit);
                                        window.remove_window();
                                    })),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_popover_origin_clamps_bottom_right_taskbar_click_inside_work_area() {
        let (x, y) = compute_popover_origin(
            1880.0,
            1060.0,
            POPOVER_WIDTH,
            POPOVER_HEIGHT,
            0.0,
            0.0,
            1920.0,
            1040.0,
        );
        assert!(x >= SCREEN_MARGIN);
        assert!(x + POPOVER_WIDTH <= 1920.0 - SCREEN_MARGIN);
        assert!(y >= SCREEN_MARGIN);
        assert!(y + POPOVER_HEIGHT <= 1040.0 - SCREEN_MARGIN);
    }

    #[test]
    fn compute_popover_origin_handles_top_taskbar_and_secondary_monitor_offset() {
        let (x, y, opens_upward) = compute_popover_placement(
            2000.0,
            24.0,
            POPOVER_WIDTH,
            POPOVER_HEIGHT,
            1920.0,
            0.0,
            1920.0,
            1080.0,
        );
        assert!(!opens_upward);
        assert!(x >= 1920.0 + SCREEN_MARGIN);
        assert!(x + POPOVER_WIDTH <= 3840.0 - SCREEN_MARGIN);
        assert!(y >= 24.0 + CURSOR_GAP - 0.1);
        assert!(y + POPOVER_HEIGHT <= 1080.0 - SCREEN_MARGIN);

        let (_, _, bottom_upward) = compute_popover_placement(
            1880.0,
            1060.0,
            POPOVER_WIDTH,
            POPOVER_HEIGHT,
            0.0,
            0.0,
            1920.0,
            1040.0,
        );
        assert!(bottom_upward);
    }

    #[test]
    fn compute_popover_origin_handles_non_finite_cursor_and_tiny_screen() {
        let (x, y) = compute_popover_origin(
            f32::NAN,
            f32::INFINITY,
            POPOVER_WIDTH,
            POPOVER_HEIGHT,
            0.0,
            0.0,
            300.0,
            400.0,
        );
        assert!(x.is_finite());
        assert!(y.is_finite());
        assert_eq!(x, SCREEN_MARGIN);
        assert_eq!(y, SCREEN_MARGIN);
    }

    async fn open_test_popover(
        cx: &mut gpui_kit::TestAppContext,
        lang: crate::i18n::Language,
        label: &str,
    ) -> (gpui_kit::AnyWindowHandle, Entity<TrayPopoverView>) {
        let dir = std::env::temp_dir().join(format!(
            "moondrop_tray_{label}_{}_{}",
            std::process::id(),
            lang.code()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let hid = crate::hid::HidManager::new().expect("hid manager");
        let backend = Arc::new(AppBackend::new_with_data_dir(hid, Some(dir)));
        backend.set_language(lang);
        for index in 0..12 {
            let exe = format!("game-{index}.exe");
            backend
                .upsert_game_rule_with_saved(&exe, &exe, 3, None, true)
                .unwrap();
        }
        for index in [0, 3, 4] {
            backend
                .toggle_favorite(&hardware_favorite_key(index))
                .unwrap();
        }
        let (action_tx, _) = std::sync::mpsc::channel();
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_dark_theme(cx);
        });
        cx.update(|cx| {
            gpui_kit::open_window(
                gpui_kit::WindowOptions {
                    window_bounds: Some(gpui_kit::WindowBounds::Windowed(Bounds::new(
                        Default::default(),
                        gpui_kit::size(px(POPOVER_WIDTH), px(POPOVER_HEIGHT)),
                    ))),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| TrayPopoverView::new(backend, action_tx, None, false, window, cx))
                },
            )
        })
        .await
        .expect("open test popover")
    }

    #[gpui_kit::test]
    async fn every_tab_fits_the_popover(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        // (tab, section, add-game form, may the list scroll, smallest usable list height)
        let states = [
            (TrayTab::Presets, TraySection::Pinned, false, false, 200.0),
            (TrayTab::Presets, TraySection::Modes, false, false, 200.0),
            (TrayTab::Presets, TraySection::Games, false, false, 200.0),
            (TrayTab::AutoGame, TraySection::Modes, false, true, 120.0),
            (TrayTab::AutoGame, TraySection::Modes, true, true, 80.0),
            (TrayTab::Gain, TraySection::Modes, false, false, 200.0),
            (TrayTab::Icon, TraySection::Modes, false, false, 200.0),
        ];
        let mut problems = Vec::new();
        for lang in crate::i18n::Language::ALL {
            let (handle, view) = open_test_popover(cx, lang, "fit").await;
            for (tab, section, adding, may_scroll, min_height) in states {
                for hint in [None, Some(lang.msg_preset_saved("VALORANT TEC B1ackovo"))] {
                    let (overflow, height): (f32, f32) = cx
                        .update_window(handle, |_, window, cx| {
                            view.update(cx, |v, cx| {
                                v.active_tab = tab;
                                v.section = section;
                                v.adding_rule = adding;
                                v.status_hint = hint.clone();
                                v.running_exes =
                                    (0..80).map(|i| format!("program-{i}.exe")).collect();
                                cx.notify();
                            });
                            window.render_frame(cx);
                            window.render_frame(cx);
                            let list = &view.read(cx).tab_scroll_handle;
                            (list.max_offset().y.into(), list.bounds().size.height.into())
                        })
                        .unwrap();
                    let state = format!(
                        "{} {tab:?}/{section:?} adding={adding} hint={}: overflow {overflow:.0}, list {height:.0}",
                        lang.code(),
                        hint.is_some()
                    );
                    if (!may_scroll && overflow > 0.5) || height < min_height {
                        problems.push(state);
                    }
                }
            }
        }
        assert!(problems.is_empty(), "does not fit: {problems:#?}");
    }

    #[gpui_kit::test]
    async fn add_game_form_assigns_a_rule_and_clear_all_asks_first(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::test::TestWindowExt as _;
        let (handle, view) = open_test_popover(cx, crate::i18n::Language::En, "flow").await;
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |v, cx| {
                v.adding_rule = true;
                v.active_tab = TrayTab::AutoGame;
                v.running_exes = vec!["cs2.exe".into()];
                cx.notify();
            });
            window.render_frame(cx);
            window.click("tray-run-cs2.exe", cx);
            window.click("tray-eq-select", cx);
            window.render_frame(cx);
            let item = window
                .within("popup-menu")
                .find_by_label("FPS 2")
                .bounds()
                .center();
            use gpui_kit::test::TestEventExt as _;
            window.pointer_down(item, gpui_kit::MouseButton::Left, cx);
            window.pointer_up(item, gpui_kit::MouseButton::Left, cx);
            window.click("tray-add-rule", cx);

            let rule_count = |cx: &gpui_kit::App| view.read(cx).game_status.rules.len();
            let v = view.read(cx);
            let rule = v
                .game_status
                .rules
                .iter()
                .find(|r| r.exe_name == "cs2.exe")
                .expect("rule was added");
            assert_eq!(rule.preset_index, 4);
            assert!(!v.adding_rule, "returns to the rules list");
            assert_eq!(rule_count(cx), 13);

            window.render_frame(cx);
            let clear_all = window.find("tray-reset-rules").bounds();
            window.click("tray-reset-rules", cx);
            assert_eq!(rule_count(cx), 13, "asks before deleting");
            // A double-click on "Clear All" must land on Cancel.
            let cancel = window.find("tray-cancel-clear-rules").bounds();
            assert!(cancel.contains(&clear_all.center()));
            window.click("tray-cancel-clear-rules", cx);
            assert_eq!(rule_count(cx), 13);

            window.click("tray-reset-rules", cx);
            window.click("tray-confirm-clear-rules", cx);
            assert_eq!(rule_count(cx), 0);
        })
        .unwrap();
    }

    #[test]
    fn popover_state_changed_emits_and_coalesces_into_single_refresh_batch() {
        let (tx, rx) = std::sync::mpsc::channel();
        emit_state_changed(&tx);
        emit_state_changed(&tx);
        let _ = tx.send(PopoverAction::OpenMainWindow);

        let batch = collect_popover_actions(rx.try_iter());
        assert!(batch.state_changed);
        assert!(batch.open_main_window);
        assert!(!batch.quit);
    }
}
