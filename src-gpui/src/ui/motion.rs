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

/// Critically-damped exponential smooth-scroll controller for discrete Windows mouse-wheel ticks.
///
/// GPUI scroll offsets are `<= 0.0` (top = `0.0`, bottom = `-max_y`). This controller accumulates
/// wheel deltas into `target_y` and glides smoothly each animation frame without overshoot, while
/// yielding immediately if the user drags the scrollbar thumb manually.
#[derive(Debug, Clone)]
pub struct SmoothScrollState {
    pub target_y: f32,
    pub last_driven_y: f32,
    pub animating: bool,
    pub last_tick: Option<Instant>,
}

impl Default for SmoothScrollState {
    fn default() -> Self {
        Self {
            target_y: 0.0,
            last_driven_y: 0.0,
            animating: false,
            last_tick: None,
        }
    }
}

impl SmoothScrollState {
    /// Exponential damping rate (per second). `14.5` reaches ~95% in ~200ms with zero bounce.
    const DAMPING_RATE: f32 = 14.5;
    /// Snap-to-target epsilon (px) so animations stop cleanly without endless sub-pixel redraws.
    const SETTLE_EPSILON_PX: f32 = 0.4;

    /// Resets scroll state cleanly (e.g. when switching tabs).
    pub fn reset(&mut self) {
        self.target_y = 0.0;
        self.last_driven_y = 0.0;
        self.animating = false;
        self.last_tick = None;
    }

    /// Accumulates a wheel delta (in px; negative scrolls down, positive scrolls up)
    /// against the current scroll offset `current_y ∈ [-max_y, 0.0]`.
    pub fn push_wheel_delta(&mut self, current_y: f32, max_y: f32, delta_px: f32) -> bool {
        let clamped_max = max_y.max(0.0);
        if clamped_max <= 0.5 || !delta_px.is_finite() || delta_px.abs() < 0.01 {
            return false;
        }

        // If idle or the user manually dragged the scrollbar thumb, sync target to actual offset.
        if !self.animating || (current_y - self.last_driven_y).abs() > 2.5 {
            self.target_y = current_y.clamp(-clamped_max, 0.0);
            self.last_driven_y = current_y;
        }

        let next_target = (self.target_y + delta_px).clamp(-clamped_max, 0.0);
        if (next_target - current_y).abs() < Self::SETTLE_EPSILON_PX {
            self.target_y = next_target;
            return false;
        }

        self.target_y = next_target;
        self.last_tick = Some(Instant::now());
        let was_animating = self.animating;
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
        let (_, z_ind) = SPRING_INDICATOR.canonical();
        let (_, z_snap) = SPRING_SNAP.canonical();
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
        while let Some(next_y) = sc.step(y, 600.0, 1.0 / 60.0) {
            assert!(next_y <= y && next_y >= -180.0);
            y = next_y;
            steps += 1;
            if !sc.animating {
                break;
            }
            assert!(steps < 120, "smooth scroll should settle cleanly");
        }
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
