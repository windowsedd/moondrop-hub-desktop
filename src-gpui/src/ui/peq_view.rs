use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{
    canvas, div, fill, point, prelude::FluentBuilder as _, px, rgb, rgba, size, AnimationExt as _,
    Bounds, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, PathBuilder, Pixels, Point, ScrollEvent, SharedString, SpringAnimation,
    StatefulInteractiveElement as _, Styled, Window,
};

use crate::peq::{
    calculate_auto_pre_gain_db, evaluate_response_curve_db, FilterType, PeqBand,
    RAYS_PEQ_BAND_COUNT,
};

use super::presets_view::format_db;
use super::{
    motion, page_slot, palette, render_sliding_segmented_control, MoondropAppView, SegmentedOption,
    SegmentedTone,
};

/// Number of log-spaced sample points rendered on the PEQ response curve.
pub const PEQ_CURVE_POINTS: usize = 64;
/// Minimum plotted frequency (Hz).
pub const PEQ_MIN_FREQ_HZ: f64 = 20.0;
/// Maximum plotted frequency (Hz).
pub const PEQ_MAX_FREQ_HZ: f64 = 20_000.0;
/// Bottom of the PEQ-delta-only vertical dB scale.
pub const PEQ_PLOT_MIN_DB: f32 = -12.0;
/// Top of the PEQ-delta-only vertical dB scale.
pub const PEQ_PLOT_MAX_DB: f32 = 12.0;
/// Bottom of the FR + EQ multi-curve vertical dB scale (normalized to 500 Hz = 0 dB).
pub const FR_PLOT_MIN_DB: f32 = -15.0;
/// Top of the FR + EQ multi-curve vertical dB scale.
pub const FR_PLOT_MAX_DB: f32 = 20.0;

const CHART_PAD_X: f32 = 8.0;
const CHART_PAD_Y: f32 = 10.0;

const FREQ_GRID_TICKS: &[(f64, &str)] = &[
    (20.0, "20"),
    (50.0, "50"),
    (100.0, "100"),
    (200.0, "200"),
    (500.0, "500"),
    (1_000.0, "1k"),
    (2_000.0, "2k"),
    (5_000.0, "5k"),
    (10_000.0, "10k"),
    (20_000.0, "20k"),
];

const DB_GRID_TICKS: &[f32] = &[12.0, 6.0, 0.0, -6.0, -12.0];
const FR_DB_GRID_TICKS: &[f32] = &[20.0, 15.0, 10.0, 5.0, 0.0, -5.0, -10.0, -15.0];

const BAND_COLORS: [u32; RAYS_PEQ_BAND_COUNT] = [
    0x60a5fa, // B1 blue
    0x34d399, // B2 emerald
    0xfbbf24, // B3 amber
    0xf472b6, // B4 pink
    0xa78bfa, // B5 violet
    0x22d3ee, // B6 cyan
    0xfb923c, // B7 orange
    0xe879f9, // B8 fuchsia
];

fn short_filter_code(ft: FilterType) -> &'static str {
    match ft {
        FilterType::Peaking => "PK",
        FilterType::LowShelf => "LS",
        FilterType::HighShelf => "HS",
        FilterType::LowPass => "LP",
        FilterType::HighPass => "HP",
        FilterType::Disabled => "OFF",
    }
}

/// Generates `count` logarithmically spaced frequencies spanning `20.0..=20_000.0` Hz.
pub fn log_spaced_frequencies(count: usize) -> Vec<f64> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![PEQ_MIN_FREQ_HZ];
    }
    let ratio = PEQ_MAX_FREQ_HZ / PEQ_MIN_FREQ_HZ;
    let denom = (count - 1) as f64;
    (0..count)
        .map(|i| {
            if i == 0 {
                PEQ_MIN_FREQ_HZ
            } else if i == count - 1 {
                PEQ_MAX_FREQ_HZ
            } else {
                PEQ_MIN_FREQ_HZ * ratio.powf(i as f64 / denom)
            }
        })
        .collect()
}

/// Maps a frequency in `[20, 20000]` Hz onto normalized horizontal `[0.0, 1.0]` log space.
pub fn freq_to_normalized_x(freq_hz: f64) -> f32 {
    if !freq_hz.is_finite() {
        return 0.0;
    }
    let clamped = freq_hz.clamp(PEQ_MIN_FREQ_HZ, PEQ_MAX_FREQ_HZ);
    let denom = (PEQ_MAX_FREQ_HZ / PEQ_MIN_FREQ_HZ).ln();
    ((clamped / PEQ_MIN_FREQ_HZ).ln() / denom) as f32
}

/// Inverse of `freq_to_normalized_x`: maps normalized `[0.0, 1.0]` back into `20..=20_000` Hz.
pub fn normalized_x_to_freq_hz(nx: f32) -> u16 {
    let clamped = if nx.is_finite() {
        nx.clamp(0.0, 1.0) as f64
    } else {
        0.5
    };
    let ratio = PEQ_MAX_FREQ_HZ / PEQ_MIN_FREQ_HZ;
    let raw = PEQ_MIN_FREQ_HZ * ratio.powf(clamped);
    // Clean musical snapping while dragging
    let snapped = if raw < 100.0 {
        raw.round()
    } else if raw < 1_000.0 {
        (raw / 5.0).round() * 5.0
    } else if raw < 5_000.0 {
        (raw / 25.0).round() * 25.0
    } else {
        (raw / 50.0).round() * 50.0
    };
    snapped.clamp(PEQ_MIN_FREQ_HZ, PEQ_MAX_FREQ_HZ) as u16
}

/// Maps a magnitude in `[-12.0, +12.0]` dB onto normalized vertical `[0.0, 1.0]`.
pub fn db_to_normalized_y(db: f32) -> f32 {
    db_to_normalized_y_in_range(db, PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB)
}

/// Maps a magnitude in `[min_db, max_db]` onto normalized vertical `[0.0, 1.0]`.
pub fn db_to_normalized_y_in_range(db: f32, min_db: f32, max_db: f32) -> f32 {
    if !db.is_finite() || max_db <= min_db {
        return 0.5;
    }
    let clamped = db.clamp(min_db, max_db);
    (max_db - clamped) / (max_db - min_db)
}

/// Combines a stock FR curve with a PEQ delta curve point-by-point (`stock[i] + peq[i]`).
pub fn combine_fr_with_peq_db(stock_fr: &[f32], peq_delta: &[f32]) -> Vec<f32> {
    if stock_fr.len() != peq_delta.len() {
        return peq_delta.to_vec();
    }
    stock_fr
        .iter()
        .zip(peq_delta.iter())
        .map(|(&s, &p)| s + p)
        .collect()
}

/// Interpolates a 64-point log-spaced curve at an arbitrary frequency `freq_hz`.
/// Frequency under a pointer at window position `x`, or `None` outside the plot area.
pub(crate) fn chart_cursor_freq_hz(bounds: Bounds<Pixels>, x: Pixels) -> Option<f64> {
    let plot_w = bounds.size.width.as_f32() - CHART_PAD_X * 2.0;
    if plot_w <= 1.0 {
        return None;
    }
    let nx = (x.as_f32() - bounds.origin.x.as_f32() - CHART_PAD_X) / plot_w;
    (0.0..=1.0)
        .contains(&nx)
        .then(|| PEQ_MIN_FREQ_HZ * (PEQ_MAX_FREQ_HZ / PEQ_MIN_FREQ_HZ).powf(nx as f64))
}

/// Exact frequency label for the hover readout, e.g. `459 Hz` or `2.35 kHz`.
fn format_cursor_freq(hz: f64) -> String {
    if hz < 999.5 {
        format!("{hz:.0} Hz")
    } else if hz < 9_995.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{:.1} kHz", hz / 1000.0)
    }
}

/// One visible line's value at the hovered frequency.
#[derive(Clone)]
struct CursorReading {
    label: &'static str,
    color: u32,
    db: f32,
}

/// Values of every visible line at `hz`, in the same order as the legend.
fn cursor_readings(
    payload: &ChartCurvesPayload,
    hz: f64,
    s: &'static crate::i18n::Strings,
) -> Vec<CursorReading> {
    let mut readings = Vec::new();
    let mut push = |label, color, curve: &[f32]| {
        if curve.len() == payload.freqs.len() {
            readings.push(CursorReading {
                label,
                color,
                db: sample_log_curve_at(curve, hz),
            });
        }
    };
    if payload.show_equalized {
        let color = if payload.comparing_flat {
            palette::WARNING
        } else {
            palette::ACCENT
        };
        if payload.fr_mode {
            let equalized = combine_fr_with_peq_db(&payload.stock_fr_db, &payload.peq_delta_db);
            push(s.peq_line_equalized, color, &equalized);
        } else {
            push(s.peq_line_delta, color, &payload.peq_delta_db);
        }
    }
    if payload.fr_mode {
        if payload.show_original {
            push(
                s.peq_line_original,
                palette::TEXT_SECONDARY,
                &payload.stock_fr_db,
            );
        }
        if let (true, Some(target)) = (payload.show_target, &payload.target_fr_db) {
            push(s.peq_line_target, palette::SUCCESS, target);
        }
        if payload.show_delta {
            push(s.peq_line_delta, palette::WARNING, &payload.peq_delta_db);
        }
    }
    readings
}

/// Tooltip listing [`CursorReading`]s beside the guide line, on whichever side has room.
fn render_cursor_tooltip(
    chart: Bounds<Pixels>,
    hz: f64,
    readings: Vec<CursorReading>,
) -> impl IntoElement {
    const WIDTH: f32 = 176.0;
    const GAP: f32 = 12.0;
    let height = 32.0 + readings.len() as f32 * 18.0;
    let (w, h) = (chart.size.width.as_f32(), chart.size.height.as_f32());
    let line_x = CHART_PAD_X + freq_to_normalized_x(hz) * (w - CHART_PAD_X * 2.0);
    let left = if line_x + GAP + WIDTH <= w {
        line_x + GAP
    } else {
        (line_x - GAP - WIDTH).max(0.0)
    };
    div()
        .absolute()
        .left(px(left))
        .top(px(((h - height) * 0.5).max(0.0)))
        .w(px(WIDTH))
        .h(px(height))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .bg(rgba(0x121316f2))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(18.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette::TEXT_PRIMARY))
                .child(format_cursor_freq(hz)),
        )
        .children(readings.into_iter().map(|reading| {
            div()
                .h(px(18.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(4.0))
                        .h(px(11.0))
                        .flex_shrink_0()
                        .rounded(px(2.0))
                        .bg(rgb(reading.color)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(reading.label),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_PRIMARY))
                        .child(format_db(reading.db)),
                )
        }))
}

fn sample_log_curve_at(curve: &[f32], freq_hz: f64) -> f32 {
    if curve.is_empty() {
        return 0.0;
    }
    let nx = freq_to_normalized_x(freq_hz).clamp(0.0, 1.0);
    let pos = nx * (curve.len() - 1) as f32;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(curve.len() - 1);
    let frac = pos - lo as f32;
    curve[lo] + (curve[hi] - curve[lo]) * frac
}

/// Hit-tests the 8 band dots on the FR graph and returns the best band index to drag.
pub(crate) fn pick_chart_band_at_position(
    bounds: Bounds<Pixels>,
    pos: Point<Pixels>,
    view: &MoondropAppView,
) -> Option<usize> {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 16.0 || h <= 16.0 {
        return None;
    }
    let plot_w = (w - CHART_PAD_X * 2.0).max(1.0);
    let plot_h = (h - CHART_PAD_Y * 2.0).max(1.0);
    let left = bounds.origin.x.as_f32() + CHART_PAD_X;
    let top = bounds.origin.y.as_f32() + CHART_PAD_Y;

    let (min_db, max_db) = if view.peq_fr_mode {
        (FR_PLOT_MIN_DB, FR_PLOT_MAX_DB)
    } else {
        (PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB)
    };

    let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
    let peq_delta = evaluate_response_curve_db(&view.peq_bands, view.peq_pre_gain_db, &freqs);
    let primary = if view.peq_fr_mode {
        combine_fr_with_peq_db(&view.peq_stock_fr_db, &peq_delta)
    } else {
        peq_delta
    };

    let px_x = pos.x.as_f32();
    let px_y = pos.y.as_f32();

    // First look for a direct hit within 26px of any active band dot
    let mut best_hit: Option<(usize, f32)> = None;
    let mut nearest_x: Option<(usize, f32)> = None;

    for (idx, band) in view.peq_bands.iter().enumerate() {
        if band.filter_type == FilterType::Disabled {
            continue;
        }
        let nx = freq_to_normalized_x(band.frequency as f64);
        let db = sample_log_curve_at(&primary, band.frequency as f64);
        let ny = db_to_normalized_y_in_range(db, min_db, max_db);
        let cx = left + nx * plot_w;
        let cy = top + ny * plot_h;
        let dist = ((px_x - cx).powi(2) + (px_y - cy).powi(2)).sqrt();
        if dist <= 26.0 && best_hit.is_none_or(|(_, d)| dist < d) {
            best_hit = Some((idx, dist));
        }
        let dx = (px_x - cx).abs();
        if nearest_x.is_none_or(|(_, d)| dx < d) {
            nearest_x = Some((idx, dx));
        }
    }

    best_hit.or(nearest_x).map(|(idx, _)| idx)
}

/// Strict hover hit-test for the 8 band dots on the FR graph (22px radius) so hovering blank
/// chart background clears hover state cleanly without sticking.
pub(crate) fn pick_hovered_chart_band(
    bounds: Bounds<Pixels>,
    pos: Point<Pixels>,
    view: &MoondropAppView,
) -> Option<usize> {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 16.0 || h <= 16.0 {
        return None;
    }
    let plot_w = (w - CHART_PAD_X * 2.0).max(1.0);
    let plot_h = (h - CHART_PAD_Y * 2.0).max(1.0);
    let left = bounds.origin.x.as_f32() + CHART_PAD_X;
    let top = bounds.origin.y.as_f32() + CHART_PAD_Y;

    let (min_db, max_db) = if view.peq_fr_mode {
        (FR_PLOT_MIN_DB, FR_PLOT_MAX_DB)
    } else {
        (PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB)
    };

    let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
    let peq_delta = evaluate_response_curve_db(&view.peq_bands, view.peq_pre_gain_db, &freqs);
    let primary = if view.peq_fr_mode {
        combine_fr_with_peq_db(&view.peq_stock_fr_db, &peq_delta)
    } else {
        peq_delta
    };

    let px_x = pos.x.as_f32();
    let px_y = pos.y.as_f32();
    let mut best_hit: Option<(usize, f32)> = None;

    for (idx, band) in view.peq_bands.iter().enumerate() {
        if band.filter_type == FilterType::Disabled {
            continue;
        }
        let nx = freq_to_normalized_x(band.frequency as f64);
        let db = sample_log_curve_at(&primary, band.frequency as f64);
        let ny = db_to_normalized_y_in_range(db, min_db, max_db);
        let cx = left + nx * plot_w;
        let cy = top + ny * plot_h;
        let dist = ((px_x - cx).powi(2) + (px_y - cy).powi(2)).sqrt();
        if dist <= 22.0 && best_hit.is_none_or(|(_, d)| dist < d) {
            best_hit = Some((idx, dist));
        }
    }

    best_hit.map(|(idx, _)| idx)
}

/// Converts a pointer position inside the FR chart into `(frequency_hz, gain_db)` for the dragged band.
pub(crate) fn chart_position_to_band_params(
    bounds: Bounds<Pixels>,
    pos: Point<Pixels>,
    view: &MoondropAppView,
) -> Option<(u16, f32)> {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 16.0 || h <= 16.0 {
        return None;
    }
    let plot_w = (w - CHART_PAD_X * 2.0).max(1.0);
    let plot_h = (h - CHART_PAD_Y * 2.0).max(1.0);
    let left = bounds.origin.x.as_f32() + CHART_PAD_X;
    let top = bounds.origin.y.as_f32() + CHART_PAD_Y;

    let nx = ((pos.x.as_f32() - left) / plot_w).clamp(0.0, 1.0);
    let ny = ((pos.y.as_f32() - top) / plot_h).clamp(0.0, 1.0);
    let freq = normalized_x_to_freq_hz(nx);

    let (min_db, max_db) = if view.peq_fr_mode {
        (FR_PLOT_MIN_DB, FR_PLOT_MAX_DB)
    } else {
        (PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB)
    };
    let cursor_db = max_db - ny * (max_db - min_db);

    let raw_gain = if view.peq_fr_mode {
        let stock_at_freq = sample_log_curve_at(&view.peq_stock_fr_db, freq as f64);
        cursor_db - stock_at_freq - view.peq_pre_gain_db
    } else {
        cursor_db - view.peq_pre_gain_db
    };
    let gain = ((raw_gain * 10.0).round() / 10.0).clamp(-15.0, 15.0);
    let gain = if gain.abs() < 0.05 { 0.0 } else { gain };

    Some((freq, gain))
}

/// Cycles filter types in UI display order:
/// `Peaking -> LowShelf -> HighShelf -> LowPass -> HighPass -> Disabled -> Peaking`.
pub fn next_filter_type(ft: FilterType) -> FilterType {
    match ft {
        FilterType::Peaking => FilterType::LowShelf,
        FilterType::LowShelf => FilterType::HighShelf,
        FilterType::HighShelf => FilterType::LowPass,
        FilterType::LowPass => FilterType::HighPass,
        FilterType::HighPass => FilterType::Disabled,
        FilterType::Disabled => FilterType::Peaking,
    }
}

/// Steps a band's center frequency up or down with adaptive musical increments clamped to `20..=20_000` Hz.
pub fn step_band_frequency(current_hz: u16, delta_steps: i32) -> u16 {
    let mut hz = current_hz.clamp(20, 20_000) as i32;
    let steps = delta_steps.abs();
    let dir = delta_steps.signum();

    for _ in 0..steps {
        let step = if dir > 0 {
            if hz < 100 {
                5
            } else if hz < 500 {
                10
            } else if hz < 2_000 {
                50
            } else if hz < 8_000 {
                100
            } else {
                250
            }
        } else if hz <= 100 {
            5
        } else if hz <= 500 {
            10
        } else if hz <= 2_000 {
            50
        } else if hz <= 8_000 {
            100
        } else {
            250
        };
        hz = (hz + dir * step).clamp(20, 20_000);
    }

    hz as u16
}

/// Steps a band's Q factor by `delta`, clamped to `[0.1, 20.0]` and rounded to 1 decimal.
pub fn step_band_q(current_q: f32, delta: f32) -> f32 {
    let base = if current_q.is_finite() {
        current_q
    } else {
        0.7
    };
    let d = if delta.is_finite() { delta } else { 0.0 };
    let clamped = (base + d).clamp(0.1, 20.0);
    ((clamped * 10.0).round() / 10.0).clamp(0.1, 20.0)
}

/// Steps a band's gain by `delta` dB, clamped to `[-15.0, 15.0]` and rounded to 1 decimal.
pub fn step_band_gain(current_gain: f32, delta: f32) -> f32 {
    let base = if current_gain.is_finite() {
        current_gain
    } else {
        0.0
    };
    let d = if delta.is_finite() { delta } else { 0.0 };
    let clamped = (base + d).clamp(-15.0, 15.0);
    let rounded = (clamped * 10.0).round() / 10.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// Clamps PEQ pre-gain to `[-12.0, 12.0]` dB (treating non-finite inputs as `0.0`).
pub fn clamp_pre_gain_db(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    let clamped = db.clamp(-12.0, 12.0);
    let rounded = (clamped * 10.0).round() / 10.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// Formats a center frequency in Hz/kHz for compact cells, preserving up to 2 decimal places.
pub fn format_freq_hz(hz: u16) -> String {
    if hz >= 1_000 {
        let formatted = format!("{:.2}", hz as f64 / 1_000.0);
        let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} kHz")
    } else {
        format!("{hz} Hz")
    }
}

fn wheel_direction(event: &ScrollEvent, window: &Window) -> i32 {
    let dy: f32 = event.delta.pixel_delta(window.line_height()).y.into();
    if dy > 0.1 {
        1
    } else if dy < -0.1 {
        -1
    } else {
        0
    }
}

#[derive(Clone)]
struct ChartCurvesPayload {
    freqs: Vec<f64>,
    fr_mode: bool,
    show_original: bool,
    show_equalized: bool,
    show_target: bool,
    show_delta: bool,
    show_band_curves: bool,
    stock_fr_db: Vec<f32>,
    target_fr_db: Option<Vec<f32>>,
    from_target_fr_db: Option<Vec<f32>>,
    peq_delta_db: Vec<f32>,
    from_peq_delta_db: Vec<f32>,
    per_band_curves: Vec<Vec<f32>>,
    bands: [PeqBand; RAYS_PEQ_BAND_COUNT],
    selected_band: Option<usize>,
    hovered_band: Option<usize>,
    dragging_band: Option<usize>,
    settle_band: Option<usize>,
    comparing_flat: bool,
    /// Hovered frequency and the lines' values there; drawn as a guide line with dots.
    cursor: Option<(f64, Vec<CursorReading>)>,
    bounds_cell: Rc<Cell<Bounds<Pixels>>>,
}

/// Renders the website-inspired ReUI Custom Parametric EQ studio:
/// - Full-width interactive FR + EQ multi-line graph with direct mouse-draggable band nodes
/// - AutoEQ to Target + Equalizer APO Import / Export clipboard tools
/// - 8-channel vertical fader mixer strip (`B1..B8`, drag or wheel to sculpt!)
/// - Pre-Gain + custom offline preset saver
pub fn render_peq_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let connected = view.device_status.connected;
    let busy = view.busy;
    let bands = view.peq_bands;
    let pre_gain_db = view.peq_pre_gain_db;
    let fr_mode = view.peq_fr_mode;

    let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
    let peq_delta_db = evaluate_response_curve_db(&bands, pre_gain_db, &freqs);
    let per_band_curves: Vec<Vec<f32>> = if view.peq_show_band_curves {
        bands
            .iter()
            .map(|b| {
                if b.filter_type == FilterType::Disabled {
                    Vec::new()
                } else {
                    evaluate_response_curve_db(&[*b], 0.0, &freqs)
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    let target_fr_db = view
        .peq_target_curve_id
        .as_deref()
        .and_then(|id| view.peq_target_curves.iter().find(|c| c.id == id))
        .map(|c| c.points_db.clone());

    let comparing_flat = view.peq_ab.is_comparing_flat();
    let has_undo = view.peq_history.has_undo();
    let has_redo = view.peq_history.has_redo();

    let mut payload = ChartCurvesPayload {
        freqs,
        fr_mode,
        show_original: view.peq_show_original_fr,
        show_equalized: view.peq_show_equalized_fr,
        show_target: view.peq_show_target_fr && target_fr_db.is_some(),
        show_delta: view.peq_show_delta_curve,
        show_band_curves: view.peq_show_band_curves,
        stock_fr_db: view.peq_stock_fr_db.clone(),
        target_fr_db,
        from_target_fr_db: view.peq_target_anim_from.clone(),
        peq_delta_db,
        from_peq_delta_db: view.peq_curve_anim_from.clone(),
        per_band_curves,
        bands,
        selected_band: view.peq_selected_band,
        hovered_band: view.peq_hovered_chart_band,
        dragging_band: view.peq_dragging_chart_band,
        settle_band: view.peq_drag_settle_band,
        comparing_flat,
        cursor: None,
        bounds_cell: view.peq_chart_bounds.clone(),
    };
    // A band handle shows its own readout, so the two never compete.
    if view.peq_dragging_chart_band.is_none() && view.peq_hovered_chart_band.is_none() {
        payload.cursor = view
            .peq_chart_cursor_hz
            .map(|hz| (hz, cursor_readings(&payload, hz, s)))
            .filter(|(_, readings)| !readings.is_empty());
    }

    let sync_badge = if comparing_flat {
        (
            s.peq_comparing_flat,
            rgb(palette::WARNING),
            rgba(0xf5a5241f),
            rgba(0xf5a52466),
        )
    } else if view.peq_dirty {
        (
            s.peq_unsaved,
            rgb(palette::WARNING),
            rgba(0xfbbf241a),
            rgba(0xfbbf2444),
        )
    } else if view.peq_loaded_from_device {
        (
            s.peq_synced,
            rgb(palette::SUCCESS),
            rgba(0x34d3991a),
            rgba(0x34d39944),
        )
    } else {
        (
            s.peq_local_profile,
            rgb(palette::TEXT_SECONDARY),
            rgb(palette::BG_ELEVATED),
            rgb(palette::BORDER),
        )
    };

    page_slot()
        .px(px(18.0))
        .py(px(10.0))
        .gap(px(7.0))
        // Top Pro Toolbar (A/B Compare + Undo/Redo + AutoEQ / APO / Flash)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(17.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.peq_title),
                        )
                        .child(
                            div()
                                .px(px(7.5))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(sync_badge.2)
                                .border_1()
                                .border_color(sync_badge.3)
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(sync_badge.1)
                                .child(sync_badge.0),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.0))
                        // One-click A/B Compare Sliding Segmented Toggle (shortcut: B / Ctrl+B)
                        .child(render_sliding_segmented_control(
                            "peq-ab-seg",
                            Some(if comparing_flat { 1 } else { 0 }),
                            72.0,
                            true,
                            if comparing_flat {
                                SegmentedTone::Amber
                            } else {
                                SegmentedTone::Cyan
                            },
                            vec![
                                SegmentedOption {
                                    id: SharedString::from("peq-ab-slot-a"),
                                    label: SharedString::from(s.peq_slot_a),
                                    disabled: busy,
                                    on_click: Box::new(cx.listener(|this, _ev, window, cx| {
                                        if this.peq_ab.is_comparing_flat() {
                                            this.toggle_peq_ab_compare(window, cx);
                                        }
                                    })),
                                },
                                SegmentedOption {
                                    id: SharedString::from("peq-ab-slot-b"),
                                    label: SharedString::from(s.peq_slot_b),
                                    disabled: busy,
                                    on_click: Box::new(cx.listener(|this, _ev, window, cx| {
                                        if !this.peq_ab.is_comparing_flat() {
                                            this.toggle_peq_ab_compare(window, cx);
                                        }
                                    })),
                                },
                            ],
                        ))
                        // Subtle Undo / Redo icon buttons (Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .child(
                                    Button::new("peq-undo")
                                        .secondary()
                                        .xsmall()
                                        .disabled(!has_undo || busy)
                                        .label(s.peq_undo)
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.undo_peq(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("peq-redo")
                                        .secondary()
                                        .xsmall()
                                        .disabled(!has_redo || busy)
                                        .label(s.peq_redo)
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.redo_peq(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            Button::new("peq-auto-eq")
                                .secondary()
                                .xsmall()
                                .disabled(busy || comparing_flat)
                                .label("AutoEQ")
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.run_auto_eq_to_target(window, cx);
                                })),
                        )
                        .child(render_more_menu(view, cx))
                        .child(
                            Button::new("peq-apply-flash")
                                .primary()
                                .small()
                                .loading(busy)
                                .disabled(!connected || busy || comparing_flat)
                                .label(s.peq_write_config)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.apply_peq_to_device(window, cx);
                                })),
                        ),
                ),
        )
        // 1. Draggable Multi-Curve Frequency Response Graph
        .child(render_response_curve_card(
            view,
            payload,
            view.peq_curve_anim_gen,
            cx,
        ))
        // 2. 8-Channel Vertical Graphic EQ Mixer Strip (exact MOONDROP website console style)
        .child(render_vertical_eq_console(view, bands, busy, cx))
        // 3. Pre-Gain + Save Custom Preset Card
        .child(render_pre_gain_and_save_card(view, busy, pre_gain_db, cx))
}

/// Less frequent EQ commands, kept out of the toolbar so it stays on one line.
fn render_more_menu(view: &MoondropAppView, cx: &mut Context<MoondropAppView>) -> impl IntoElement {
    type Command = fn(&mut MoondropAppView, &mut Window, &mut Context<MoondropAppView>);
    let lang = view.language;
    let busy = view.busy;
    let comparing_flat = view.peq_ab.is_comparing_flat();
    let commands: [(&'static str, bool, Command); 4] = [
        (
            lang.peq_menu_read(),
            !view.device_status.connected || busy,
            |this, window, cx| this.read_peq_from_device(window, cx),
        ),
        (
            lang.peq_menu_import(),
            busy || comparing_flat,
            |this, window, cx| this.import_peq_apo_from_clipboard(window, cx),
        ),
        (lang.peq_menu_export(), false, |this, _window, cx| {
            this.export_peq_apo_to_clipboard(cx)
        }),
        (
            lang.peq_menu_reset(),
            busy || comparing_flat,
            |this, window, cx| this.reset_peq_flat(window, cx),
        ),
    ];
    let weak = cx.weak_entity();
    Button::new("peq-more")
        .secondary()
        .xsmall()
        .label(lang.peq_more())
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _window, _cx| {
            for (index, (label, disabled, run)) in commands.into_iter().enumerate() {
                let weak = weak.clone();
                if index == commands.len() - 1 {
                    menu = menu.separator();
                }
                menu = menu.item(PopupMenuItem::new(label).disabled(disabled).on_click(
                    move |_ev, window, cx| {
                        let _ = weak.update(cx, |this, cx| run(this, window, cx));
                    },
                ));
            }
            menu
        })
}

fn legend_toggle_pill(
    id: &'static str,
    label: &'static str,
    dot_hex: u32,
    active: bool,
    on_toggle: impl Fn(&mut MoondropAppView, &mut Context<MoondropAppView>) + 'static,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let soft_bg = (dot_hex << 8) | 0x1c;
    let soft_border = (dot_hex << 8) | 0x66;
    div()
        .id(id)
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(99.0))
        .cursor_pointer()
        .border_1()
        .bg(if active {
            rgba(soft_bg)
        } else {
            rgb(palette::BG_ELEVATED)
        })
        .border_color(if active {
            rgba(soft_border)
        } else {
            rgb(palette::BORDER)
        })
        .flex()
        .items_center()
        .gap(px(5.0))
        .hover(|s| s.border_color(rgb(dot_hex)))
        .active(|s| s.bg(rgb(palette::BG_PANEL)))
        .on_click(cx.listener(move |this, _ev, _w, cx| {
            on_toggle(this, cx);
            cx.notify();
        }))
        .child(
            div()
                .size(px(6.5))
                .rounded(px(99.0))
                .bg(rgb(dot_hex))
                .opacity(if active { 1.0 } else { 0.35 }),
        )
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active {
                    rgb(palette::TEXT_PRIMARY)
                } else {
                    rgb(palette::TEXT_MUTED)
                })
                .child(label),
        )
}

fn render_response_curve_card(
    view: &MoondropAppView,
    payload: ChartCurvesPayload,
    anim_gen: u64,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let fr_mode = view.peq_fr_mode;
    let db_ticks = if fr_mode {
        FR_DB_GRID_TICKS
    } else {
        DB_GRID_TICKS
    };
    let active_target_id = view.peq_target_curve_id.as_deref();
    let is_dragging = view.peq_dragging_chart_band.is_some();
    let hovered_band = view.peq_hovered_chart_band;
    let comparing_flat = view.peq_ab.is_comparing_flat();
    let settle_gen = view.peq_drag_settle_gen;
    let has_settle = view.peq_drag_settle_band.is_some() && !is_dragging && settle_gen > 0;
    let drag_start_gen = view.peq_drag_start_gen;
    let hover_gen = view.peq_hover_anim_gen;

    let selected_info = view.peq_selected_band.and_then(|idx| {
        view.peq_bands.get(idx).map(|b| {
            format!(
                "B{} • {} • {} • {} • Q {:.1}",
                idx + 1,
                short_filter_code(b.filter_type),
                format_freq_hz(b.frequency),
                format_db(b.gain),
                b.q
            )
        })
    });

    // Compute anchored live readout pill inside chart bounds when dragging OR hovering a band node
    let cursor = payload.cursor.clone();
    let active_pill_band = view.peq_dragging_chart_band.or(hovered_band);
    let pill_anim_key = if is_dragging {
        ("peq-pill-drag", drag_start_gen)
    } else {
        ("peq-pill-hover", hover_gen)
    };
    let drag_readout_pill = active_pill_band.and_then(|idx| {
        let band = view.peq_bands.get(idx)?;
        let bounds = view.peq_chart_bounds.get();
        let w = bounds.size.width.as_f32();
        let h = bounds.size.height.as_f32();
        if w <= 32.0 || h <= 32.0 {
            return None;
        }
        let plot_w = (w - CHART_PAD_X * 2.0).max(1.0);
        let plot_h = (h - CHART_PAD_Y * 2.0).max(1.0);
        let (min_db, max_db) = if fr_mode {
            (FR_PLOT_MIN_DB, FR_PLOT_MAX_DB)
        } else {
            (PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB)
        };
        let primary = if fr_mode {
            combine_fr_with_peq_db(&payload.stock_fr_db, &payload.peq_delta_db)
        } else {
            payload.peq_delta_db.clone()
        };
        let db = sample_log_curve_at(&primary, band.frequency as f64);
        let node_x = CHART_PAD_X + freq_to_normalized_x(band.frequency as f64) * plot_w;
        let node_y = CHART_PAD_Y + db_to_normalized_y_in_range(db, min_db, max_db) * plot_h;
        let pill_w = 148.0_f32;
        let pill_h = 22.0_f32;
        let (px_x, px_y) =
            motion::chart_pill_origin(node_x, node_y, pill_w, pill_h, 0.0, 0.0, w, h);
        let hex = BAND_COLORS[idx % BAND_COLORS.len()];
        let label = format!(
            "B{} · {} · {}",
            idx + 1,
            format_freq_hz(band.frequency),
            format_db(band.gain)
        );
        Some((px_x, px_y, hex, label))
    });

    div()
        .w_full()
        // The chart takes whatever height the controls leave.
        .flex_grow_1()
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(10.0))
        .bg(rgb(palette::BG_TILE))
        .border_1()
        .border_color(if comparing_flat {
            rgba(0xf5a52455)
        } else {
            rgb(palette::BORDER)
        })
        .flex()
        .flex_col()
        .gap(px(6.0))
        // Row 1: Graph Header + A/B State Pill + Selected Band Live Readout + Mode Switch
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.peq_fr_response),
                        )
                        .child(
                            div()
                                .px(px(7.5))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(if comparing_flat {
                                    rgba(0xf5a5241f)
                                } else {
                                    rgba(palette::ACCENT_SOFT)
                                })
                                .border_1()
                                .border_color(if comparing_flat {
                                    rgba(0xf5a52466)
                                } else {
                                    rgba(palette::ACCENT_BORDER)
                                })
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if comparing_flat {
                                    rgb(palette::WARNING)
                                } else {
                                    rgb(palette::ACCENT)
                                })
                                .child(if comparing_flat {
                                    s.peq_comparing_flat
                                } else {
                                    s.peq_active_custom_a
                                }),
                        )
                        .when_some(selected_info, |row, info| {
                            row.child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.5))
                                    .rounded(px(6.0))
                                    .bg(rgb(palette::BG_PANEL))
                                    .border_1()
                                    .border_color(rgb(palette::BORDER))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette::TEXT_PRIMARY))
                                    .child(info),
                            )
                        }),
                )
                .child(
                    // Unified Sliding Segmented Mode Switch (`FR + EQ Lines` ↔ `PEQ Delta Only`)
                    render_sliding_segmented_control(
                        "peq-mode-seg",
                        Some(if fr_mode { 0 } else { 1 }),
                        108.0,
                        false,
                        SegmentedTone::Cyan,
                        vec![
                            SegmentedOption {
                                id: SharedString::from("peq-mode-fr"),
                                label: SharedString::from(s.peq_mode_fr_eq),
                                disabled: false,
                                on_click: Box::new(cx.listener(|this, _ev, _w, cx| {
                                    this.peq_fr_mode = true;
                                    cx.notify();
                                })),
                            },
                            SegmentedOption {
                                id: SharedString::from("peq-mode-delta"),
                                label: SharedString::from(s.peq_mode_delta),
                                disabled: false,
                                on_click: Box::new(cx.listener(|this, _ev, _w, cx| {
                                    this.peq_fr_mode = false;
                                    cx.notify();
                                })),
                            },
                        ],
                    ),
                ),
        )
        // Row 2: Line Toggles + Target Curve Picker
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.0))
                        .child(legend_toggle_pill(
                            "line-toggle-eq",
                            s.peq_line_equalized,
                            palette::ACCENT,
                            view.peq_show_equalized_fr,
                            |this, _| this.peq_show_equalized_fr = !this.peq_show_equalized_fr,
                            cx,
                        ))
                        .when(fr_mode, |row| {
                            row.child(legend_toggle_pill(
                                "line-toggle-orig",
                                s.peq_line_original,
                                palette::TEXT_SECONDARY,
                                view.peq_show_original_fr,
                                |this, _| this.peq_show_original_fr = !this.peq_show_original_fr,
                                cx,
                            ))
                            .child(legend_toggle_pill(
                                "line-toggle-target",
                                s.peq_line_target,
                                palette::SUCCESS,
                                view.peq_show_target_fr,
                                |this, _| this.peq_show_target_fr = !this.peq_show_target_fr,
                                cx,
                            ))
                            .child(legend_toggle_pill(
                                "line-toggle-delta",
                                s.peq_line_delta,
                                palette::WARNING,
                                view.peq_show_delta_curve,
                                |this, _| this.peq_show_delta_curve = !this.peq_show_delta_curve,
                                cx,
                            ))
                        })
                        .child(legend_toggle_pill(
                            "line-toggle-bands",
                            s.peq_line_bands,
                            0xa78bfa,
                            view.peq_show_band_curves,
                            |this, _| this.peq_show_band_curves = !this.peq_show_band_curves,
                            cx,
                        )),
                )
                .when(fr_mode, |bar| {
                    let selected_target_ix = if view.peq_show_target_fr {
                        active_target_id
                            .and_then(|aid| view.peq_target_curves.iter().position(|c| c.id == aid))
                    } else {
                        None
                    };
                    let target_opts: Vec<SegmentedOption> = view
                        .peq_target_curves
                        .iter()
                        .enumerate()
                        .map(|(i, curve)| {
                            let id_click = curve.id.clone();
                            let short = match curve.id.as_str() {
                                "vdsf_5128" => "VDSF 5128",
                                "harman_2024" => "Harman 2024",
                                "jm1_df" => "JM-1 DF",
                                "df_tilt" => "Diffuse Field",
                                _ => curve.name.as_str(),
                            };
                            SegmentedOption {
                                id: SharedString::from(format!("peq-target-btn-{i}")),
                                label: SharedString::from(short),
                                disabled: false,
                                on_click: Box::new(cx.listener(move |this, _ev, _w, cx| {
                                    this.select_peq_target_curve(id_click.clone(), cx);
                                })),
                            }
                        })
                        .collect();

                    bar.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child(s.peq_target_label),
                            )
                            .child(render_sliding_segmented_control(
                                "peq-target-seg",
                                selected_target_ix,
                                82.0,
                                true,
                                SegmentedTone::Cyan,
                                target_opts,
                            )),
                    )
                }),
        )
        // Row 3: Interactive Draggable Plot Canvas (fills the remaining height)
        .child(
            div()
                .w_full()
                .flex_grow_1()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(
                    // Left dB axis labels
                    div()
                        .w(px(44.0))
                        // Clears the frequency labels under the chart.
                        .pb(px(19.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .text_size(px(10.0))
                        .text_color(rgb(palette::TEXT_MUTED))
                        .children(db_ticks.iter().map(|&db| {
                            let label = if db > 0.0 {
                                format!("+{db:.0} dB")
                            } else {
                                format!("{db:.0} dB")
                            };
                            div()
                                .when(db == 0.0, |el| el.text_color(rgb(palette::TEXT_SECONDARY)))
                                .child(label)
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .id("peq-interactive-chart")
                                .relative()
                                .w_full()
                                .flex_1()
                                .min_h(px(96.0))
                                .rounded(px(8.0))
                                .bg(rgb(palette::BG_APP))
                                .border_1()
                                .border_color(if is_dragging {
                                    rgb(palette::ACCENT)
                                } else if comparing_flat {
                                    rgba(0xf5a52466)
                                } else {
                                    rgb(palette::BORDER)
                                })
                                .overflow_hidden()
                                .cursor_pointer()
                                .on_hover(cx.listener(|this, hovered: &bool, _w, cx| {
                                    if !*hovered {
                                        this.clear_peq_chart_hover(cx);
                                    }
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, event, window, cx| {
                                        this.begin_peq_chart_drag(event, window, cx);
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                        cx.stop_propagation();
                                        this.open_peq_chart_context_menu(
                                            event.position,
                                            window,
                                            cx,
                                        );
                                    }),
                                )
                                .on_mouse_move(cx.listener(|this, event, _w, cx| {
                                    this.update_peq_chart_drag(event, cx);
                                }))
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.end_peq_chart_drag(cx);
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.end_peq_chart_drag(cx);
                                    }),
                                )
                                .child(if anim_gen > 0 && !is_dragging {
                                    div()
                                        .size_full()
                                        .with_animation(
                                            ("peq-curve-morph", anim_gen),
                                            motion::enter_animation(motion::DURATION_POPOVER),
                                            move |container, t| {
                                                let payload = payload.clone();
                                                container.child(
                                                    canvas(
                                                        |_bounds, _window, _cx| (),
                                                        move |bounds: Bounds<Pixels>,
                                                              _state,
                                                              window,
                                                              _cx| {
                                                            payload.bounds_cell.set(bounds);
                                                            paint_advanced_response_chart(
                                                                bounds, &payload, t, 1.0, 1.0,
                                                                window,
                                                            );
                                                        },
                                                    )
                                                    .size_full(),
                                                )
                                            },
                                        )
                                        .into_any_element()
                                } else if is_dragging && drag_start_gen > 0 {
                                    div()
                                        .size_full()
                                        .with_animation(
                                            ("peq-drag-expand", drag_start_gen),
                                            motion::enter_animation(motion::DURATION_MICRO),
                                            move |container, t| {
                                                let payload = payload.clone();
                                                container.child(
                                                    canvas(
                                                        |_bounds, _window, _cx| (),
                                                        move |bounds: Bounds<Pixels>,
                                                              _state,
                                                              window,
                                                              _cx| {
                                                            payload.bounds_cell.set(bounds);
                                                            paint_advanced_response_chart(
                                                                bounds, &payload, 1.0, 1.0, t,
                                                                window,
                                                            );
                                                        },
                                                    )
                                                    .size_full(),
                                                )
                                            },
                                        )
                                        .into_any_element()
                                } else if has_settle {
                                    div()
                                        .size_full()
                                        .with_animation(
                                            ("peq-drag-settle", settle_gen),
                                            motion::enter_animation(motion::DURATION_MICRO),
                                            move |container, t| {
                                                let payload = payload.clone();
                                                container.child(
                                                    canvas(
                                                        |_bounds, _window, _cx| (),
                                                        move |bounds: Bounds<Pixels>,
                                                              _state,
                                                              window,
                                                              _cx| {
                                                            payload.bounds_cell.set(bounds);
                                                            paint_advanced_response_chart(
                                                                bounds, &payload, 1.0, t, 1.0,
                                                                window,
                                                            );
                                                        },
                                                    )
                                                    .size_full(),
                                                )
                                            },
                                        )
                                        .into_any_element()
                                } else if hovered_band.is_some() && hover_gen > 0 {
                                    div()
                                        .size_full()
                                        .with_animation(
                                            ("peq-hover-halo", hover_gen),
                                            motion::enter_animation(motion::DURATION_MICRO),
                                            move |container, t| {
                                                let payload = payload.clone();
                                                container.child(
                                                    canvas(
                                                        |_bounds, _window, _cx| (),
                                                        move |bounds: Bounds<Pixels>,
                                                              _state,
                                                              window,
                                                              _cx| {
                                                            payload.bounds_cell.set(bounds);
                                                            paint_advanced_response_chart(
                                                                bounds, &payload, 1.0, 1.0, t,
                                                                window,
                                                            );
                                                        },
                                                    )
                                                    .size_full(),
                                                )
                                            },
                                        )
                                        .into_any_element()
                                } else {
                                    canvas(
                                        |_bounds, _window, _cx| (),
                                        move |bounds: Bounds<Pixels>, _state, window, _cx| {
                                            payload.bounds_cell.set(bounds);
                                            paint_advanced_response_chart(
                                                bounds, &payload, 1.0, 1.0, 1.0, window,
                                            );
                                        },
                                    )
                                    .size_full()
                                    .into_any_element()
                                })
                                // Live anchored frequency/gain readout pill while dragging or hovering a handle
                                .when_some(cursor, |chart, (hz, readings)| {
                                    chart.child(render_cursor_tooltip(
                                        view.peq_chart_bounds.get(),
                                        hz,
                                        readings,
                                    ))
                                })
                                .when_some(drag_readout_pill, |chart, (x, y, hex, label)| {
                                    chart.child(
                                        div().absolute().left(px(x)).top(px(y)).child(
                                            div()
                                                .relative()
                                                .px(px(8.0))
                                                .py(px(3.0))
                                                .rounded(px(6.0))
                                                .bg(rgba(0x121316f2))
                                                .border_1()
                                                .border_color(rgba((hex << 8) | 0xaa))
                                                .whitespace_nowrap()
                                                .text_size(px(10.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_PRIMARY))
                                                .child(label)
                                                .with_animation(
                                                    pill_anim_key,
                                                    motion::enter_animation(motion::DURATION_MICRO),
                                                    |pill, t| {
                                                        pill.opacity(t).top(px(3.0 * (1.0 - t)))
                                                    },
                                                ),
                                        ),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(10.0))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .children(
                                    FREQ_GRID_TICKS
                                        .iter()
                                        .map(|&(_hz, label)| div().child(label)),
                                ),
                        ),
                ),
        )
}

/// Renders MOONDROP Website's signature 8-column vertical fader mixer strip (`B1..B8`)
/// in ReUI Zinc Dark styling with draggable vertical tracks & mouse-wheel numeric steppers.
fn render_vertical_eq_console(
    view: &MoondropAppView,
    bands: [PeqBand; RAYS_PEQ_BAND_COUNT],
    busy: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    div()
        .w_full()
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(10.0))
        .bg(rgb(palette::BG_TILE))
        .border_1()
        .border_color(rgb(palette::BORDER))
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
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_PRIMARY))
                        .child(s.peq_faders_title),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(palette::TEXT_MUTED))
                        .child(s.peq_faders_hint),
                ),
        )
        .child(div().w_full().flex().flex_row().gap(px(5.0)).children(
            bands.into_iter().enumerate().map(|(idx, band)| {
                let is_selected = view.peq_selected_band == Some(idx);
                let is_fader_dragging = view.peq_dragging_fader_band == Some(idx);
                let active_target = if is_selected { 1.0_f32 } else { 0.0_f32 };
                let disabled_band = band.filter_type == FilterType::Disabled;
                let gain_unused = matches!(
                    band.filter_type,
                    FilterType::Disabled | FilterType::LowPass | FilterType::HighPass
                );
                let band_hex = BAND_COLORS[idx % BAND_COLORS.len()];
                let fader_bounds = view.peq_fader_bounds[idx].clone();
                let gain_val = band.gain;
                let from_gain = view.peq_fader_gains_from[idx];
                let morph_gen = view.peq_curve_anim_gen;
                let morph_fader = morph_gen > 0
                    && view.peq_dragging_chart_band.is_none()
                    && view.peq_dragging_fader_band.is_none()
                    && (from_gain - gain_val).abs() > 0.01;

                div()
                    .id(SharedString::from(format!("peq-strip-{idx}")))
                    .flex_1()
                    .flex_basis(px(0.0))
                    .min_w(px(76.0))
                    .overflow_hidden()
                    .p(px(4.5))
                    .rounded(px(8.0))
                    .border_1()
                    .when(disabled_band, |el| el.opacity(0.55))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.peq_selected_band = Some(idx);
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_peq_band_context_menu(idx, ev.position, window, cx);
                        }),
                    )
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0))
                    // Strip Header: Band Number + Filter Type Pill
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(div().size(px(6.0)).rounded(px(99.0)).bg(rgb(band_hex)))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(palette::TEXT_PRIMARY))
                                            .child(format!("B{}", idx + 1)),
                                    ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("peq-strip-ft-{idx}")))
                                    .px(px(5.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .bg(rgb(palette::BG_ELEVATED))
                                    .border_1()
                                    .border_color(rgb(palette::BORDER))
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if disabled_band {
                                        rgb(palette::TEXT_MUTED)
                                    } else {
                                        rgb(band_hex)
                                    })
                                    .hover(|s| s.border_color(rgb(band_hex)))
                                    .active(|s| s.bg(rgb(palette::BG_PANEL)))
                                    .on_click(cx.listener(move |this, _ev, window, cx| {
                                        cx.stop_propagation();
                                        this.peq_selected_band = Some(idx);
                                        this.cycle_band_filter(idx, window, cx);
                                    }))
                                    .child(short_filter_code(band.filter_type)),
                            ),
                    )
                    // Interactive Vertical Gain Fader Track (52px tall, synchronized with FR curve morph)
                    .child(
                        div()
                            .id(SharedString::from(format!("peq-fader-{idx}")))
                            .w(px(30.0))
                            .h(px(52.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .when(!busy && !gain_unused, |el| {
                                el.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, event, window, cx| {
                                        cx.stop_propagation();
                                        this.begin_peq_fader_drag(idx, event, window, cx);
                                    }),
                                )
                                .on_mouse_move(cx.listener(|this, event, _w, cx| {
                                    this.update_peq_fader_drag(event, cx);
                                }))
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.end_peq_fader_drag(cx);
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.end_peq_fader_drag(cx);
                                    }),
                                )
                                .on_scroll(cx.listener(
                                    move |this, event, window, cx| {
                                        let dir = wheel_direction(event, window);
                                        if dir != 0 {
                                            cx.stop_propagation();
                                            this.peq_selected_band = Some(idx);
                                            this.nudge_band_gain(idx, dir as f32 * 0.5, window, cx);
                                        }
                                    },
                                ))
                            })
                            .child(if morph_fader {
                                div()
                                    .size_full()
                                    .with_animation(
                                        (
                                            "peq-fader-morph",
                                            morph_gen.wrapping_mul(16).wrapping_add(idx as u64),
                                        ),
                                        motion::enter_animation(motion::DURATION_POPOVER),
                                        move |slot, t| {
                                            let fb = fader_bounds.clone();
                                            let interp_gain =
                                                motion::lerp_f32(from_gain, gain_val, t);
                                            slot.child(
                                                canvas(
                                                    |_b, _w, _cx| (),
                                                    move |bounds: Bounds<Pixels>,
                                                          _s,
                                                          window,
                                                          _cx| {
                                                        fb.set(bounds);
                                                        paint_vertical_fader(
                                                            bounds,
                                                            interp_gain,
                                                            band_hex,
                                                            gain_unused,
                                                            is_selected,
                                                            false,
                                                            window,
                                                        );
                                                    },
                                                )
                                                .size_full(),
                                            )
                                        },
                                    )
                                    .into_any_element()
                            } else {
                                canvas(
                                    |_b, _w, _cx| (),
                                    move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                        fader_bounds.set(bounds);
                                        paint_vertical_fader(
                                            bounds,
                                            gain_val,
                                            band_hex,
                                            gain_unused,
                                            is_selected,
                                            is_fader_dragging,
                                            window,
                                        );
                                    },
                                )
                                .size_full()
                                .into_any_element()
                            }),
                    )
                    // Gain readout + wheel/click nudges
                    .child(render_strip_param_row(
                        SharedString::from(format!("peq-s-gain-{idx}")),
                        if gain_unused {
                            "—".to_string()
                        } else {
                            format!("{:+.1}", band.gain)
                        },
                        if gain_unused {
                            rgb(palette::TEXT_MUTED)
                        } else if band.gain > 0.05 {
                            rgb(band_hex)
                        } else if band.gain < -0.05 {
                            rgb(palette::WARNING)
                        } else {
                            rgb(palette::TEXT_PRIMARY)
                        },
                        busy || gain_unused,
                        move |this, dir, window, cx| {
                            this.peq_selected_band = Some(idx);
                            this.nudge_band_gain(idx, dir as f32 * 0.5, window, cx);
                        },
                        cx,
                    ))
                    // Frequency readout + wheel/click nudges
                    .child(render_strip_param_row(
                        SharedString::from(format!("peq-s-freq-{idx}")),
                        format_freq_hz(band.frequency),
                        rgb(palette::TEXT_SECONDARY),
                        busy,
                        move |this, dir, window, cx| {
                            this.peq_selected_band = Some(idx);
                            this.nudge_band_frequency(idx, dir, window, cx);
                        },
                        cx,
                    ))
                    // Q Factor readout + wheel/click nudges
                    .child(render_strip_param_row(
                        SharedString::from(format!("peq-s-q-{idx}")),
                        format!("Q {:.1}", band.q),
                        rgb(palette::TEXT_MUTED),
                        busy,
                        move |this, dir, window, cx| {
                            this.peq_selected_band = Some(idx);
                            this.nudge_band_q(idx, dir as f32 * 0.1, window, cx);
                        },
                        cx,
                    ))
                    .with_spring(
                        ("peq-strip-spring", idx),
                        SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                        move |card, emphasis| {
                            let t = emphasis.clamp(0.0, 1.0);
                            let bg = motion::lerp_rgb_alpha(
                                palette::BG_PANEL,
                                0xFF,
                                palette::BG_NAV_ACTIVE,
                                0xFF,
                                t,
                            );
                            let border = motion::lerp_rgb_alpha(
                                palette::BORDER_PANEL,
                                0xFF,
                                band_hex,
                                0x88,
                                t,
                            );
                            card.bg(bg).border_color(border)
                        },
                    )
            }),
        ))
}

fn render_strip_param_row(
    id: SharedString,
    value_text: String,
    value_color: gpui_kit::Rgba,
    disabled: bool,
    on_step: impl Fn(&mut MoondropAppView, i32, &mut Window, &mut Context<MoondropAppView>)
        + Clone
        + 'static,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let dec_fn = on_step.clone();
    let inc_fn = on_step.clone();
    let wheel_fn = on_step;

    div()
        .id(id.clone())
        .w_full()
        .px(px(3.0))
        .py(px(1.5))
        .rounded(px(5.0))
        .bg(rgb(palette::BG_TILE))
        .border_1()
        .border_color(rgb(palette::BORDER_PANEL))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(2.0))
        .when(!disabled, |el| {
            el.on_scroll(cx.listener(move |this, event, window, cx| {
                let dir = wheel_direction(event, window);
                if dir != 0 {
                    cx.stop_propagation();
                    wheel_fn(this, dir, window, cx);
                }
            }))
        })
        .child(
            div()
                .id(SharedString::from(format!("{id}-dec")))
                .w(px(14.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .text_color(rgb(palette::TEXT_MUTED))
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(palette::BG_HOVER))
                                .text_color(rgb(palette::TEXT_PRIMARY))
                        })
                        .active(|s| s.bg(rgb(palette::BG_PANEL)))
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            cx.stop_propagation();
                            dec_fn(this, -1, window, cx);
                        }))
                })
                .child("−"),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_center()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(value_text),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-inc")))
                .w(px(14.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .text_color(rgb(palette::TEXT_MUTED))
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(palette::BG_HOVER))
                                .text_color(rgb(palette::TEXT_PRIMARY))
                        })
                        .active(|s| s.bg(rgb(palette::BG_PANEL)))
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            cx.stop_propagation();
                            inc_fn(this, 1, window, cx);
                        }))
                })
                .child("+"),
        )
}

fn paint_vertical_fader(
    bounds: Bounds<Pixels>,
    gain_db: f32,
    accent_hex: u32,
    disabled: bool,
    selected: bool,
    pressed: bool,
    window: &mut Window,
) {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 4.0 || h <= 12.0 {
        return;
    }

    let pad_y = 8.0_f32;
    let track_h = (h - pad_y * 2.0).max(1.0);
    let track_w = 4.0_f32;
    let cx = bounds.origin.x.as_f32() + w / 2.0;
    let top = bounds.origin.y.as_f32() + pad_y;
    let zero_y = top + track_h * 0.5;

    // 0 dB center horizontal reference tick
    window.paint_quad(fill(
        Bounds::new(
            point(px(cx - 10.0), px(zero_y - 0.5)),
            size(px(20.0), px(1.0)),
        ),
        rgba(0x71717a66),
    ));

    // Vertical groove track
    window.paint_quad(
        fill(
            Bounds::new(
                point(px(cx - track_w / 2.0), px(top)),
                size(px(track_w), px(track_h)),
            ),
            rgb(palette::BG_HOVER),
        )
        .corner_radii(px(track_w / 2.0)),
    );

    if disabled {
        return;
    }

    let clamped = gain_db.clamp(-15.0, 15.0);
    let ny = (15.0 - clamped) / 30.0;
    let thumb_y = top + ny * track_h;

    // Glowing active fill between 0 dB center and thumb
    let fill_top = thumb_y.min(zero_y);
    let fill_h = (thumb_y - zero_y).abs();
    if fill_h >= 1.0 {
        window.paint_quad(
            fill(
                Bounds::new(
                    point(px(cx - track_w / 2.0), px(fill_top)),
                    size(px(track_w), px(fill_h)),
                ),
                rgb(accent_hex),
            )
            .corner_radii(px(track_w / 2.0)),
        );
    }

    // Thumb handle (tactile halo on press/select without scaling jitter)
    if pressed || selected {
        let glow_r = if pressed { 9.5_f32 } else { 8.0_f32 };
        let glow_alpha = if pressed { 0x66_u32 } else { 0x44_u32 };
        window.paint_quad(
            fill(
                Bounds::new(
                    point(px(cx - glow_r), px(thumb_y - glow_r)),
                    size(px(glow_r * 2.0), px(glow_r * 2.0)),
                ),
                rgba((accent_hex << 8) | glow_alpha),
            )
            .corner_radii(px(glow_r)),
        );
    }

    let thumb_r = if pressed { 5.2_f32 } else { 5.5_f32 };
    window.paint_quad(
        fill(
            Bounds::new(
                point(px(cx - thumb_r), px(thumb_y - thumb_r)),
                size(px(thumb_r * 2.0), px(thumb_r * 2.0)),
            ),
            rgb(0xfafafa),
        )
        .corner_radii(px(thumb_r)),
    );
}

fn paint_polyline(
    pts: &[Point<Pixels>],
    stroke_px: f32,
    color: gpui_kit::Rgba,
    dashed: bool,
    window: &mut Window,
) {
    if pts.len() < 2 {
        return;
    }
    if dashed {
        for pair in pts.windows(2).step_by(2) {
            let mut seg = PathBuilder::stroke(px(stroke_px));
            seg.move_to(pair[0]);
            seg.line_to(pair[1]);
            if let Ok(path) = seg.build() {
                window.paint_path(path, color);
            }
        }
    } else {
        let mut stroke = PathBuilder::stroke(px(stroke_px));
        stroke.move_to(pts[0]);
        for &pt in &pts[1..] {
            stroke.line_to(pt);
        }
        if let Ok(path) = stroke.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_advanced_response_chart(
    bounds: Bounds<Pixels>,
    payload: &ChartCurvesPayload,
    morph_t: f32,
    settle_t: f32,
    halo_t: f32,
    window: &mut Window,
) {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w <= 2.0 || h <= 2.0 || payload.freqs.len() < 2 {
        return;
    }

    let plot_w = (w - CHART_PAD_X * 2.0).max(1.0);
    let plot_h = (h - CHART_PAD_Y * 2.0).max(1.0);
    let left = bounds.origin.x.as_f32() + CHART_PAD_X;
    let top = bounds.origin.y.as_f32() + CHART_PAD_Y;

    let (min_db, max_db, db_ticks) = if payload.fr_mode {
        (FR_PLOT_MIN_DB, FR_PLOT_MAX_DB, FR_DB_GRID_TICKS)
    } else {
        (PEQ_PLOT_MIN_DB, PEQ_PLOT_MAX_DB, DB_GRID_TICKS)
    };

    let to_pt = |hz: f64, db: f32| {
        let nx = freq_to_normalized_x(hz);
        let ny = db_to_normalized_y_in_range(db, min_db, max_db);
        point(px(left + nx * plot_w), px(top + ny * plot_h))
    };

    // 1. Hairline horizontal dB grid lines
    for &db in db_ticks {
        let ny = db_to_normalized_y_in_range(db, min_db, max_db);
        let y = top + ny * plot_h;
        let is_zero = db == 0.0;
        let color = if is_zero {
            rgba(0x71717a66)
        } else {
            rgba(0x27272a99)
        };
        window.paint_quad(fill(
            Bounds::new(
                point(px(left), px(y)),
                size(px(plot_w), px(if is_zero { 1.25 } else { 1.0 })),
            ),
            color,
        ));
    }

    // 2. Hairline vertical log-frequency grid lines
    for &(hz, _) in FREQ_GRID_TICKS {
        let nx = freq_to_normalized_x(hz);
        let x = left + nx * plot_w;
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(top)), size(px(1.0), px(plot_h))),
            rgba(0x27272a77),
        ));
    }

    // 3. Selected band vertical guide crosshair
    if let Some(sel) = payload.selected_band {
        if let Some(band) = payload.bands.get(sel) {
            let nx = freq_to_normalized_x(band.frequency as f64);
            let x = left + nx * plot_w;
            let band_hex = BAND_COLORS[sel % BAND_COLORS.len()];
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(top)), size(px(1.2), px(plot_h))),
                rgba((band_hex << 8) | 0x55),
            ));
        }
    }

    let blended_delta =
        motion::lerp_curve_db(&payload.from_peq_delta_db, &payload.peq_delta_db, morph_t);
    let primary_curve_db = if payload.fr_mode {
        combine_fr_with_peq_db(&payload.stock_fr_db, &blended_delta)
    } else {
        blended_delta.clone()
    };

    // 4. Individual per-band bell curves
    if payload.show_band_curves && !payload.per_band_curves.is_empty() {
        for (idx, band_curve) in payload.per_band_curves.iter().enumerate() {
            if band_curve.len() != payload.freqs.len() {
                continue;
            }
            let is_sel = payload.selected_band == Some(idx);
            let hex = BAND_COLORS[idx % BAND_COLORS.len()];
            let alpha = if is_sel { 0x99 } else { 0x33 };
            let band_pts: Vec<_> = payload
                .freqs
                .iter()
                .zip(band_curve.iter())
                .map(|(&hz, &db)| to_pt(hz, db))
                .collect();
            paint_polyline(
                &band_pts,
                if is_sel { 1.5 } else { 1.0 },
                rgba((hex << 8) | alpha),
                false,
                window,
            );
        }
    }

    // 5. Original MOONDROP Rays Stock FR line
    if payload.fr_mode && payload.show_original && payload.stock_fr_db.len() == payload.freqs.len()
    {
        let stock_pts: Vec<_> = payload
            .freqs
            .iter()
            .zip(payload.stock_fr_db.iter())
            .map(|(&hz, &db)| to_pt(hz, db))
            .collect();
        paint_polyline(&stock_pts, 1.5, rgba(0xa1a1aacc), false, window);
    }

    // 6. Target Curve dashed overlay (smoothly morphed when switching targets)
    if payload.fr_mode && payload.show_target {
        if let Some(ref target_db) = payload.target_fr_db {
            let morphed_target = if let Some(ref from_target) = payload.from_target_fr_db {
                motion::lerp_curve_db(from_target, target_db, morph_t)
            } else {
                target_db.clone()
            };
            if morphed_target.len() == payload.freqs.len() {
                let target_pts: Vec<_> = payload
                    .freqs
                    .iter()
                    .zip(morphed_target.iter())
                    .map(|(&hz, &db)| to_pt(hz, db))
                    .collect();
                paint_polyline(&target_pts, 1.7, rgba(0x34d399dd), true, window);
            }
        }
    }

    // 7. Optional PEQ Delta overlay in FR mode
    if payload.fr_mode && payload.show_delta && blended_delta.len() == payload.freqs.len() {
        let delta_pts: Vec<_> = payload
            .freqs
            .iter()
            .zip(blended_delta.iter())
            .map(|(&hz, &db)| to_pt(hz, db))
            .collect();
        paint_polyline(&delta_pts, 1.4, rgba(0xfbbf24cc), false, window);
    }

    // 8. Primary Equalized Curve (amber tint when comparing Flat B, calibrated blue for Custom A)
    if payload.show_equalized && primary_curve_db.len() == payload.freqs.len() {
        let zero_y = top + db_to_normalized_y_in_range(0.0, min_db, max_db) * plot_h;
        let eq_pts: Vec<_> = payload
            .freqs
            .iter()
            .zip(primary_curve_db.iter())
            .map(|(&hz, &db)| to_pt(hz, db))
            .collect();

        let mut area = PathBuilder::fill();
        area.move_to(point(eq_pts[0].x, px(zero_y)));
        for &pt in &eq_pts {
            area.line_to(pt);
        }
        area.line_to(point(eq_pts[eq_pts.len() - 1].x, px(zero_y)));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(
                path,
                if payload.comparing_flat {
                    rgba(0xf5a52414)
                } else {
                    rgba(0x22d3ee1c)
                },
            );
        }

        paint_polyline(
            &eq_pts,
            2.3,
            if payload.comparing_flat {
                rgb(palette::WARNING)
            } else {
                rgb(palette::ACCENT)
            },
            payload.comparing_flat,
            window,
        );
    }

    // 8.5. Live Drag Horizontal + Vertical Precision Crosshair
    if let Some(drag_idx) = payload.dragging_band {
        if let Some(band) = payload.bands.get(drag_idx) {
            let db = sample_log_curve_at(&primary_curve_db, band.frequency as f64);
            let center = to_pt(band.frequency as f64, db);
            let hex = BAND_COLORS[drag_idx % BAND_COLORS.len()];
            // Horizontal crosshair hairline
            window.paint_quad(fill(
                Bounds::new(
                    point(px(left), px(center.y.as_f32() - 0.5)),
                    size(px(plot_w), px(1.0)),
                ),
                rgba((hex << 8) | 0x44),
            ));
            // Vertical crosshair hairline
            window.paint_quad(fill(
                Bounds::new(
                    point(px(center.x.as_f32() - 0.5), px(top)),
                    size(px(1.0), px(plot_h)),
                ),
                rgba((hex << 8) | 0x66),
            ));
        }
    }

    // 8.75. Hover guide line with a dot on every visible line
    if let Some((hz, readings)) = &payload.cursor {
        let x = to_pt(*hz, 0.0).x;
        window.paint_quad(fill(
            Bounds::new(point(x - px(0.5), px(top)), size(px(1.0), px(plot_h))),
            rgba(0xa1a1aa99),
        ));
        // First reading last, so the equalized dot stays on top where lines overlap.
        for reading in readings.iter().rev() {
            let center = to_pt(*hz, reading.db);
            for (radius, color) in [(5.0, palette::BG_APP), (3.5, reading.color)] {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(center.x - px(radius), center.y - px(radius)),
                            size(px(radius * 2.0), px(radius * 2.0)),
                        ),
                        rgb(color),
                    )
                    .corner_radii(px(radius)),
                );
            }
        }
    }

    // 9. Interactive Draggable Band Nodes (B1..B8) with smooth hover/drag halo & release settle
    for (idx, band) in payload.bands.iter().enumerate() {
        if band.filter_type == FilterType::Disabled {
            continue;
        }
        let db = sample_log_curve_at(&primary_curve_db, band.frequency as f64);
        let center = to_pt(band.frequency as f64, db);
        let is_sel = payload.selected_band == Some(idx);
        let is_hover = payload.hovered_band == Some(idx);
        let is_drag = payload.dragging_band == Some(idx);
        let is_settling = payload.settle_band == Some(idx) && settle_t < 0.999;
        let hex = BAND_COLORS[idx % BAND_COLORS.len()];

        let (halo_r, halo_alpha) = if is_drag {
            (
                motion::lerp_f32(9.0, 13.5, halo_t),
                motion::lerp_f32(0x55 as f32, 0x66 as f32, halo_t).round() as u32,
            )
        } else if is_settling {
            (
                motion::lerp_f32(13.5, 9.0, settle_t),
                motion::lerp_f32(0x66 as f32, 0x55 as f32, settle_t).round() as u32,
            )
        } else if is_hover {
            let base_r = if is_sel { 9.0 } else { 5.5 };
            let base_a = if is_sel { 0x55 as f32 } else { 0x26 as f32 };
            (
                motion::lerp_f32(base_r, 11.0, halo_t),
                motion::lerp_f32(base_a, 0x58 as f32, halo_t).round() as u32,
            )
        } else if is_sel {
            (9.0_f32, 0x55_u32)
        } else {
            (5.5_f32, 0x26_u32)
        };

        window.paint_quad(
            fill(
                Bounds::new(
                    point(
                        px(center.x.as_f32() - halo_r),
                        px(center.y.as_f32() - halo_r),
                    ),
                    size(px(halo_r * 2.0), px(halo_r * 2.0)),
                ),
                rgba((hex << 8) | halo_alpha),
            )
            .corner_radii(px(halo_r)),
        );

        let r = if is_drag {
            motion::lerp_f32(5.0, 6.0, halo_t)
        } else if is_settling {
            motion::lerp_f32(6.0, 5.0, settle_t)
        } else if is_hover {
            motion::lerp_f32(if is_sel { 5.0 } else { 3.6 }, 5.2, halo_t)
        } else if is_sel {
            5.0_f32
        } else {
            3.6_f32
        };
        window.paint_quad(
            fill(
                Bounds::new(
                    point(px(center.x.as_f32() - r), px(center.y.as_f32() - r)),
                    size(px(r * 2.0), px(r * 2.0)),
                ),
                rgb(hex),
            )
            .corner_radii(px(r)),
        );
    }
}

fn render_pre_gain_and_save_card(
    view: &MoondropAppView,
    busy: bool,
    pre_gain_db: f32,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let recommended_pre = calculate_auto_pre_gain_db(&view.peq_bands);

    div()
        .w_full()
        .px(px(14.0))
        .py(px(9.0))
        .rounded(px(10.0))
        .bg(rgb(palette::BG_TILE))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(116.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.peq_pre_gain_title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(format!("{}: {recommended_pre:.1} dB", s.peq_auto)),
                        ),
                )
                .child(
                    Button::new("peq-pre-gain-dec")
                        .secondary()
                        .xsmall()
                        .disabled(busy)
                        .label("-0.5")
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.nudge_pre_gain(-0.5, window, cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.0))
                        .child(Slider::new(&view.peq_pre_gain_slider).disabled(busy)),
                )
                .child(
                    Button::new("peq-pre-gain-inc")
                        .secondary()
                        .xsmall()
                        .disabled(busy)
                        .label("+0.5")
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.nudge_pre_gain(0.5, window, cx);
                        })),
                )
                .child(
                    div()
                        .w(px(68.0))
                        .text_right()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if pre_gain_db > 0.0 {
                            rgb(palette::DANGER)
                        } else if pre_gain_db < 0.0 {
                            rgb(palette::WARNING)
                        } else {
                            rgb(palette::TEXT_SECONDARY)
                        })
                        .child(format_db(pre_gain_db)),
                )
                .child(
                    Button::new("peq-pre-gain-auto")
                        .secondary()
                        .xsmall()
                        .disabled(busy)
                        .label(s.peq_auto)
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.apply_auto_pre_gain(window, cx);
                        })),
                )
                .child(
                    Button::new("peq-pre-gain-zero")
                        .ghost()
                        .xsmall()
                        .disabled(busy)
                        .label("0 dB")
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.zero_pre_gain(window, cx);
                        })),
                ),
        )
        .child(
            div()
                .w_full()
                .pt(px(6.0))
                .border_t_1()
                .border_color(rgb(palette::BORDER_SUBTLE))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(s.peq_backup_label),
                        )
                        .child(
                            Button::new("peq-export-backup-json")
                                .secondary()
                                .xsmall()
                                .label(s.peq_export_json)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.export_backup_via_dialog(window, cx);
                                })),
                        )
                        .child(
                            Button::new("peq-import-backup-json")
                                .secondary()
                                .xsmall()
                                .label(s.peq_import_json)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.import_backup_via_dialog(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(180.0))
                                .child(Input::new(&view.peq_preset_name_input).xsmall()),
                        )
                        .child(
                            Button::new("peq-save-custom-preset")
                                .secondary()
                                .xsmall()
                                .disabled(view.peq_ab.is_comparing_flat())
                                .label(s.peq_save_preset)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.save_current_peq_as_preset(window, cx);
                                })),
                        ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_cursor_maps_back_to_the_frequency_under_the_pointer() {
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(716.0), px(160.0)));
        for hz in [20.0, 459.0, 3_500.0, 20_000.0] {
            let x = 100.0 + CHART_PAD_X + freq_to_normalized_x(hz) * 700.0;
            // Stay a hair inside the plot so rounding cannot push the ends out.
            let found = chart_cursor_freq_hz(bounds, px(x.clamp(108.01, 807.99))).unwrap();
            assert!((found / hz - 1.0).abs() < 0.001, "{hz} -> {found}");
        }
        assert_eq!(chart_cursor_freq_hz(bounds, px(101.0)), None);
        assert_eq!(chart_cursor_freq_hz(bounds, px(815.0)), None);
        assert_eq!(chart_cursor_freq_hz(Bounds::default(), px(0.0)), None);
        assert_eq!(format_cursor_freq(459.2), "459 Hz");
        assert_eq!(format_cursor_freq(2_350.0), "2.35 kHz");
    }

    #[test]
    fn log_spaced_frequencies_spans_20_to_20000_monotonically() {
        assert!(log_spaced_frequencies(0).is_empty());
        assert_eq!(log_spaced_frequencies(1), vec![20.0]);

        let freqs = log_spaced_frequencies(PEQ_CURVE_POINTS);
        assert_eq!(freqs.len(), 64);
        assert_eq!(freqs[0], 20.0);
        assert_eq!(freqs[63], 20_000.0);
        for pair in freqs.windows(2) {
            assert!(
                pair[1] > pair[0],
                "expected strictly increasing frequencies"
            );
        }
        let mid = freqs[31];
        assert!(mid > 500.0 && mid < 800.0, "unexpected log midpoint {mid}");
    }

    #[test]
    fn normalized_curve_coordinates_map_log_freq_and_db_bounds() {
        assert!((freq_to_normalized_x(20.0) - 0.0).abs() < 1e-5);
        assert!((freq_to_normalized_x(20_000.0) - 1.0).abs() < 1e-5);
        assert!((freq_to_normalized_x(200.0) - (1.0 / 3.0)).abs() < 1e-4);
        assert!((freq_to_normalized_x(2_000.0) - (2.0 / 3.0)).abs() < 1e-4);
        assert_eq!(freq_to_normalized_x(f64::NAN), 0.0);

        // Inverse mapping round-trips cleanly
        assert_eq!(normalized_x_to_freq_hz(0.0), 20);
        assert_eq!(normalized_x_to_freq_hz(1.0), 20_000);
        assert!((normalized_x_to_freq_hz(1.0 / 3.0) as i32 - 200).abs() <= 5);
        assert!((normalized_x_to_freq_hz(2.0 / 3.0) as i32 - 2000).abs() <= 25);

        assert!((db_to_normalized_y(12.0) - 0.0).abs() < 1e-5);
        assert!((db_to_normalized_y(0.0) - 0.5).abs() < 1e-5);
        assert!((db_to_normalized_y(-12.0) - 1.0).abs() < 1e-5);
        assert_eq!(db_to_normalized_y(30.0), 0.0);
        assert_eq!(db_to_normalized_y(-30.0), 1.0);
        assert_eq!(db_to_normalized_y(f32::NAN), 0.5);

        assert!((db_to_normalized_y_in_range(20.0, -15.0, 20.0) - 0.0).abs() < 1e-5);
        assert!((db_to_normalized_y_in_range(-15.0, -15.0, 20.0) - 1.0).abs() < 1e-5);
        assert_eq!(
            combine_fr_with_peq_db(&[2.0, 4.0], &[1.0, -1.5]),
            vec![3.0, 2.5]
        );
    }

    #[test]
    fn filter_type_cycle_visits_all_six_types_and_wraps() {
        let mut ft = FilterType::Peaking;
        let mut visited = vec![ft];
        for _ in 0..6 {
            ft = next_filter_type(ft);
            visited.push(ft);
        }
        assert_eq!(
            visited,
            vec![
                FilterType::Peaking,
                FilterType::LowShelf,
                FilterType::HighShelf,
                FilterType::LowPass,
                FilterType::HighPass,
                FilterType::Disabled,
                FilterType::Peaking,
            ]
        );
    }

    #[test]
    fn band_step_and_clamp_helpers_respect_dsp_limits() {
        assert_eq!(step_band_frequency(20, -5), 20);
        assert_eq!(step_band_frequency(20, 1), 25);
        assert_eq!(step_band_frequency(100, 1), 110);
        assert_eq!(step_band_frequency(100, -1), 95);
        assert_eq!(step_band_frequency(1_000, 1), 1_050);
        assert_eq!(step_band_frequency(20_000, 3), 20_000);

        assert_eq!(step_band_q(0.1, -0.5), 0.1);
        assert_eq!(step_band_q(0.7, 0.1), 0.8);
        assert_eq!(step_band_q(20.0, 1.0), 20.0);
        assert_eq!(step_band_q(f32::NAN, 0.1), 0.8);

        assert_eq!(step_band_gain(-15.0, -1.0), -15.0);
        assert_eq!(step_band_gain(15.0, 1.0), 15.0);
        assert_eq!(step_band_gain(-0.5, 0.5), 0.0);
        assert_eq!(step_band_gain(f32::INFINITY, 0.5), 0.5);

        assert_eq!(clamp_pre_gain_db(-20.0), -12.0);
        assert_eq!(clamp_pre_gain_db(20.0), 12.0);
        assert_eq!(clamp_pre_gain_db(f32::NAN), 0.0);

        assert_eq!(format_freq_hz(64), "64 Hz");
        assert_eq!(format_freq_hz(1_000), "1 kHz");
        assert_eq!(format_freq_hz(1_050), "1.05 kHz");
        assert_eq!(format_freq_hz(1_100), "1.1 kHz");
        assert_eq!(format_freq_hz(2_500), "2.5 kHz");
        assert_eq!(format_freq_hz(8_250), "8.25 kHz");
        assert_eq!(format_freq_hz(10_000), "10 kHz");
        assert_eq!(format_freq_hz(20_000), "20 kHz");
    }
}
