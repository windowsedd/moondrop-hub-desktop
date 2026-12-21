use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

/// Sample rate used by Moondrop Rays DSP for biquad PEQ filter coefficients.
pub const PEQ_SAMPLE_RATE_HZ: f64 = 96_000.0;

/// Number of parametric EQ bands supported by Moondrop Rays.
pub const RAYS_PEQ_BAND_COUNT: usize = 8;

/// Preset index representing Custom PEQ on Moondrop Rays.
pub const RAYS_PEQ_INDEX: u8 = 7;

const RAYS_FR_CURVES_JSON: &str = include_str!("../assets/rays-fr-curves.json");

/// A 64-point log-spaced Frequency Response (FR) or Target curve normalized at 500 Hz = 0 dB.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FrCurve {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub points_db: Vec<f32>,
}

/// Loads all bundled MOONDROP Rays B&K 5128 stock FR and official target curves.
pub fn bundled_fr_curves() -> Vec<FrCurve> {
    serde_json::from_str::<Vec<FrCurve>>(RAYS_FR_CURVES_JSON).unwrap_or_default()
}

/// Returns the 64-point B&K 5128 stock FR curve (`points_db` normalized to 500 Hz = 0 dB) for MOONDROP Rays.
pub fn rays_stock_fr_db() -> Vec<f32> {
    bundled_fr_curves()
        .into_iter()
        .find(|c| c.kind == "original")
        .map(|c| c.points_db)
        .unwrap_or_else(|| vec![0.0; 64])
}

/// Returns the selectable Target FR curves (`VDSF 5128`, `Harman 2024`, `JM-1 DF`, `Diffuse Field`).
pub fn target_fr_curves() -> Vec<FrCurve> {
    bundled_fr_curves()
        .into_iter()
        .filter(|c| c.kind == "target")
        .collect()
}

const Q30_SCALE: f64 = 1_073_741_824.0; // 2^30
const Q8_SCALE: f32 = 256.0;

const OP_WRITE: u8 = 0x01;
const OP_READ: u8 = 0x80;
const CMD_EQ_UPDATE: u8 = 0x09;
const CMD_EQ_COEFF: u8 = 0x0A;

const EQ_UPDATE_WRITE_PAYLOAD_LEN: u8 = 33;
const EQ_UPDATE_REPLY_PARAMS_OFFSET: usize = 27;

/// Supported parametric EQ biquad filter types (wire values match Moondrop firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum FilterType {
    Disabled = 0,
    LowShelf = 1,
    Peaking = 2,
    HighShelf = 3,
    LowPass = 4,
    HighPass = 5,
}

impl FilterType {
    /// Decodes a firmware wire byte into a `FilterType` (unknown values default to `Peaking`).
    pub fn from_wire(value: u8) -> Self {
        match value {
            0 => Self::Disabled,
            1 => Self::LowShelf,
            2 => Self::Peaking,
            3 => Self::HighShelf,
            4 => Self::LowPass,
            5 => Self::HighPass,
            _ => Self::Peaking,
        }
    }

    /// Encodes this `FilterType` into its firmware wire byte.
    pub fn to_wire(self) -> u8 {
        self as u8
    }

    /// Human-readable short label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Off",
            Self::LowShelf => "Low Shelf",
            Self::Peaking => "Peaking",
            Self::HighShelf => "High Shelf",
            Self::LowPass => "Low Pass",
            Self::HighPass => "High Pass",
        }
    }
}

/// Parameters for a single parametric EQ band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PeqBand {
    pub frequency: u16,
    pub q: f32,
    pub gain: f32,
    pub filter_type: FilterType,
}

impl PeqBand {
    /// Clamps frequency, Q, and gain into safe DSP bounds and replaces non-finite floats.
    pub fn sanitized(&self) -> Self {
        let frequency = self.frequency.clamp(20, 20_000);
        let q = if self.q.is_finite() {
            self.q.clamp(0.1, 20.0)
        } else {
            0.7
        };
        let gain = if self.gain.is_finite() {
            self.gain.clamp(-15.0, 15.0)
        } else {
            0.0
        };
        Self {
            frequency,
            q,
            gain,
            filter_type: self.filter_type,
        }
    }
}

/// Returns 8 flat (0.0 dB) peaking bands spanning standard octave center frequencies.
pub fn default_flat_bands() -> [PeqBand; RAYS_PEQ_BAND_COUNT] {
    const DEFAULT_FREQS: [u16; RAYS_PEQ_BAND_COUNT] = [32, 64, 125, 250, 500, 1000, 4000, 8000];
    DEFAULT_FREQS.map(|frequency| PeqBand {
        frequency,
        q: 0.7,
        gain: 0.0,
        filter_type: FilterType::Peaking,
    })
}

/// Normalized floating-point biquad transfer function coefficients `([b0, b1, b2], [1.0, a1, a2])`.
fn compute_biquad_f64(band: &PeqBand) -> ([f64; 3], [f64; 3]) {
    let clean = band.sanitized();
    let freq = clean.frequency as f64;
    let gain = clean.gain as f64;
    let q = clean.q as f64;

    let w0 = 2.0 * PI * freq / PEQ_SAMPLE_RATE_HZ;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();

    match clean.filter_type {
        FilterType::Disabled => ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        FilterType::LowShelf => {
            let big_a = 10_f64.powf(gain / 40.0);
            let shelf_radicand = ((big_a + 1.0 / big_a) * (1.0 / q - 1.0) + 2.0).max(0.0);
            let alpha = (sin_w0 / 2.0) * shelf_radicand.sqrt();
            let two_sqrt_a_alpha = 2.0 * big_a.sqrt() * alpha;
            let a0 = (big_a + 1.0) + (big_a - 1.0) * cos_w0 + two_sqrt_a_alpha;

            let b0 = big_a * ((big_a + 1.0) - (big_a - 1.0) * cos_w0 + two_sqrt_a_alpha) / a0;
            let b1 = 2.0 * big_a * ((big_a - 1.0) - (big_a + 1.0) * cos_w0) / a0;
            let b2 = big_a * ((big_a + 1.0) - (big_a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0;
            let a1 = -2.0 * ((big_a - 1.0) + (big_a + 1.0) * cos_w0) / a0;
            let a2 = ((big_a + 1.0) + (big_a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0;
            ([b0, b1, b2], [1.0, a1, a2])
        }
        FilterType::Peaking => {
            let big_a = 10_f64.powf(gain / 40.0);
            let alpha = sin_w0 / (2.0 * q);
            let a0 = 1.0 + alpha / big_a;

            let b0 = (1.0 + alpha * big_a) / a0;
            let b1 = (-2.0 * cos_w0) / a0;
            let b2 = (1.0 - alpha * big_a) / a0;
            let a1 = (-2.0 * cos_w0) / a0;
            let a2 = (1.0 - alpha / big_a) / a0;
            ([b0, b1, b2], [1.0, a1, a2])
        }
        FilterType::HighShelf => {
            let big_a = 10_f64.powf(gain / 40.0);
            let shelf_radicand = ((big_a + 1.0 / big_a) * (1.0 / q - 1.0) + 2.0).max(0.0);
            let alpha = (sin_w0 / 2.0) * shelf_radicand.sqrt();
            let two_sqrt_a_alpha = 2.0 * big_a.sqrt() * alpha;
            let a0 = (big_a + 1.0) - (big_a - 1.0) * cos_w0 + two_sqrt_a_alpha;

            let b0 = big_a * ((big_a + 1.0) + (big_a - 1.0) * cos_w0 + two_sqrt_a_alpha) / a0;
            let b1 = -2.0 * big_a * ((big_a - 1.0) + (big_a + 1.0) * cos_w0) / a0;
            let b2 = big_a * ((big_a + 1.0) + (big_a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0;
            let a1 = 2.0 * ((big_a - 1.0) - (big_a + 1.0) * cos_w0) / a0;
            let a2 = ((big_a + 1.0) - (big_a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0;
            ([b0, b1, b2], [1.0, a1, a2])
        }
        FilterType::LowPass => {
            let alpha = sin_w0 / (2.0 * q);
            let a0 = 1.0 + alpha;

            let b0 = ((1.0 - cos_w0) / 2.0) / a0;
            let b1 = (1.0 - cos_w0) / a0;
            let b2 = ((1.0 - cos_w0) / 2.0) / a0;
            let a1 = (-2.0 * cos_w0) / a0;
            let a2 = (1.0 - alpha) / a0;
            ([b0, b1, b2], [1.0, a1, a2])
        }
        FilterType::HighPass => {
            let alpha = sin_w0 / (2.0 * q);
            let a0 = 1.0 + alpha;

            let b0 = ((1.0 + cos_w0) / 2.0) / a0;
            let b1 = (-1.0 - cos_w0) / a0;
            let b2 = ((1.0 + cos_w0) / 2.0) / a0;
            let a1 = (-2.0 * cos_w0) / a0;
            let a2 = (1.0 - alpha) / a0;
            ([b0, b1, b2], [1.0, a1, a2])
        }
    }
}

fn to_q30(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    (value * Q30_SCALE)
        .round()
        .clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

fn encode_q8(value: f32) -> i16 {
    if !value.is_finite() {
        return 0;
    }
    (value * Q8_SCALE)
        .round()
        .clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

fn decode_q8(raw: i16) -> f32 {
    (raw as f32) / Q8_SCALE
}

/// Computes the 5 Q30 biquad coefficients `[b0, b1, b2, -a1, -a2]` expected by Moondrop Rays.
/// Returns `[0; 5]` when `band.filter_type == FilterType::Disabled`.
pub fn compute_biquad_q30(band: &PeqBand) -> [i32; 5] {
    if band.filter_type == FilterType::Disabled {
        return [0, 0, 0, 0, 0];
    }
    let (b, a) = compute_biquad_f64(band);
    [
        to_q30(b[0]),
        to_q30(b[1]),
        to_q30(b[2]),
        to_q30(a[1]).saturating_neg(),
        to_q30(a[2]).saturating_neg(),
    ]
}

/// Encodes the 5 Q30 biquad coefficients as 20 little-endian bytes.
pub fn encode_biquad_bytes(band: &PeqBand) -> [u8; 20] {
    let coeffs = compute_biquad_q30(band);
    let mut out = [0u8; 20];
    for (idx, coeff) in coeffs.iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&coeff.to_le_bytes());
    }
    out
}

/// Builds the 36-byte `EQ_UPDATE` write command (`[0x01, 0x09, 33, ...33B]`) for a single band.
pub fn build_eq_update_write_cmd(band_idx: u8, band: &PeqBand, peq_index: u8) -> Vec<u8> {
    let clean = band.sanitized();
    let coeffs = encode_biquad_bytes(&clean);
    let mut cmd = vec![0u8; 3 + EQ_UPDATE_WRITE_PAYLOAD_LEN as usize];
    cmd[0] = OP_WRITE;
    cmd[1] = CMD_EQ_UPDATE;
    cmd[2] = EQ_UPDATE_WRITE_PAYLOAD_LEN;
    cmd[3] = 0; // EQ bank index
    cmd[4] = band_idx;
    cmd[5] = 0;
    cmd[6] = 0;
    cmd[7..27].copy_from_slice(&coeffs);
    cmd[27..29].copy_from_slice(&clean.frequency.to_le_bytes());
    cmd[29..31].copy_from_slice(&encode_q8(clean.q).to_le_bytes());
    cmd[31..33].copy_from_slice(&encode_q8(clean.gain).to_le_bytes());
    cmd[33] = clean.filter_type.to_wire();
    cmd[34] = 0;
    cmd[35] = peq_index;
    cmd
}

/// Builds the 5-byte `EQ_UPDATE` read command (`[0x80, 0x09, 2, 0, band_idx]`).
pub fn build_eq_update_read_cmd(band_idx: u8) -> [u8; 5] {
    [OP_READ, CMD_EQ_UPDATE, 2, 0, band_idx]
}

/// Decodes a `PeqBand` from an `EQ_UPDATE` reply buffer (parameters at byte offsets `27..34`).
pub fn decode_eq_update_reply(reply: &[u8]) -> Option<PeqBand> {
    if reply.len() < EQ_UPDATE_REPLY_PARAMS_OFFSET + 7 {
        return None;
    }
    let off = EQ_UPDATE_REPLY_PARAMS_OFFSET;
    let frequency = u16::from_le_bytes([reply[off], reply[off + 1]]);
    let q_raw = i16::from_le_bytes([reply[off + 2], reply[off + 3]]);
    let gain_raw = i16::from_le_bytes([reply[off + 4], reply[off + 5]]);
    let filter_type = FilterType::from_wire(reply[off + 6]);

    Some(
        PeqBand {
            frequency,
            q: decode_q8(q_raw),
            gain: decode_q8(gain_raw),
            filter_type,
        }
        .sanitized(),
    )
}

/// Builds the 7-byte `EQ_COEFF` enable-all command (`[0x01, 0x0A, 4, 0, 0, 0xFF, 0xFF]`).
pub fn build_enable_all_peq_cmd() -> [u8; 7] {
    [OP_WRITE, CMD_EQ_COEFF, 4, 0, 0, 0xFF, 0xFF]
}

/// Evaluates the combined magnitude response (in dB) of `bands` plus `pre_gain_db` at each frequency.
pub fn evaluate_response_curve_db(
    bands: &[PeqBand],
    pre_gain_db: f32,
    frequencies: &[f64],
) -> Vec<f32> {
    let base_gain = if pre_gain_db.is_finite() {
        pre_gain_db as f64
    } else {
        0.0
    };

    let active_biquads: Vec<([f64; 3], [f64; 3])> = bands
        .iter()
        .filter(|b| b.filter_type != FilterType::Disabled)
        .map(compute_biquad_f64)
        .collect();

    frequencies
        .iter()
        .map(|&freq| {
            let mut total_db = base_gain;
            if freq.is_finite() && freq > 0.0 {
                let w = 2.0 * PI * freq / PEQ_SAMPLE_RATE_HZ;
                let cos_w = w.cos();
                let sin_w = w.sin();
                let cos_2w = (2.0 * w).cos();
                let sin_2w = (2.0 * w).sin();

                for &(b, a) in &active_biquads {
                    let num_re = b[0] + b[1] * cos_w + b[2] * cos_2w;
                    let num_im = -b[1] * sin_w - b[2] * sin_2w;
                    let den_re = a[0] + a[1] * cos_w + a[2] * cos_2w;
                    let den_im = -a[1] * sin_w - a[2] * sin_2w;

                    let num_sq = num_re * num_re + num_im * num_im;
                    let den_sq = (den_re * den_re + den_im * den_im).max(1e-30);
                    let mag_sq = (num_sq / den_sq).max(1e-12);
                    total_db += 10.0 * mag_sq.log10();
                }
            }
            total_db as f32
        })
        .collect()
}

/// Computes the automatic negative Pre-Gain (in dB, always `<= 0.0`) needed to prevent digital
/// clipping for a set of PEQ bands, matching MOONDROP Hub's `calculatePregain(curve, 0.5)`.
pub fn calculate_auto_pre_gain_db(bands: &[PeqBand]) -> f32 {
    let active_has_boost = bands
        .iter()
        .any(|b| b.filter_type != FilterType::Disabled && b.gain.is_finite() && b.gain > 0.0);
    if !active_has_boost {
        return 0.0;
    }
    const SAMPLE_COUNT: usize = 128;
    let log_min = 20.0_f64.ln();
    let log_max = 20_000.0_f64.ln();
    let freqs: Vec<f64> = (0..SAMPLE_COUNT)
        .map(|i| {
            let frac = i as f64 / (SAMPLE_COUNT - 1) as f64;
            (log_min + (log_max - log_min) * frac).exp()
        })
        .collect();
    let curve = evaluate_response_curve_db(bands, 0.0, &freqs);
    let max_peak = curve
        .into_iter()
        .filter(|v| v.is_finite())
        .fold(0.0_f32, f32::max);
    if max_peak <= 0.0 {
        0.0
    } else {
        let raw = -(max_peak + 0.5);
        ((raw * 10.0).round() / 10.0).clamp(-18.0, 0.0)
    }
}

/// Pure-Rust 8-band AutoEQ optimizer: fits `[PeqBand; 8]` so `stock_fr_db + peq ≈ target_fr_db`
/// over the primary tonal range (`20 Hz – 8 kHz`, matching MOONDROP Hub's AutoEQ strategy).
pub fn auto_eq_to_target(
    stock_fr_db: &[f32],
    target_fr_db: &[f32],
    freqs: &[f64],
) -> [PeqBand; RAYS_PEQ_BAND_COUNT] {
    let mut bands = default_flat_bands();
    for b in &mut bands {
        b.filter_type = FilterType::Peaking;
        b.gain = 0.0;
        b.q = 1.0;
    }

    let n = freqs.len();
    if n < 8 || stock_fr_db.len() != n || target_fr_db.len() != n {
        return bands;
    }

    // Weight 20 Hz..6 kHz at 1.0, 6..10 kHz at 0.35, >10 kHz at 0.08 (avoid chasing coupler nulls)
    let weights: Vec<f64> = freqs
        .iter()
        .map(|&f| {
            if f <= 6_000.0 {
                1.0
            } else if f <= 10_000.0 {
                0.35
            } else {
                0.08
            }
        })
        .collect();

    let desired: Vec<f64> = target_fr_db
        .iter()
        .zip(stock_fr_db.iter())
        .map(|(&t, &s)| (t - s) as f64)
        .collect();

    // Remove mean offset over 100 Hz..4 kHz so AutoEQ doesn't waste bands on a flat level shift
    let mut sum_w = 0.0;
    let mut sum_d = 0.0;
    for (i, &f) in freqs.iter().enumerate() {
        if (100.0..=4_000.0).contains(&f) {
            sum_w += 1.0;
            sum_d += desired[i];
        }
    }
    let level_shift = if sum_w > 0.0 { sum_d / sum_w } else { 0.0 };
    let desired: Vec<f64> = desired.into_iter().map(|d| d - level_shift).collect();

    let eval_err = |b: &[PeqBand; RAYS_PEQ_BAND_COUNT]| -> f64 {
        let resp = evaluate_response_curve_db(b, 0.0, freqs);
        resp.iter()
            .zip(desired.iter())
            .zip(weights.iter())
            .map(|((&r, &d), &w)| {
                let diff = r as f64 - d;
                w * diff * diff
            })
            .sum()
    };

    // Pass 1: Greedy peak placement across 8 bands (20 Hz..7.5 kHz)
    let candidate_qs = [0.7_f32, 1.2, 2.0, 3.5];
    for slot in 0..RAYS_PEQ_BAND_COUNT {
        let cur = evaluate_response_curve_db(&bands, 0.0, freqs);
        let mut best_idx = 0usize;
        let mut best_abs = -1.0_f64;
        for (i, &f) in freqs.iter().enumerate() {
            if f > 7_500.0 {
                break;
            }
            let resid = (desired[i] - cur[i] as f64).abs() * weights[i];
            if resid > best_abs {
                best_abs = resid;
                best_idx = i;
            }
        }
        let peak_freq = (freqs[best_idx].round() as u16).clamp(25, 7_500);
        let peak_gain = ((desired[best_idx] - cur[best_idx] as f64) as f32).clamp(-10.0, 10.0);
        let peak_gain = (peak_gain * 10.0).round() / 10.0;

        let mut best_q = 1.2_f32;
        let mut best_loss = f64::INFINITY;
        for &q in &candidate_qs {
            bands[slot] = PeqBand {
                frequency: peak_freq,
                q,
                gain: peak_gain,
                filter_type: FilterType::Peaking,
            };
            let loss = eval_err(&bands);
            if loss < best_loss {
                best_loss = loss;
                best_q = q;
            }
        }
        bands[slot] = PeqBand {
            frequency: peak_freq,
            q: best_q,
            gain: peak_gain,
            filter_type: FilterType::Peaking,
        };
    }

    // Pass 2: Coordinate descent refinement on (gain, Q, frequency) for crisp target tracking
    for _iter in 0..5 {
        for slot in 0..RAYS_PEQ_BAND_COUNT {
            let mut best_band = bands[slot];
            let mut best_loss = eval_err(&bands);

            // Refine gain
            for step in [2.0_f32, 0.6, 0.2] {
                for dir in [-1.0_f32, 1.0] {
                    let g =
                        (((best_band.gain + dir * step) * 10.0).round() / 10.0).clamp(-12.0, 12.0);
                    bands[slot].gain = g;
                    let loss = eval_err(&bands);
                    if loss < best_loss {
                        best_loss = loss;
                        best_band.gain = g;
                    } else {
                        bands[slot] = best_band;
                    }
                }
            }

            // Refine Q
            for mult in [0.75_f32, 1.33, 0.88, 1.14] {
                let q = (((best_band.q * mult) * 10.0).round() / 10.0).clamp(0.5, 5.5);
                bands[slot].q = q;
                let loss = eval_err(&bands);
                if loss < best_loss {
                    best_loss = loss;
                    best_band.q = q;
                } else {
                    bands[slot] = best_band;
                }
            }

            // Refine frequency
            for ratio in [0.85_f64, 1.18, 0.93, 1.07] {
                let f = ((best_band.frequency as f64 * ratio).round() as u16).clamp(25, 8_000);
                bands[slot].frequency = f;
                let loss = eval_err(&bands);
                if loss < best_loss {
                    best_loss = loss;
                    best_band.frequency = f;
                } else {
                    bands[slot] = best_band;
                }
            }

            bands[slot] = best_band.sanitized();
        }
    }

    // Sort bands ascending by frequency for clean visual ordering (B1 bass -> B8 treble)
    bands.sort_by_key(|b| b.frequency);
    bands
}

/// Formats an 8-band PEQ setup into standard Equalizer APO / squig.link text format.
pub fn format_apo_text(bands: &[PeqBand], pre_gain_db: f32) -> String {
    let mut out = String::new();
    let pre = if pre_gain_db.is_finite() {
        pre_gain_db
    } else {
        0.0
    };
    out.push_str(&format!("Preamp: {pre:.1} dB\n"));
    for (idx, band) in bands.iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
        let state = if band.filter_type == FilterType::Disabled {
            "OFF"
        } else {
            "ON"
        };
        let code = match band.filter_type {
            FilterType::Peaking | FilterType::Disabled => "PK",
            FilterType::LowShelf => "LSQ",
            FilterType::HighShelf => "HSQ",
            FilterType::LowPass => "LPQ",
            FilterType::HighPass => "HPQ",
        };
        out.push_str(&format!(
            "Filter {}: {} {} Fc {} Hz Gain {:.1} dB Q {:.2}\n",
            idx + 1,
            state,
            code,
            band.frequency,
            band.gain,
            band.q
        ));
    }
    out
}

/// Parses Equalizer APO / AutoEQ / squig.link text into 8 hardware-safe PEQ bands + optional Preamp.
pub fn parse_apo_text(raw: &str) -> Result<([PeqBand; RAYS_PEQ_BAND_COUNT], Option<f32>), String> {
    let mut pre_gain: Option<f32> = None;
    let mut parsed_bands: Vec<PeqBand> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("preamp:") {
            let val_part = trimmed["preamp:".len()..].trim();
            if let Some(num_tok) = val_part.split_whitespace().next() {
                if let Ok(v) = num_tok.parse::<f32>() {
                    if v.is_finite() {
                        pre_gain = Some(v.clamp(-18.0, 12.0));
                    }
                }
            }
            continue;
        }
        if !lower.starts_with("filter") {
            continue;
        }
        let Some((_, rest)) = trimmed.split_once(':') else {
            continue;
        };
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let mut enabled = true;
        let mut filter_type = FilterType::Peaking;
        let mut freq: Option<u16> = None;
        let mut gain: f32 = 0.0;
        let mut q: f32 = 0.707;

        let mut i = 0;
        while i < tokens.len() {
            let tok_up = tokens[i].to_ascii_uppercase();
            match tok_up.as_str() {
                "OFF" => enabled = false,
                "ON" => enabled = true,
                "PK" | "PEQ" | "PEAKING" => filter_type = FilterType::Peaking,
                "LS" | "LSC" | "LSQ" | "LOW_SHELF" | "LOWSHELF" => {
                    filter_type = FilterType::LowShelf
                }
                "HS" | "HSC" | "HSQ" | "HIGH_SHELF" | "HIGHSHELF" => {
                    filter_type = FilterType::HighShelf
                }
                "LP" | "LPQ" | "LOW_PASS" | "LOWPASS" => filter_type = FilterType::LowPass,
                "HP" | "HPQ" | "HIGH_PASS" | "HIGHPASS" => filter_type = FilterType::HighPass,
                "FC" => {
                    if let Some(next) = tokens.get(i + 1) {
                        if let Ok(v) = next.parse::<f64>() {
                            if v.is_finite() {
                                freq = Some(v.round().clamp(20.0, 20_000.0) as u16);
                            }
                        }
                        i += 1;
                    }
                }
                "GAIN" => {
                    if let Some(next) = tokens.get(i + 1) {
                        if let Ok(v) = next.parse::<f32>() {
                            if v.is_finite() {
                                gain = v;
                            }
                        }
                        i += 1;
                    }
                }
                "Q" => {
                    if let Some(next) = tokens.get(i + 1) {
                        if let Ok(v) = next.parse::<f32>() {
                            if v.is_finite() {
                                q = v;
                            }
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }

        if let Some(f) = freq {
            parsed_bands.push(
                PeqBand {
                    frequency: f,
                    q,
                    gain: if enabled { gain } else { 0.0 },
                    filter_type: if enabled {
                        filter_type
                    } else {
                        FilterType::Peaking
                    },
                }
                .sanitized(),
            );
        }
    }

    if parsed_bands.is_empty() {
        return Err("No valid Equalizer APO filter lines found in clipboard".to_string());
    }

    // Pad trailing bands with flat Peaking (0 dB, Q 0.707) matching MOONDROP Hub
    let mut out = default_flat_bands();
    for b in &mut out {
        b.filter_type = FilterType::Peaking;
        b.gain = 0.0;
        b.q = 0.707;
    }
    for (idx, b) in parsed_bands
        .into_iter()
        .take(RAYS_PEQ_BAND_COUNT)
        .enumerate()
    {
        out[idx] = b;
    }
    Ok((out, pre_gain))
}

/// Complete 8-band PEQ state snapshot (bands + global pre-gain) used for A/B Compare and Undo/Redo.
#[derive(Debug, Clone, PartialEq)]
pub struct PeqSnapshot {
    pub bands: [PeqBand; RAYS_PEQ_BAND_COUNT],
    pub pre_gain_db: f32,
}

impl PeqSnapshot {
    pub fn new(bands: [PeqBand; RAYS_PEQ_BAND_COUNT], pre_gain_db: f32) -> Self {
        Self { bands, pre_gain_db }.sanitized()
    }

    /// Flat bypass baseline (0.0 dB across all 8 bands, 0.0 dB pre-gain).
    pub fn flat() -> Self {
        Self {
            bands: default_flat_bands(),
            pre_gain_db: 0.0,
        }
    }

    /// Clamps and rounds every band and pre-gain so equality comparisons have zero float drift.
    pub fn sanitized(&self) -> Self {
        let mut bands = self.bands;
        for b in &mut bands {
            *b = b.sanitized();
        }
        let pre = if self.pre_gain_db.is_finite() {
            let r = (self.pre_gain_db.clamp(-12.0, 12.0) * 10.0).round() / 10.0;
            if r == 0.0 {
                0.0
            } else {
                r
            }
        } else {
            0.0
        };
        Self {
            bands,
            pre_gain_db: pre,
        }
    }
}

/// Active audition slot for Custom EQ A/B Quick Compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PeqCompareSlot {
    /// User's live Custom EQ (`A`).
    #[default]
    CustomA,
    /// Bypass / Flat baseline (`B`), preserving Custom EQ (`A`) untouched.
    FlatB,
}

/// State machine for one-click Custom EQ A/B Quick Compare (`A: Custom` ↔ `B: Flat`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PeqAbCompare {
    slot: PeqCompareSlot,
    saved_custom_a: Option<PeqSnapshot>,
}

impl PeqAbCompare {
    pub fn is_comparing_flat(&self) -> bool {
        self.slot == PeqCompareSlot::FlatB
    }

    pub fn slot(&self) -> PeqCompareSlot {
        self.slot
    }

    pub fn saved_custom_a(&self) -> Option<&PeqSnapshot> {
        self.saved_custom_a.as_ref()
    }

    /// Toggles between `CustomA` and `FlatB`.
    /// - Entering `FlatB` snapshots `current` as Custom A and returns a flat 0 dB preview.
    /// - Returning to `CustomA` restores the saved Custom A snapshot cleanly with zero drift.
    pub fn toggle(&mut self, current: PeqSnapshot) -> (PeqCompareSlot, PeqSnapshot) {
        match self.slot {
            PeqCompareSlot::CustomA => {
                self.saved_custom_a = Some(current.sanitized());
                self.slot = PeqCompareSlot::FlatB;
                (PeqCompareSlot::FlatB, PeqSnapshot::flat())
            }
            PeqCompareSlot::FlatB => {
                let restored = self
                    .saved_custom_a
                    .take()
                    .unwrap_or_else(|| current.sanitized());
                self.slot = PeqCompareSlot::CustomA;
                (PeqCompareSlot::CustomA, restored)
            }
        }
    }

    /// Exits `FlatB` cleanly when the user starts editing a band/fader, returning the preserved
    /// Custom A snapshot so Custom A is never accidentally overwritten by flat 0 dB values.
    pub fn exit_to_custom_a(&mut self) -> Option<PeqSnapshot> {
        if self.slot == PeqCompareSlot::FlatB {
            self.slot = PeqCompareSlot::CustomA;
            self.saved_custom_a.take()
        } else {
            None
        }
    }

    /// Resets compare state back to `CustomA` (e.g. when loading a new preset or reading device).
    pub fn reset(&mut self) {
        self.slot = PeqCompareSlot::CustomA;
        self.saved_custom_a = None;
    }
}

/// Default bounded capacity of the Custom EQ Undo/Redo history stack.
pub const PEQ_HISTORY_MAX: usize = 50;

/// Bounded Undo / Redo snapshot stack for Custom EQ parameter changes.
#[derive(Debug, Clone, PartialEq)]
pub struct PeqHistory {
    undo_stack: Vec<PeqSnapshot>,
    redo_stack: Vec<PeqSnapshot>,
    max_entries: usize,
}

impl Default for PeqHistory {
    fn default() -> Self {
        Self::new(PEQ_HISTORY_MAX)
    }
}

impl PeqHistory {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn has_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn has_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Commits a single completed change (`before` -> `after`).
    /// Ignores no-op commits where `before == after`, clears redo history, and enforces `max_entries`.
    pub fn push(&mut self, before: PeqSnapshot, after: &PeqSnapshot) -> bool {
        let clean_before = before.sanitized();
        let clean_after = after.sanitized();
        if clean_before == clean_after {
            return false;
        }
        self.undo_stack.push(clean_before);
        if self.undo_stack.len() > self.max_entries {
            let overflow = self.undo_stack.len() - self.max_entries;
            self.undo_stack.drain(0..overflow);
        }
        self.redo_stack.clear();
        true
    }

    /// Pops the previous snapshot from Undo and pushes `current` onto Redo.
    pub fn undo(&mut self, current: PeqSnapshot) -> Option<PeqSnapshot> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current.sanitized());
        if self.redo_stack.len() > self.max_entries {
            let overflow = self.redo_stack.len() - self.max_entries;
            self.redo_stack.drain(0..overflow);
        }
        Some(prev)
    }

    /// Pops the next snapshot from Redo and pushes `current` onto Undo.
    pub fn redo(&mut self, current: PeqSnapshot) -> Option<PeqSnapshot> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.sanitized());
        if self.undo_stack.len() > self.max_entries {
            let overflow = self.undo_stack.len() - self.max_entries;
            self.undo_stack.drain(0..overflow);
        }
        Some(next)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_filter_produces_zero_q30_coefficients() {
        let band = PeqBand {
            frequency: 1000,
            q: 1.0,
            gain: 3.0,
            filter_type: FilterType::Disabled,
        };
        assert_eq!(compute_biquad_q30(&band), [0, 0, 0, 0, 0]);
        assert_eq!(encode_biquad_bytes(&band), [0u8; 20]);
    }

    #[test]
    fn peaking_zero_gain_is_unity_passthrough_in_q30() {
        let band = PeqBand {
            frequency: 1000,
            q: 1.0,
            gain: 0.0,
            filter_type: FilterType::Peaking,
        };
        let c = compute_biquad_q30(&band);
        // At 0 dB gain, b0 == 1.0 (Q30 = 1_073_741_824), b1 == -a1, b2 == -a2
        assert_eq!(c[0], 1_073_741_824);
        assert_eq!(c[1], -c[3]);
        assert_eq!(c[2], -c[4]);
    }

    #[test]
    fn eq_update_write_cmd_round_trips_through_reply_decoder() {
        let band = PeqBand {
            frequency: 2500,
            q: 1.4,
            gain: -3.5,
            filter_type: FilterType::Peaking,
        };
        let cmd = build_eq_update_write_cmd(3, &band, RAYS_PEQ_INDEX);
        assert_eq!(cmd.len(), 36);
        assert_eq!(&cmd[0..5], &[0x01, 0x09, 33, 0, 3]);
        assert_eq!(cmd[35], RAYS_PEQ_INDEX);
        // Reply layout mirrors write payload starting at byte 27
        let decoded = decode_eq_update_reply(&cmd).expect("valid reply");
        assert_eq!(decoded.frequency, 2500);
        assert!((decoded.q - 1.4).abs() <= 0.1);
        assert!((decoded.gain - (-3.5)).abs() <= 0.1);
        assert_eq!(decoded.filter_type, FilterType::Peaking);
    }

    #[test]
    fn sanitized_clamps_invalid_and_nan_band_parameters() {
        let bad = PeqBand {
            frequency: 0,
            q: f32::NAN,
            gain: f32::INFINITY,
            filter_type: FilterType::Peaking,
        };
        let clean = bad.sanitized();
        assert_eq!(clean.frequency, 20);
        assert!((clean.q - 0.7).abs() < 0.01);
        assert_eq!(clean.gain, 0.0);
        let coeffs = compute_biquad_q30(&bad);
        assert!(coeffs.iter().any(|&v| v != 0));
    }

    #[test]
    fn response_curve_peaks_at_band_center_frequency() {
        let bands = [PeqBand {
            frequency: 1000,
            q: 2.0,
            gain: 6.0,
            filter_type: FilterType::Peaking,
        }];
        let curve = evaluate_response_curve_db(&bands, -1.0, &[100.0, 1000.0, 10000.0]);
        assert!((curve[0] - (-1.0)).abs() < 0.25);
        assert!((curve[1] - 5.0).abs() < 0.25);
        assert!((curve[2] - (-1.0)).abs() < 0.25);
    }

    #[test]
    fn all_six_filter_types_wire_roundtrip_and_frequency_response() {
        let all = [
            (FilterType::Disabled, 0u8),
            (FilterType::LowShelf, 1u8),
            (FilterType::Peaking, 2u8),
            (FilterType::HighShelf, 3u8),
            (FilterType::LowPass, 4u8),
            (FilterType::HighPass, 5u8),
        ];
        for (ft, wire) in all {
            assert_eq!(ft.to_wire(), wire);
            assert_eq!(FilterType::from_wire(wire), ft);
            assert!(!ft.label().is_empty());
        }
        assert_eq!(FilterType::from_wire(99), FilterType::Peaking);

        // LowShelf boosts low frequencies, leaves high frequencies near 0 dB
        let ls = [PeqBand {
            frequency: 200,
            q: 0.707,
            gain: 6.0,
            filter_type: FilterType::LowShelf,
        }];
        let ls_curve = evaluate_response_curve_db(&ls, 0.0, &[20.0, 200.0, 10_000.0]);
        assert!((ls_curve[0] - 6.0).abs() < 0.5);
        assert!((ls_curve[1] - 3.0).abs() < 0.5);
        assert!(ls_curve[2].abs() < 0.25);

        // HighShelf boosts high frequencies, leaves low frequencies near 0 dB
        let hs = [PeqBand {
            frequency: 4000,
            q: 0.707,
            gain: 6.0,
            filter_type: FilterType::HighShelf,
        }];
        let hs_curve = evaluate_response_curve_db(&hs, 0.0, &[50.0, 4000.0, 20_000.0]);
        assert!(hs_curve[0].abs() < 0.25);
        assert!((hs_curve[1] - 3.0).abs() < 0.5);
        assert!(hs_curve[2] > 5.0);

        // LowPass passes low frequencies (~0 dB) and attenuates high frequencies
        let lp = [PeqBand {
            frequency: 1000,
            q: 0.707,
            gain: 0.0,
            filter_type: FilterType::LowPass,
        }];
        let lp_curve = evaluate_response_curve_db(&lp, 0.0, &[50.0, 1000.0, 10_000.0]);
        assert!(lp_curve[0].abs() < 0.25);
        assert!((lp_curve[1] - (-3.0)).abs() < 0.5);
        assert!(lp_curve[2] < -30.0);

        // HighPass attenuates low frequencies and passes high frequencies (~0 dB)
        let hp = [PeqBand {
            frequency: 1000,
            q: 0.707,
            gain: 0.0,
            filter_type: FilterType::HighPass,
        }];
        let hp_curve = evaluate_response_curve_db(&hp, 0.0, &[50.0, 1000.0, 10_000.0]);
        assert!(hp_curve[0] < -40.0);
        assert!((hp_curve[1] - (-3.0)).abs() < 0.5);
        assert!(hp_curve[2].abs() < 0.25);

        // Extreme Q on shelf filters must not produce NaN or panic
        for ft in [FilterType::LowShelf, FilterType::HighShelf] {
            let extreme = PeqBand {
                frequency: 1000,
                q: 20.0,
                gain: 15.0,
                filter_type: ft,
            };
            let coeffs = compute_biquad_q30(&extreme);
            assert!(coeffs.iter().any(|&v| v != 0));
            let curve = evaluate_response_curve_db(&[extreme], 0.0, &[100.0, 1000.0, 10_000.0]);
            assert!(curve.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn enable_all_peq_and_read_cmd_bytes_match_protocol() {
        assert_eq!(
            build_enable_all_peq_cmd(),
            [0x01, 0x0A, 4, 0, 0, 0xFF, 0xFF]
        );
        assert_eq!(build_eq_update_read_cmd(0), [0x80, 0x09, 2, 0, 0]);
        assert_eq!(build_eq_update_read_cmd(7), [0x80, 0x09, 2, 0, 7]);
        assert!(decode_eq_update_reply(&[0u8; 33]).is_none());
        let defaults = default_flat_bands();
        assert_eq!(defaults.len(), RAYS_PEQ_BAND_COUNT);
        assert!(defaults.iter().all(|b| b.gain == 0.0));
    }

    #[test]
    fn calculate_auto_pre_gain_prevents_clipping_on_boosts_and_stays_zero_on_cuts() {
        let flat = default_flat_bands();
        assert_eq!(calculate_auto_pre_gain_db(&flat), 0.0);

        let mut cut_only = default_flat_bands();
        cut_only[0].gain = -4.0;
        assert_eq!(calculate_auto_pre_gain_db(&cut_only), 0.0);

        let mut boosted = default_flat_bands();
        boosted[0] = PeqBand {
            frequency: 4000,
            q: 2.0,
            gain: 5.0,
            filter_type: FilterType::Peaking,
        };
        boosted[1] = PeqBand {
            frequency: 6000,
            q: 2.0,
            gain: 4.0,
            filter_type: FilterType::Peaking,
        };
        boosted[2] = PeqBand {
            frequency: 8000,
            q: 2.0,
            gain: 4.0,
            filter_type: FilterType::Peaking,
        };
        let pre_gain = calculate_auto_pre_gain_db(&boosted);
        assert!(
            (-10.0..=-5.5).contains(&pre_gain),
            "expected safe negative headroom, got {pre_gain}"
        );
    }

    #[test]
    fn bundled_fr_curves_include_rays_stock_and_four_targets() {
        let stock = rays_stock_fr_db();
        assert_eq!(stock.len(), 64);
        assert!(stock.iter().all(|v| v.is_finite()));

        let targets = target_fr_curves();
        assert_eq!(targets.len(), 4);
        for t in &targets {
            assert_eq!(t.points_db.len(), 64);
            assert!(t.points_db.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn auto_eq_to_target_reduces_error_between_rays_stock_and_vdsf() {
        let stock = rays_stock_fr_db();
        let target = target_fr_curves()
            .into_iter()
            .find(|c| c.id == "vdsf_5128")
            .expect("vdsf_5128 target")
            .points_db;
        let freqs: Vec<f64> = (0..64)
            .map(|i| 20.0 * (20_000.0_f64 / 20.0).powf(i as f64 / 63.0))
            .collect();

        let flat = default_flat_bands();
        let bands = auto_eq_to_target(&stock, &target, &freqs);

        let calc_mse = |b: &[PeqBand]| -> f64 {
            let resp = evaluate_response_curve_db(b, 0.0, &freqs);
            freqs
                .iter()
                .enumerate()
                .filter(|&(_, &f)| f <= 6_000.0)
                .map(|(i, _)| {
                    let e = (stock[i] + resp[i] - target[i]) as f64;
                    e * e
                })
                .sum()
        };

        assert!(
            calc_mse(&bands) < calc_mse(&flat) * 0.5,
            "AutoEQ should cut tonal MSE by more than 50%"
        );
        // Sorted ascending by frequency
        assert!(bands.windows(2).all(|w| w[0].frequency <= w[1].frequency));
    }

    #[test]
    fn apo_text_format_and_parse_round_trip() {
        let mut bands = default_flat_bands();
        bands[0] = PeqBand {
            frequency: 105,
            q: 1.1,
            gain: -3.2,
            filter_type: FilterType::LowShelf,
        };
        bands[1] = PeqBand {
            frequency: 3500,
            q: 2.4,
            gain: 4.5,
            filter_type: FilterType::Peaking,
        };

        let txt = format_apo_text(&bands, -5.0);
        let (parsed, pre) = parse_apo_text(&txt).expect("valid APO text");
        assert_eq!(pre, Some(-5.0));
        assert_eq!(parsed[0].frequency, 105);
        assert_eq!(parsed[0].filter_type, FilterType::LowShelf);
        assert!((parsed[0].gain - (-3.2)).abs() < 0.05);
        assert_eq!(parsed[1].frequency, 3500);
        assert!((parsed[1].gain - 4.5).abs() < 0.05);
        assert!((parsed[1].q - 2.4).abs() < 0.05);
    }

    #[test]
    fn peq_ab_compare_preserves_custom_a_and_exits_cleanly_on_edit() {
        let mut custom_bands = default_flat_bands();
        custom_bands[0].gain = 4.5;
        custom_bands[0].filter_type = FilterType::LowShelf;
        custom_bands[5].frequency = 3200;
        custom_bands[5].gain = -2.5;
        let custom_a = PeqSnapshot::new(custom_bands, -5.0);

        let mut ab = PeqAbCompare::default();
        assert!(!ab.is_comparing_flat());
        assert_eq!(ab.slot(), PeqCompareSlot::CustomA);

        // Toggle A -> B switches to flat 0 dB while preserving Custom A intact
        let (slot_b, snap_b) = ab.toggle(custom_a.clone());
        assert_eq!(slot_b, PeqCompareSlot::FlatB);
        assert!(ab.is_comparing_flat());
        assert_eq!(snap_b, PeqSnapshot::flat());
        assert_eq!(ab.saved_custom_a(), Some(&custom_a));

        // Toggle B -> A restores Custom A with zero drift
        let (slot_a, restored) = ab.toggle(snap_b.clone());
        assert_eq!(slot_a, PeqCompareSlot::CustomA);
        assert!(!ab.is_comparing_flat());
        assert_eq!(restored, custom_a);

        // Re-entering B and then editing exits B and returns the preserved Custom A
        let (_, _) = ab.toggle(custom_a.clone());
        assert!(ab.is_comparing_flat());
        let exited = ab.exit_to_custom_a();
        assert_eq!(exited, Some(custom_a));
        assert!(!ab.is_comparing_flat());
        assert_eq!(ab.exit_to_custom_a(), None);
    }

    #[test]
    fn peq_history_supports_bounded_undo_redo_and_skips_noops() {
        let mut hist = PeqHistory::new(3);
        let s0 = PeqSnapshot::flat();

        let make_snap = |gain: f32, pre: f32| {
            let mut b = default_flat_bands();
            b[0].gain = gain;
            PeqSnapshot::new(b, pre)
        };
        let s1 = make_snap(2.0, -2.5);
        let s2 = make_snap(4.0, -4.5);
        let s3 = make_snap(6.0, -6.5);
        let s4 = make_snap(8.0, -8.5);

        // No-op commit is ignored
        assert!(!hist.push(s0.clone(), &s0));
        assert!(!hist.has_undo());

        assert!(hist.push(s0.clone(), &s1));
        assert!(hist.push(s1.clone(), &s2));
        assert!(hist.push(s2.clone(), &s3));
        // Exceeding capacity of 3 drops oldest (s0)
        assert!(hist.push(s3.clone(), &s4));
        assert_eq!(hist.undo_len(), 3);

        // Undo 3 steps: s4 -> s3 -> s2 -> s1
        assert_eq!(hist.undo(s4.clone()), Some(s3.clone()));
        assert_eq!(hist.undo(s3.clone()), Some(s2.clone()));
        assert_eq!(hist.undo(s2.clone()), Some(s1.clone()));
        assert_eq!(hist.undo(s1.clone()), None);
        assert_eq!(hist.redo_len(), 3);

        // Redo 1 step: s1 -> s2
        assert_eq!(hist.redo(s1.clone()), Some(s2.clone()));
        assert_eq!(hist.redo_len(), 2);

        // Pushing a new change clears redo stack
        let s_branch = make_snap(-3.0, 0.0);
        assert!(hist.push(s2.clone(), &s_branch));
        assert!(!hist.has_redo());
        assert_eq!(hist.undo(s_branch), Some(s2));
    }
}
