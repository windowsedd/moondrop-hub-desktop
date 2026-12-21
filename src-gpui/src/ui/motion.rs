use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui_kit::base::animation::cubic_bezier;
use gpui_kit::{Animation, Rgba, SpringConfig};

/// Fast micro-interaction feedback (press/color emphasis).
pub const DURATION_MICRO: Duration = Duration::from_millis(150);

/// Popover open, tab content switch, and PEQ response curve morph.
pub const DURATION_POPOVER: Duration = Duration::from_millis(180);

/// In-place drawer/panel reveal, status pill entrance, and active-game badge.
pub const DURATION_PANEL: Duration = Duration::from_millis(200);

/// Subtle exit fade for transient status toasts (20–30% faster than entrance).
pub const DURATION_TOAST_EXIT: Duration = Duration::from_millis(140);

/// Exaggerated horizontal shake reserved strictly for error feedback.
pub const DURATION_ERROR_SHAKE: Duration = Duration::from_millis(360);

/// Seamless sine-wave ambient breathing cycle for live status dots.
pub const DURATION_BREATH: Duration = Duration::from_millis(2200);

/// Calm shimmer cycle for skeleton loading placeholders.
pub const DURATION_SKELETON: Duration = Duration::from_millis(1400);

/// Vertical rise distance (px) for user-initiated tab switches (never on initial load).
pub const SLIDE_TAB_PX: f32 = 6.0;

/// Vertical slide distance (px) for the tray quick-switch popover entrance.
pub const SLIDE_POPOVER_PX: f32 = 10.0;

/// Subtle drop-in distance (px) for status confirmations and expandable panels.
pub const SLIDE_PANEL_PX: f32 = 6.0;

/// Subtle micro-slide distance (px) for top summary stat card value updates.
pub const SLIDE_STAT_PX: f32 = 4.0;

/// Scroll distance (px) past which the floating Back-to-Top pill appears on long pages.
pub const BACK_TO_TOP_THRESHOLD_PX: f32 = 260.0;

/// Subtle micro-lift distance (px) for the floating Back-to-Top pill entrance.
pub const SLIDE_BACK_TO_TOP_PX: f32 = 4.0;

/// Restrained directional micro-slide distance (px) for 1Terminal floating context menus.
pub const SLIDE_CONTEXT_MENU_PX: f32 = 4.0;

/// Scroll distance (px) over which top/bottom soft edge feather masks ramp `0.0 -> 1.0`.
pub const SCROLL_EDGE_FEATHER_RAMP_PX: f32 = 28.0;

/// Floating left sidebar expanded width (px).
pub const SIDEBAR_WIDTH_PX: f32 = 204.0;

/// Horizontal gutter (px) between the floating left sidebar and main content panel.
pub const SIDEBAR_GAP_PX: f32 = 8.0;

/// Primary sidebar navigation item height (px).
pub const NAV_ITEM_HEIGHT_PX: f32 = 34.0;

/// Vertical gap (px) between consecutive primary sidebar navigation items.
pub const NAV_ITEM_GAP_PX: f32 = 2.0;

/// Vertical stride (px) between consecutive primary sidebar navigation items.
pub const NAV_ITEM_STRIDE_PX: f32 = NAV_ITEM_HEIGHT_PX + NAV_ITEM_GAP_PX;

/// Critically damped spring (ζ ≈ 1.0, bounce = 0) for collapsible sidebar & expandable drawers.
/// Interruptible: reversing mid-flight preserves velocity and turns smoothly without snapping.
pub const SPRING_SIDEBAR: SpringConfig = SpringConfig::new(340.0, 36.88, 1.0);

/// Critically damped spring (ζ ≈ 1.0, bounce = 0) for on-screen sliding indicators.
/// Interruptible: redirecting mid-flight preserves velocity without restarting.
pub const SPRING_INDICATOR: SpringConfig = SpringConfig::new(380.0, 39.0, 1.0);

/// Crisp critically damped spring (ζ ≈ 1.0, bounce = 0) for active preset card emphasis.
pub const SPRING_SNAP: SpringConfig = SpringConfig::new(450.0, 42.5, 1.0);

/// Ease-out curve `cubic-bezier(0.32, 0.72, 0, 1)` for elements entering, leaving,
/// or answering user input (covers most distance in the opening frames).
pub fn ease_out_enter(t: f32) -> f32 {
    cubic_bezier(0.32, 0.72, 0.0, 1.0)(t)
}

/// Ease-in-out curve `cubic-bezier(0.77, 0, 0.175, 1)` for elements moving or
/// resizing while staying on screen.
pub fn ease_in_out_move(t: f32) -> f32 {
    cubic_bezier(0.77, 0.0, 0.175, 1.0)(t)
}

/// Builds a oneshot GPUI `Animation` using the standard ease-out enter curve.
/// Automatically respects `App::reduce_motion` when attached via `AnimationExt::with_animation`.
pub fn enter_animation(duration: Duration) -> Animation {
    Animation::new(duration).with_easing(ease_out_enter)
}

/// Builds a phase-locked repeating `Animation` for subtle ambient indicator breathing.
/// Automatically renders statically when `App::reduce_motion` is enabled.
pub fn breath_animation() -> Animation {
    Animation::new(DURATION_BREATH).repeat_synced()
}

/// Builds a phase-locked repeating `Animation` for skeleton loading shimmer bars.
/// Automatically renders statically when `App::reduce_motion` is enabled.
pub fn skeleton_animation() -> Animation {
    Animation::new(DURATION_SKELETON).repeat_synced()
}

/// Computes a smooth staggered dark-surface shimmer color for skeleton placeholders
/// (`stagger_index` shifts the phase wave gently down a list of cards or chips).
pub fn skeleton_shimmer_bg(phase: f32, stagger_index: usize) -> Rgba {
    let shifted = (phase - (stagger_index as f32) * 0.12).rem_euclid(1.0);
    let wave = sine_breath(shifted, 0.0, 1.0);
    lerp_rgb_alpha(0x191b1f, 0xFF, 0x252830, 0xFF, wave)
}

/// Seamless sine-wave loop value between `min` and `max` over normalized phase `t ∈ [0, 1]`.
/// Starts and ends at `min` with zero turnaround seam.
pub fn sine_breath(t: f32, min: f32, max: f32) -> f32 {
    let phase = t.rem_euclid(1.0);
    let wave = 0.5 - 0.5 * (TAU * phase).cos();
    min + (max - min) * wave
}

/// Horizontal shake offset in px over `t ∈ [0, 1]` through keyframes:
/// `0, -8, 8, -5, 5, -2, 0` (reserved strictly for error states).
pub fn error_shake_offset_px(t: f32) -> f32 {
    const KEYS: [f32; 7] = [0.0, -8.0, 8.0, -5.0, 5.0, -2.0, 0.0];
    let clamped = t.clamp(0.0, 1.0);
    let scaled = clamped * (KEYS.len() - 1) as f32;
    let idx = (scaled.floor() as usize).min(KEYS.len() - 2);
    let local = scaled - idx as f32;
    KEYS[idx] + (KEYS[idx + 1] - KEYS[idx]) * local
}

/// Linearly interpolates between two `0xRRGGBB` colors and two `0..=255` alpha values
/// at progress `t ∈ [0, 1]` for smooth spring-driven borders and fills.
pub fn lerp_rgb_alpha(from_rgb: u32, from_alpha: u8, to_rgb: u32, to_alpha: u8, t: f32) -> Rgba {
    let f = t.clamp(0.0, 1.0);
    let lerp_ch = |a: u8, b: u8| -> f32 { (a as f32 + (b as f32 - a as f32) * f) / 255.0 };

    let fr = ((from_rgb >> 16) & 0xFF) as u8;
    let fg = ((from_rgb >> 8) & 0xFF) as u8;
    let fb = (from_rgb & 0xFF) as u8;

    let tr = ((to_rgb >> 16) & 0xFF) as u8;
    let tg = ((to_rgb >> 8) & 0xFF) as u8;
    let tb = (to_rgb & 0xFF) as u8;

    Rgba {
        r: lerp_ch(fr, tr),
        g: lerp_ch(fg, tg),
        b: lerp_ch(fb, tb),
        a: lerp_ch(from_alpha, to_alpha),
    }
}

/// Linearly interpolates two `f32` values at progress `t ∈ [0, 1]`.
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    if !from.is_finite() || !to.is_finite() {
        return to;
    }
    let f = t.clamp(0.0, 1.0);
    from + (to - from) * f
}

/// Vertical micro-lift (in px, negative = upward pop) for the favourite star icon over `t ∈ [0, 1]`.
/// Peaks gently at `-2.5 px` near `t = 0.35` and settles cleanly back to `0.0` at both endpoints.
pub fn star_pop_lift_px(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    let wave = (std::f32::consts::PI * clamped).sin();
    -2.5 * wave
}

/// Halo ring opacity `[0.0, 0.45]` emitted briefly around a star when pinning a favourite.
pub fn star_pop_halo_alpha(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    0.45 * (std::f32::consts::PI * clamped).sin()
}

/// Computes a clamped `(x, y)` origin for a floating readout pill anchored above a dragged
/// PEQ node, flipping below the node near the top edge and clamping horizontally inside the chart.
#[allow(clippy::too_many_arguments)]
pub fn chart_pill_origin(
    node_x: f32,
    node_y: f32,
    pill_w: f32,
    pill_h: f32,
    bounds_left: f32,
    bounds_top: f32,
    bounds_w: f32,
    bounds_h: f32,
) -> (f32, f32) {
    let margin = 6.0_f32;
    let max_x = (bounds_left + bounds_w - pill_w - margin).max(bounds_left + margin);
    let x = (node_x - pill_w * 0.5).clamp(bounds_left + margin, max_x);

    let above_y = node_y - pill_h - 14.0;
    let below_y = node_y + 14.0;
    let max_y = (bounds_top + bounds_h - pill_h - margin).max(bounds_top + margin);
    let y = if above_y >= bounds_top + margin {
        above_y.clamp(bounds_top + margin, max_y)
    } else {
        below_y.clamp(bounds_top + margin, max_y)
    };
    (x, y)
}

/// Linearly interpolates two equal-length dB response curves at progress `t ∈ [0, 1]`.
pub fn lerp_curve_db(from: &[f32], to: &[f32], t: f32) -> Vec<f32> {
    if from.len() != to.len() || t >= 1.0 {
        return to.to_vec();
    }
    let f = t.clamp(0.0, 1.0);
    from.iter()
        .zip(to.iter())
        .map(|(&a, &b)| a + (b - a) * f)
        .collect()
}

/// Linearly interpolates an array of parametric EQ band gains in lockstep with curve morphing.
/// Non-finite inputs fall back safely to the target value; `t` is clamped to `[0.0, 1.0]`.
pub fn lerp_fader_gains<const N: usize>(from: &[f32; N], to: &[f32; N], t: f32) -> [f32; N] {
    let f = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut out = *to;
    for i in 0..N {
        out[i] = lerp_f32(from[i], to[i], f);
    }
    out
}

/// Returns `1.0` immediately when `reduce_motion` is enabled or `t` is non-finite,
/// otherwise returns `t.clamp(0.0, 1.0)`.
pub fn effective_motion_progress(t: f32, reduce_motion: bool) -> f32 {
    if reduce_motion || !t.is_finite() {
        1.0
    } else {
        t.clamp(0.0, 1.0)
    }
}

/// Smoothstep helper `3u² - 2u³` for `u ∈ [0, 1]`.
fn smoothstep(u: f32) -> f32 {
    let x = u.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Computes `(width_px, margin_right_px, content_opacity)` for the collapsible floating sidebar
/// given spring progress `progress ∈ [0.0, 1.0]` (`0.0` = collapsed, `1.0` = expanded).
///
/// Uses a split opacity ramp (`[0.45, 1.0] -> [0.0, 1.0]`) so inner labels fade out swiftly
/// during the first half of collapse and fade back in cleanly during the second half of expand,
/// preventing inner text from ever visibly squishing.
pub fn sidebar_layout_metrics(progress: f32) -> (f32, f32, f32) {
    let p = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if p <= 0.002 {
        return (0.0, 0.0, 0.0);
    }
    let width_px = SIDEBAR_WIDTH_PX * p;
    let margin_right_px = SIDEBAR_GAP_PX * p;
    let opacity_raw = ((p - 0.45) / 0.55).clamp(0.0, 1.0);
    let content_opacity = smoothstep(opacity_raw);
    (width_px, margin_right_px, content_opacity)
}

/// Returns the vertical offset (px) for the interruptible sliding primary nav indicator.
pub fn nav_indicator_top_px(index: usize) -> f32 {
    (index as f32) * NAV_ITEM_STRIDE_PX
}

/// Concentric geometry specification for equal-width sliding segmented controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentedGeometry {
    pub track_width_px: f32,
    pub track_height_px: f32,
    pub slot_width_px: f32,
    pub capsule_height_px: f32,
    pub pad_px: f32,
    pub outer_radius_px: f32,
    pub inner_radius_px: f32,
}

impl SegmentedGeometry {
    /// Builds concentric track + capsule metrics for `count` equal-width slots.
    pub fn new(count: usize, slot_width_px: f32, compact: bool) -> Self {
        let safe_count = count.max(1);
        let safe_slot = if slot_width_px.is_finite() {
            slot_width_px.max(24.0)
        } else {
            64.0
        };
        let (pad_px, track_height_px, outer_radius_px) = if compact {
            (2.0_f32, 26.0_f32, 7.0_f32)
        } else {
            (2.5_f32, 30.0_f32, 8.0_f32)
        };
        let inner_radius_px = (outer_radius_px - pad_px).max(2.0);
        let capsule_height_px = (track_height_px - pad_px * 2.0).max(16.0);
        let track_width_px = (safe_count as f32) * safe_slot + pad_px * 2.0;
        Self {
            track_width_px,
            track_height_px,
            slot_width_px: safe_slot,
            capsule_height_px,
            pad_px,
            outer_radius_px,
            inner_radius_px,
        }
    }

    /// Computes the sliding capsule's `left` offset (px) for `selected_index`.
    pub fn capsule_left_px(&self, selected_index: usize, count: usize) -> f32 {
        segmented_capsule_offset_px(selected_index, count, self.slot_width_px, self.pad_px)
    }
}

/// Computes the horizontal `left` offset (px) for a sliding segmented capsule with equal-width slots.
pub fn segmented_capsule_offset_px(
    selected_index: usize,
    count: usize,
    slot_width_px: f32,
    pad_px: f32,
) -> f32 {
    let safe_pad = if pad_px.is_finite() && pad_px >= 0.0 {
        pad_px
    } else {
        0.0
    };
    let safe_slot = if slot_width_px.is_finite() && slot_width_px > 0.0 {
        slot_width_px
    } else {
        0.0
    };
    if count == 0 {
        return safe_pad;
    }
    let idx = selected_index.min(count - 1);
    safe_pad + (idx as f32) * safe_slot
}

/// Computes `(max_height_px, margin_top_px, content_opacity)` for an interruptible
/// spring-driven expandable drawer (such as the Running `.exe` picker in Auto Game Mode).
pub fn expander_metrics(
    progress: f32,
    max_height_px: f32,
    max_margin_top_px: f32,
) -> (f32, f32, f32) {
    let p = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let safe_h = if max_height_px.is_finite() && max_height_px > 0.0 {
        max_height_px
    } else {
        0.0
    };
    let safe_mt = if max_margin_top_px.is_finite() && max_margin_top_px > 0.0 {
        max_margin_top_px
    } else {
        0.0
    };
    if p <= 0.002 {
        return (0.0, 0.0, 0.0);
    }
    let opacity_raw = ((p - 0.30) / 0.70).clamp(0.0, 1.0);
    (safe_h * p, safe_mt * p, smoothstep(opacity_raw))
}

/// Computes the vertical entrance slide offset (px) for the tray popover relative to its taskbar edge.
/// When `opens_upward` is `true` (bottom taskbar), slides up from `+SLIDE_POPOVER_PX -> 0.0`.
/// When `opens_upward` is `false` (top taskbar), slides down from `-SLIDE_POPOVER_PX -> 0.0`.
pub fn popover_entrance_offset_px(t: f32, opens_upward: bool) -> f32 {
    let progress = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let sign = if opens_upward { 1.0 } else { -1.0 };
    sign * SLIDE_POPOVER_PX * (1.0 - progress)
}

/// Computes the vertical entrance micro-slide offset (px) for a 1Terminal floating context menu:
/// - Opening downward (`opens_upward == false`): slides `+4px -> 0`
/// - Flipped upward (`opens_upward == true`): slides `-4px -> 0`
pub fn context_menu_entrance_offset_px(t: f32, opens_upward: bool) -> f32 {
    let progress = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let sign = if opens_upward { -1.0 } else { 1.0 };
    sign * SLIDE_CONTEXT_MENU_PX * (1.0 - progress)
}

/// Computes the subtle vertical rise (px) for summary stat card value updates (`4px -> 0px`).
pub fn stat_value_slide_px(t: f32) -> f32 {
    let progress = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    SLIDE_STAT_PX * (1.0 - progress)
}

/// Builds a subtle staggered ease-out entrance `Animation` for list cards (e.g. Community EQ).
/// Delays each item by `step_ms * min(index, max_stagger)` within a single bounded animation.
pub fn staggered_enter_animation(
    duration: Duration,
    index: usize,
    step_ms: u64,
    max_stagger: usize,
) -> Animation {
    let delay_ms = (index.min(max_stagger) as u64) * step_ms;
    let total_ms = (duration.as_millis() as u64 + delay_ms).max(1);
    let delay_frac = delay_ms as f32 / total_ms as f32;
    let active_frac = (1.0 - delay_frac).max(0.01);

    Animation::new(Duration::from_millis(total_ms)).with_easing(move |t| {
        if t <= delay_frac {
            0.0
        } else {
            let local = ((t - delay_frac) / active_frac).clamp(0.0, 1.0);
            ease_out_enter(local)
        }
    })
}

/// Maps a GPUI vertical scroll offset (`<= 0.0`) into a smooth `0.0..=1.0` header shadow alpha
/// over the first 24px of scroll so sticky headers gain subtle depth as content glides beneath.
pub fn scroll_header_shadow_alpha(scroll_offset_y: f32) -> f32 {
    if !scroll_offset_y.is_finite() {
        return 0.0;
    }
    ((-scroll_offset_y) / 24.0).clamp(0.0, 1.0)
}

/// Computes `(top_alpha, bottom_alpha)` in `0.0..=1.0` for soft top/bottom edge feather masks
/// on a vertical scrollable container (`offset_y ∈ [-max_y, 0.0]`, `max_y >= 0.0`).
///
/// - `top_alpha` ramps `0.0 -> 1.0` over the first `28px` scrolled away from top.
/// - `bottom_alpha` ramps `0.0 -> 1.0` based on remaining scrollable distance below `(max_y + offset_y) / 28.0`.
/// - Returns `(0.0, 0.0)` for non-scrollable (`max_y <= 0.5`) or non-finite inputs.
pub fn scroll_edge_shadow_alphas(offset_y: f32, max_y: f32) -> (f32, f32) {
    if !offset_y.is_finite() || !max_y.is_finite() || max_y <= 0.5 {
        return (0.0, 0.0);
    }
    let clamped_offset = offset_y.clamp(-max_y, 0.0);
    let top_alpha = ((-clamped_offset) / SCROLL_EDGE_FEATHER_RAMP_PX).clamp(0.0, 1.0);
    let bottom_alpha = ((max_y + clamped_offset) / SCROLL_EDGE_FEATHER_RAMP_PX).clamp(0.0, 1.0);
    (top_alpha, bottom_alpha)
}

/// Returns `true` when the floating Back-to-Top pill should be visible (`-offset_y > 260px`
/// on a genuinely scrollable page).
pub fn should_show_back_to_top(offset_y: f32, max_y: f32) -> bool {
    offset_y.is_finite()
        && max_y.is_finite()
        && max_y > 0.5
        && (-offset_y) > BACK_TO_TOP_THRESHOLD_PX
}

/// Critically-damped exponential smooth-scroll controller for discrete Windows mouse-wheel ticks
/// and programmatic glides (`scroll_to`).
///
/// GPUI scroll offsets are `<= 0.0` (top = `0.0`, bottom = `-max_y`). Consecutive same-direction
/// wheel ticks arriving within `150ms` smoothly ramp a bounded momentum boost (`1.0x -> 1.65x`),
/// resetting immediately on direction reversal, a pause > `180ms`, `scroll_to`, `reset`, or
/// manual scrollbar drag.
#[derive(Debug, Clone)]
pub struct SmoothScrollState {
    pub target_y: f32,
    pub last_driven_y: f32,
    pub animating: bool,
    pub last_tick: Option<Instant>,
    pub last_wheel_at: Option<Instant>,
    pub last_wheel_dir: i8,
    pub momentum_streak: u8,
}

impl Default for SmoothScrollState {
    fn default() -> Self {
        Self {
            target_y: 0.0,
            last_driven_y: 0.0,
            animating: false,
            last_tick: None,
            last_wheel_at: None,
            last_wheel_dir: 0,
            momentum_streak: 0,
        }
    }
}

impl SmoothScrollState {
    /// Exponential damping rate (per second). `10.5` reaches ~95% in ~285ms with zero bounce,
    /// giving every discrete mouse-wheel notch a palpable, silky smooth deceleration.
    const DAMPING_RATE: f32 = 10.5;
    /// Snap-to-target epsilon (px) so animations stop cleanly without endless sub-pixel redraws.
    const SETTLE_EPSILON_PX: f32 = 0.4;
    /// Consecutive same-direction wheel ticks within this window ramp momentum smoothly.
    const WHEEL_STREAK_WINDOW: Duration = Duration::from_millis(150);
    /// Pauses longer than this reset momentum streak back to `1.0x`.
    const WHEEL_RESET_PAUSE: Duration = Duration::from_millis(180);
    /// Maximum streak count (`5 * 0.13 = +0.65` -> `1.65x` cap).
    const MAX_MOMENTUM_STREAK: u8 = 5;
    /// Per-streak boost increment.
    const MOMENTUM_STEP: f32 = 0.13;
    /// Hard upper cap on extra momentum boost (`1.0 + 0.65 = 1.65x`).
    const MAX_MOMENTUM_BOOST: f32 = 0.65;

    /// Resets scroll state cleanly (e.g. when switching tabs or on reduced-motion jump).
    pub fn reset(&mut self) {
        self.target_y = 0.0;
        self.last_driven_y = 0.0;
        self.animating = false;
        self.last_tick = None;
        self.last_wheel_at = None;
        self.last_wheel_dir = 0;
        self.momentum_streak = 0;
    }

    /// Clears only the wheel momentum tracking fields without stopping an active glide.
    fn clear_wheel_momentum(&mut self) {
        self.last_wheel_at = None;
        self.last_wheel_dir = 0;
        self.momentum_streak = 0;
    }

    /// Current bounded momentum multiplier in `1.0..=1.65` for continuous wheel ticks.
    pub fn momentum_multiplier(&self) -> f32 {
        1.0 + (self.momentum_streak as f32 * Self::MOMENTUM_STEP).min(Self::MAX_MOMENTUM_BOOST)
    }

    /// Accumulates a wheel delta (in px; negative scrolls down, positive scrolls up)
    /// against the current scroll offset `current_y ∈ [-max_y, 0.0]` using `Instant::now()`.
    /// Returns `true` if a new frame loop should be scheduled.
    pub fn push_wheel_delta(&mut self, current_y: f32, max_y: f32, delta_px: f32) -> bool {
        self.push_wheel_delta_at(current_y, max_y, delta_px, Instant::now())
    }

    /// Deterministic version of `push_wheel_delta` accepting an explicit timestamp `now`
    /// for repeatable unit testing without sleeps.
    pub fn push_wheel_delta_at(
        &mut self,
        current_y: f32,
        max_y: f32,
        delta_px: f32,
        now: Instant,
    ) -> bool {
        if !current_y.is_finite() || !max_y.is_finite() || !delta_px.is_finite() {
            return false;
        }
        let clamped_max = max_y.max(0.0);
        if clamped_max <= 0.5 || delta_px.abs() < 0.01 {
            return false;
        }

        let dir: i8 = if delta_px < 0.0 { -1 } else { 1 };
        let clamped_current = current_y.clamp(-clamped_max, 0.0);

        // If idle or the user manually dragged the scrollbar thumb, sync target to actual offset.
        let manual_drag = self.animating && (current_y - self.last_driven_y).abs() > 2.5;
        if !self.animating || manual_drag {
            self.target_y = clamped_current;
            self.last_driven_y = clamped_current;
            if manual_drag {
                self.momentum_streak = 0;
            }
        }

        let reversed_dir = self.last_wheel_dir != 0 && self.last_wheel_dir != dir;
        let opposite_to_glide =
            self.animating && ((self.target_y - clamped_current) * delta_px < -1.0);
        if reversed_dir || opposite_to_glide {
            // Reversing mid-glide immediately clears streak and turns around from current_y.
            self.momentum_streak = 0;
            self.target_y = clamped_current;
            self.last_driven_y = clamped_current;
        } else if let Some(prev_at) = self.last_wheel_at {
            let elapsed = now.saturating_duration_since(prev_at);
            if elapsed > Self::WHEEL_RESET_PAUSE {
                self.momentum_streak = 0;
            } else if elapsed <= Self::WHEEL_STREAK_WINDOW && self.last_wheel_dir == dir {
                self.momentum_streak = self
                    .momentum_streak
                    .saturating_add(1)
                    .min(Self::MAX_MOMENTUM_STREAK);
            }
        } else {
            self.momentum_streak = 0;
        }

        self.last_wheel_at = Some(now);
        self.last_wheel_dir = dir;

        let boosted_delta = delta_px * self.momentum_multiplier();
        let next_target = (self.target_y + boosted_delta).clamp(-clamped_max, 0.0);
        if (next_target - clamped_current).abs() < Self::SETTLE_EPSILON_PX {
            self.target_y = next_target;
            if self.animating {
                self.animating = false;
                self.last_tick = None;
            }
            return false;
        }

        self.target_y = next_target;
        let was_animating = self.animating;
        if !was_animating {
            self.last_tick = Some(now);
        }
        self.animating = true;
        !was_animating
    }

    /// Starts (or retargets) a smooth critically-damped programmatic glide from `current_y`
    /// to clamped `target_y` (e.g. `0.0` for Back-to-Top), clearing any active wheel momentum.
    /// Returns `true` if a new frame loop should be scheduled.
    pub fn scroll_to(&mut self, current_y: f32, max_y: f32, target_y: f32) -> bool {
        self.clear_wheel_momentum();
        if !current_y.is_finite() || !max_y.is_finite() || !target_y.is_finite() {
            return false;
        }
        let clamped_max = max_y.max(0.0);
        let clamped_current = current_y.clamp(-clamped_max, 0.0);
        let clamped_target = target_y.clamp(-clamped_max, 0.0);

        if (clamped_target - clamped_current).abs() <= Self::SETTLE_EPSILON_PX {
            self.target_y = clamped_target;
            self.last_driven_y = clamped_current;
            self.animating = false;
            self.last_tick = None;
            return false;
        }

        self.target_y = clamped_target;
        self.last_driven_y = clamped_current;
        let was_animating = self.animating;
        if !was_animating {
            self.last_tick = Some(Instant::now());
        }
        self.animating = true;
        !was_animating
    }

    /// Advances one frame by `dt_secs` and returns `Some(next_y)` while still gliding,
    /// or `None` once settled (or if interrupted by a manual scrollbar drag).
    pub fn step(&mut self, current_y: f32, max_y: f32, dt_secs: f32) -> Option<f32> {
        if !self.animating {
            return None;
        }
        let clamped_max = max_y.max(0.0);
        self.target_y = self.target_y.clamp(-clamped_max, 0.0);

        // Detect external scroll (e.g. user grabbed the scrollbar thumb) and stop fighting it.
        if (current_y - self.last_driven_y).abs() > 3.0 {
            self.target_y = current_y.clamp(-clamped_max, 0.0);
            self.last_driven_y = current_y;
            self.animating = false;
            self.last_tick = None;
            self.clear_wheel_momentum();
            return None;
        }

        let diff = self.target_y - current_y;
        if diff.abs() <= Self::SETTLE_EPSILON_PX {
            self.last_driven_y = self.target_y;
            self.animating = false;
            self.last_tick = None;
            return Some(self.target_y);
        }

        let dt = dt_secs.clamp(0.001, 0.05);
        let factor = 1.0 - (-Self::DAMPING_RATE * dt).exp();
        let next_y = (current_y + diff * factor).clamp(-clamped_max, 0.0);
        self.last_driven_y = next_y;
        Some(next_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_curves_hit_exact_endpoints_and_are_monotonic() {
        assert_eq!(ease_out_enter(0.0), 0.0);
        assert_eq!(ease_out_enter(1.0), 1.0);
        // Fast opening response (ease-out covers >50% of distance by t=0.25)
        assert!(ease_out_enter(0.25) > 0.5);

        assert_eq!(ease_in_out_move(0.0), 0.0);
        assert_eq!(ease_in_out_move(1.0), 1.0);
        // Slow start, strong mid acceleration, slow brake at end
        assert!(ease_in_out_move(0.1) < 0.05);
        assert!(ease_in_out_move(0.9) > 0.95);

        let mut prev_out = 0.0;
        let mut prev_io = 0.0;
        for step in 0..=50 {
            let t = step as f32 / 50.0;
            let o = ease_out_enter(t);
            let io = ease_in_out_move(t);
            assert!(o >= prev_out - 1e-4);
            assert!(io >= prev_io - 1e-4);
            prev_out = o;
            prev_io = io;
        }
    }

    #[test]
    fn product_ui_springs_are_critically_damped_with_no_bounce() {
        let (_, z_side) = SPRING_SIDEBAR.canonical();
        let (_, z_ind) = SPRING_INDICATOR.canonical();
        let (_, z_snap) = SPRING_SNAP.canonical();
        assert!(
            (0.95..=1.05).contains(&z_side),
            "SPRING_SIDEBAR damping ratio {z_side} should be ~1.0"
        );
        assert!(
            (0.95..=1.05).contains(&z_ind),
            "SPRING_INDICATOR damping ratio {z_ind} should be ~1.0"
        );
        assert!(
            (0.95..=1.05).contains(&z_snap),
            "SPRING_SNAP damping ratio {z_snap} should be ~1.0"
        );
    }

    #[test]
    fn sidebar_layout_metrics_split_opacity_curve_and_clamp_safely() {
        assert_eq!(sidebar_layout_metrics(0.0), (0.0, 0.0, 0.0));
        assert_eq!(sidebar_layout_metrics(-1.0), (0.0, 0.0, 0.0));
        assert_eq!(sidebar_layout_metrics(f32::NAN), (0.0, 0.0, 0.0));

        let (w_full, mr_full, op_full) = sidebar_layout_metrics(1.0);
        assert!((w_full - SIDEBAR_WIDTH_PX).abs() < 1e-4);
        assert!((mr_full - SIDEBAR_GAP_PX).abs() < 1e-4);
        assert!((op_full - 1.0).abs() < 1e-4);

        // During early collapse / late expand (progress <= 0.45), content stays fully hidden
        // so inner text never squishes while width shrinks.
        let (w_early, mr_early, op_early) = sidebar_layout_metrics(0.40);
        assert!(w_early > 75.0 && w_early < 85.0);
        assert!(mr_early > 3.0 && mr_early < 3.5);
        assert_eq!(op_early, 0.0);

        // Second half ramps opacity smoothly from 0 -> 1.
        let (_, _, op_mid) = sidebar_layout_metrics(0.725);
        assert!((op_mid - 0.5).abs() < 0.02);
    }

    #[test]
    fn nav_indicator_top_uses_exact_row_stride() {
        assert_eq!(nav_indicator_top_px(0), 0.0);
        assert_eq!(nav_indicator_top_px(1), 36.0);
        assert_eq!(nav_indicator_top_px(2), 72.0);
        assert_eq!(nav_indicator_top_px(3), 108.0);
    }

    #[test]
    fn segmented_geometry_and_capsule_offset_are_concentric_and_clamped() {
        let std_geo = SegmentedGeometry::new(4, 74.0, false);
        assert!(
            (std_geo.inner_radius_px - (std_geo.outer_radius_px - std_geo.pad_px)).abs() < 1e-4
        );
        assert!((std_geo.track_width_px - (4.0 * 74.0 + 5.0)).abs() < 1e-4);
        assert!((std_geo.capsule_left_px(0, 4) - 2.5).abs() < 1e-4);
        assert!((std_geo.capsule_left_px(1, 4) - 76.5).abs() < 1e-4);
        assert!((std_geo.capsule_left_px(3, 4) - 224.5).abs() < 1e-4);
        // Out-of-bounds index clamps to last slot
        assert!((std_geo.capsule_left_px(99, 4) - 224.5).abs() < 1e-4);

        let compact_geo = SegmentedGeometry::new(2, 78.0, true);
        assert!(
            (compact_geo.inner_radius_px - (compact_geo.outer_radius_px - compact_geo.pad_px))
                .abs()
                < 1e-4
        );
        assert!((compact_geo.capsule_left_px(1, 2) - 80.0).abs() < 1e-4);

        // Non-finite and zero-count safety
        assert_eq!(segmented_capsule_offset_px(2, 0, 60.0, 2.5), 2.5);
        assert_eq!(segmented_capsule_offset_px(1, 3, f32::NAN, -5.0), 0.0);
    }

    #[test]
    fn lerp_fader_gains_interpolates_all_eight_bands_and_handles_nan() {
        let from = [-6.0, -3.0, 0.0, 2.0, 4.0, -2.0, 6.0, 0.0];
        let to = [0.0, 3.0, 4.0, -2.0, 0.0, 2.0, -6.0, 1.0];
        assert_eq!(lerp_fader_gains(&from, &to, 0.0), from);
        assert_eq!(lerp_fader_gains(&from, &to, 1.0), to);
        assert_eq!(
            lerp_fader_gains(&from, &to, 0.5),
            [-3.0, 0.0, 2.0, 0.0, 2.0, 0.0, 0.0, 0.5]
        );
        assert_eq!(lerp_fader_gains(&from, &to, f32::NAN), to);
    }

    #[test]
    fn expander_metrics_and_popover_entrance_handle_reduce_motion_and_edges() {
        assert_eq!(expander_metrics(0.0, 200.0, 4.0), (0.0, 0.0, 0.0));
        assert_eq!(expander_metrics(f32::NAN, 200.0, 4.0), (0.0, 0.0, 0.0));
        let (h, mt, op) = expander_metrics(1.0, 200.0, 4.0);
        assert!((h - 200.0).abs() < 1e-4);
        assert!((mt - 4.0).abs() < 1e-4);
        assert!((op - 1.0).abs() < 1e-4);
        let (_, _, op_low) = expander_metrics(0.25, 200.0, 4.0);
        assert_eq!(op_low, 0.0);

        assert!((popover_entrance_offset_px(0.0, true) - SLIDE_POPOVER_PX).abs() < 1e-4);
        assert!((popover_entrance_offset_px(0.0, false) - (-SLIDE_POPOVER_PX)).abs() < 1e-4);
        assert_eq!(popover_entrance_offset_px(1.0, true), 0.0);
        assert_eq!(popover_entrance_offset_px(1.0, false), 0.0);
        assert_eq!(popover_entrance_offset_px(f32::NAN, true), 0.0);

        assert!((context_menu_entrance_offset_px(0.0, false) - SLIDE_CONTEXT_MENU_PX).abs() < 1e-4);
        assert!(
            (context_menu_entrance_offset_px(0.0, true) - (-SLIDE_CONTEXT_MENU_PX)).abs() < 1e-4
        );
        assert_eq!(context_menu_entrance_offset_px(1.0, false), 0.0);
        assert_eq!(context_menu_entrance_offset_px(1.0, true), 0.0);
        assert_eq!(context_menu_entrance_offset_px(f32::NAN, false), 0.0);

        assert!((stat_value_slide_px(0.0) - SLIDE_STAT_PX).abs() < 1e-4);
        assert_eq!(stat_value_slide_px(1.0), 0.0);
        assert_eq!(effective_motion_progress(0.25, true), 1.0);
        assert!((effective_motion_progress(0.25, false) - 0.25).abs() < 1e-5);
        assert_eq!(effective_motion_progress(f32::NAN, false), 1.0);
    }

    #[test]
    fn error_shake_returns_to_zero_and_hits_peak_keyframes() {
        assert_eq!(error_shake_offset_px(0.0), 0.0);
        assert_eq!(error_shake_offset_px(1.0), 0.0);
        assert!((error_shake_offset_px(1.0 / 6.0) - (-8.0)).abs() < 1e-4);
        assert!((error_shake_offset_px(2.0 / 6.0) - 8.0).abs() < 1e-4);
        assert!((error_shake_offset_px(5.0 / 6.0) - (-2.0)).abs() < 1e-4);
    }

    #[test]
    fn sine_breath_wraps_seamlessly_within_bounds() {
        let start = sine_breath(0.0, 0.45, 1.0);
        let peak = sine_breath(0.5, 0.45, 1.0);
        let end = sine_breath(1.0, 0.45, 1.0);
        assert!((start - 0.45).abs() < 1e-5);
        assert!((peak - 1.0).abs() < 1e-5);
        assert!((end - start).abs() < 1e-5);
    }

    #[test]
    fn lerp_curve_db_interpolates_midpoint_and_handles_mismatched_lengths() {
        let mid = lerp_curve_db(&[0.0, -6.0], &[4.0, 6.0], 0.5);
        assert_eq!(mid, vec![2.0, 0.0]);
        assert_eq!(lerp_curve_db(&[0.0], &[1.0, 2.0], 0.5), vec![1.0, 2.0]);
    }

    #[test]
    fn skeleton_shimmer_bg_cycles_smoothly_with_stagger() {
        let base = skeleton_shimmer_bg(0.0, 0);
        let peak = skeleton_shimmer_bg(0.5, 0);
        let staggered = skeleton_shimmer_bg(0.5, 2);
        assert!(peak.r > base.r && peak.g > base.g && peak.b > base.b);
        assert!((peak.a - 1.0).abs() < 1e-5);
        assert!(staggered.b < peak.b);
    }

    #[test]
    fn smooth_scroll_glides_toward_clamped_target_and_yields_to_manual_drag() {
        let mut sc = SmoothScrollState::default();
        assert!(sc.push_wheel_delta(0.0, 600.0, -180.0));
        assert_eq!(sc.target_y, -180.0);

        let mut y = 0.0;
        let mut steps = 0;
        let mut y_at_frame_3 = None;
        while let Some(next_y) = sc.step(y, 600.0, 1.0 / 60.0) {
            assert!(next_y <= y && next_y >= -180.0);
            y = next_y;
            steps += 1;
            if steps == 3 {
                y_at_frame_3 = Some(y);
            }
            if !sc.animating {
                break;
            }
            assert!(steps < 120, "smooth scroll should settle cleanly");
        }
        // At DAMPING_RATE = 10.5 (~285ms to 95%), frame 3 (~50ms) should be smoothly mid-glide
        // (~41% of distance) rather than snapped, and settle cleanly without overshoot.
        let frame_3 = y_at_frame_3.expect("glide should span multiple frames");
        assert!(
            frame_3 < -55.0 && frame_3 > -100.0,
            "frame 3 offset {frame_3} should sit smoothly mid-glide for DAMPING_RATE = 10.5"
        );
        assert!(steps >= 20, "glide should span enough frames to feel silky");
        assert!((y - (-180.0)).abs() < 0.5);
        assert!(!sc.animating);

        // Manual scrollbar drag interrupts active animation cleanly
        sc.push_wheel_delta(-180.0, 600.0, -200.0);
        assert_eq!(sc.step(-50.0, 600.0, 1.0 / 60.0), None);
        assert!(!sc.animating);
    }

    #[test]
    fn scroll_header_shadow_alpha_clamps_smoothly() {
        assert_eq!(scroll_header_shadow_alpha(0.0), 0.0);
        assert!((scroll_header_shadow_alpha(-12.0) - 0.5).abs() < 1e-5);
        assert_eq!(scroll_header_shadow_alpha(-80.0), 1.0);
        assert_eq!(scroll_header_shadow_alpha(f32::NAN), 0.0);
    }

    #[test]
    fn smooth_scroll_wheel_momentum_ramps_caps_and_resets_on_reversal_or_pause() {
        let mut sc = SmoothScrollState::default();
        let t0 = Instant::now();

        // First tick starts at 1.0x
        assert!(sc.push_wheel_delta_at(0.0, 2000.0, -100.0, t0));
        assert_eq!(sc.momentum_streak, 0);
        assert!((sc.momentum_multiplier() - 1.0).abs() < 1e-5);
        assert!((sc.target_y - (-100.0)).abs() < 1e-4);

        // Rapid same-direction ticks (<150ms apart) ramp up smoothly and cap at 1.65x
        let mut prev_mult = sc.momentum_multiplier();
        for i in 1..=8u64 {
            let ti = t0 + Duration::from_millis(i * 45);
            assert!(!sc.push_wheel_delta_at(0.0, 2000.0, -100.0, ti));
            let mult = sc.momentum_multiplier();
            assert!(mult >= prev_mult - 1e-5);
            assert!(mult <= 1.65 + 1e-5);
            prev_mult = mult;
        }
        assert_eq!(sc.momentum_streak, 5);
        assert!((sc.momentum_multiplier() - 1.65).abs() < 1e-5);

        // Direction reversal immediately resets streak to 0 (1.0x) and turns around from current_y
        let t_rev = t0 + Duration::from_millis(8 * 45 + 40);
        sc.last_driven_y = -400.0;
        sc.push_wheel_delta_at(-400.0, 2000.0, 100.0, t_rev);
        assert_eq!(sc.momentum_streak, 0);
        assert!((sc.momentum_multiplier() - 1.0).abs() < 1e-5);
        assert!((sc.target_y - (-300.0)).abs() < 1e-4);

        // Ramp streak again, then pause > 180ms -> resets streak cleanly to 0 (1.0x)
        let t_ramp1 = t_rev + Duration::from_millis(50);
        sc.push_wheel_delta_at(-400.0, 2000.0, 50.0, t_ramp1);
        assert_eq!(sc.momentum_streak, 1);

        let t_paused = t_ramp1 + Duration::from_millis(220);
        sc.push_wheel_delta_at(-400.0, 2000.0, 50.0, t_paused);
        assert_eq!(sc.momentum_streak, 0);
        assert!((sc.momentum_multiplier() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn smooth_scroll_to_glides_cleanly_to_top_and_yields_to_manual_drag() {
        let mut sc = SmoothScrollState::default();
        let t0 = Instant::now();
        // Prime a wheel momentum streak first; scroll_to must clear it
        sc.push_wheel_delta_at(-300.0, 1000.0, -80.0, t0);
        sc.push_wheel_delta_at(-300.0, 1000.0, -80.0, t0 + Duration::from_millis(40));
        assert!(sc.momentum_streak > 0);

        // Programmatic glide from -500.0 back to 0.0
        sc.reset();
        assert!(sc.scroll_to(-500.0, 1000.0, 0.0));
        assert_eq!(sc.momentum_streak, 0);
        assert_eq!(sc.target_y, 0.0);

        let mut y = -500.0;
        let mut steps = 0;
        while let Some(next_y) = sc.step(y, 1000.0, 1.0 / 60.0) {
            assert!(next_y >= y && next_y <= 0.0, "no overshoot past y=0");
            y = next_y;
            steps += 1;
            if !sc.animating {
                break;
            }
            assert!(steps < 120, "scroll_to(0.0) should settle smoothly");
        }
        assert!(y.abs() < 0.5);
        assert!(!sc.animating);

        // Already at target -> no animation needed
        assert!(!sc.scroll_to(0.0, 1000.0, 0.0));

        // Manual scrollbar drag interrupts programmatic scroll_to cleanly
        assert!(sc.scroll_to(-500.0, 1000.0, 0.0));
        let first = sc.step(-500.0, 1000.0, 1.0 / 60.0).unwrap();
        assert!(first > -500.0);
        // Simulate user grabbing thumb and pulling it to -650.0
        assert_eq!(sc.step(-650.0, 1000.0, 1.0 / 60.0), None);
        assert!(!sc.animating);
    }

    #[test]
    fn scroll_edge_shadow_alphas_handles_top_middle_bottom_non_scrollable_and_nan() {
        // At top of scrollable container: top=0, bottom=1
        assert_eq!(scroll_edge_shadow_alphas(0.0, 500.0), (0.0, 1.0));

        // Mid-ramp near top (-14px of 28px ramp): top=0.5, bottom=1.0
        let (top_near, bot_near) = scroll_edge_shadow_alphas(-14.0, 500.0);
        assert!((top_near - 0.5).abs() < 1e-5);
        assert!((bot_near - 1.0).abs() < 1e-5);

        // Middle of container: both 1.0
        assert_eq!(scroll_edge_shadow_alphas(-250.0, 500.0), (1.0, 1.0));

        // Near bottom (-486px of 500px -> 14px remaining): top=1.0, bottom=0.5
        let (top_end, bot_end) = scroll_edge_shadow_alphas(-486.0, 500.0);
        assert!((top_end - 1.0).abs() < 1e-5);
        assert!((bot_end - 0.5).abs() < 1e-5);

        // At bottom: top=1.0, bottom=0.0
        assert_eq!(scroll_edge_shadow_alphas(-500.0, 500.0), (1.0, 0.0));

        // Non-scrollable and NaN/non-finite inputs -> (0.0, 0.0)
        assert_eq!(scroll_edge_shadow_alphas(0.0, 0.0), (0.0, 0.0));
        assert_eq!(scroll_edge_shadow_alphas(0.0, 0.4), (0.0, 0.0));
        assert_eq!(scroll_edge_shadow_alphas(f32::NAN, 500.0), (0.0, 0.0));
        assert_eq!(scroll_edge_shadow_alphas(-100.0, f32::NAN), (0.0, 0.0));
        assert_eq!(scroll_edge_shadow_alphas(f32::INFINITY, 500.0), (0.0, 0.0));

        // Back-to-Top threshold checks
        assert!(!should_show_back_to_top(0.0, 600.0));
        assert!(!should_show_back_to_top(-260.0, 600.0));
        assert!(should_show_back_to_top(-261.0, 600.0));
        assert!(!should_show_back_to_top(-300.0, 0.0));
        assert!(!should_show_back_to_top(f32::NAN, 600.0));
    }

    #[test]
    fn star_pop_and_gain_lerp_settle_cleanly_at_endpoints() {
        assert!((lerp_f32(-6.0, 0.0, 0.0) - (-6.0)).abs() < 1e-5);
        assert!((lerp_f32(-6.0, 0.0, 0.5) - (-3.0)).abs() < 1e-5);
        assert!((lerp_f32(-6.0, 0.0, 1.0) - 0.0).abs() < 1e-5);

        assert!(star_pop_lift_px(0.0).abs() < 1e-5);
        assert!(star_pop_lift_px(0.5) < -2.0);
        assert!(star_pop_lift_px(1.0).abs() < 1e-5);

        assert!(star_pop_halo_alpha(0.0).abs() < 1e-5);
        assert!(star_pop_halo_alpha(0.5) > 0.4);
        assert!(star_pop_halo_alpha(1.0).abs() < 1e-5);
    }

    #[test]
    fn chart_pill_origin_clamps_horizontally_and_flips_below_near_top_edge() {
        // Centered node well below top -> placed above node
        let (x, y) = chart_pill_origin(200.0, 120.0, 120.0, 22.0, 0.0, 0.0, 500.0, 260.0);
        assert_eq!(x, 140.0);
        assert!(y < 120.0);

        // Node near top-left edge -> clamped left and flipped below node
        let (x2, y2) = chart_pill_origin(10.0, 12.0, 120.0, 22.0, 0.0, 0.0, 500.0, 260.0);
        assert_eq!(x2, 6.0);
        assert!(y2 > 12.0);

        // Node near right edge -> clamped within bounds
        let (x3, _) = chart_pill_origin(495.0, 120.0, 120.0, 22.0, 0.0, 0.0, 500.0, 260.0);
        assert_eq!(x3, 500.0 - 120.0 - 6.0);
    }
}
