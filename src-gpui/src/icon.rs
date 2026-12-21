use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::HidError;
use crate::paths::custom_icon_path_in;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconShape {
    Circle,
    Squircle,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconGlyph {
    Headphone,
    Bolt,
    Wave,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconSpec {
    pub shape: IconShape,
    pub glyph: IconGlyph,
    pub color_rgb: [u8; 3],
    pub badge_text: String,
}

impl Default for IconSpec {
    fn default() -> Self {
        Self {
            shape: IconShape::Circle,
            glyph: IconGlyph::Headphone,
            color_rgb: [0x5b, 0xa6, 0xff],
            badge_text: String::from("MD"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Renders the default MOONDROP dark slate badge with an amber crescent moon,
/// matching `scripts/prepare-frontend.mjs`.
pub fn render_default_moondrop_icon(size: u32) -> RgbaImage {
    if size == 0 {
        return RgbaImage {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        };
    }

    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let r_outer = s * 0.44;
    let r_inner = s * 0.30;
    let mut rgba = vec![0u8; (size as usize) * (size as usize) * 4];

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = dx.hypot(dy);

            if dist > r_outer + 1.5 {
                continue;
            }

            let alpha = if dist > r_outer {
                ((r_outer + 1.5 - dist) * 170.0).round().clamp(0.0, 255.0) as u8
            } else {
                255
            };

            let moon_offset_dist = (dx - s * 0.08).hypot(dy + s * 0.06);
            let is_crescent = dist <= r_inner && moon_offset_dist > r_inner * 0.72;

            let idx = ((y as usize) * (size as usize) + (x as usize)) * 4;
            if is_crescent {
                rgba[idx] = 245;
                rgba[idx + 1] = 158;
                rgba[idx + 2] = 11;
                rgba[idx + 3] = alpha;
            } else {
                rgba[idx] = 20;
                rgba[idx + 1] = 22;
                rgba[idx + 2] = 29;
                rgba[idx + 3] = alpha;
            }
        }
    }

    RgbaImage {
        width: size,
        height: size,
        rgba,
    }
}

/// Renders a custom tray icon using the configured badge shape, glyph, accent color, and badge text.
pub fn render_custom_icon(spec: &IconSpec, size: u32) -> RgbaImage {
    if size == 0 {
        return RgbaImage {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        };
    }

    const BG_RGB: [u8; 3] = [24, 26, 32]; // #181a20
    let accent = spec.color_rgb;
    let mut rgba = vec![0u8; (size as usize) * (size as usize) * 4];
    let scale = 64.0 / (size as f32);
    let aa = (scale * 0.75).max(0.5);

    let text_chars: Vec<char> = if spec.glyph == IconGlyph::Text {
        let trimmed = spec.badge_text.trim();
        let src = if trimmed.is_empty() { "MD" } else { trimmed };
        src.chars()
            .take(3)
            .map(|c| c.to_ascii_uppercase())
            .collect()
    } else {
        Vec::new()
    };

    for y in 0..size {
        let v = (y as f32 + 0.5) * scale;
        for x in 0..size {
            let u = (x as f32 + 0.5) * scale;
            let mut px = [0.0f32; 4]; // RGBA in 0..=1 (straight alpha)

            // 1. Background shape + accent border
            match spec.shape {
                IconShape::Circle => {
                    let d = (u - 32.0).hypot(v - 32.0) - 29.0;
                    let fill_cov = smooth_coverage(d, aa);
                    blend_over(&mut px, BG_RGB, fill_cov);
                    let stroke_cov = smooth_coverage(d.abs() - 1.75, aa);
                    blend_over(&mut px, accent, stroke_cov);
                }
                IconShape::Squircle => {
                    let d = sdf_rounded_box(u - 32.0, v - 32.0, 28.0, 28.0, 15.0);
                    let fill_cov = smooth_coverage(d, aa);
                    blend_over(&mut px, BG_RGB, fill_cov);
                    let stroke_cov = smooth_coverage(d.abs() - 1.75, aa);
                    blend_over(&mut px, accent, stroke_cov);
                }
                IconShape::None => {}
            }

            // 2. Foreground glyph
            let glyph_cov = match spec.glyph {
                IconGlyph::Headphone => {
                    // Upper semicircle headband arc (center 32,32, radius 15, stroke 4.5)
                    let arc_d = if v <= 32.0 {
                        ((u - 32.0).hypot(v - 32.0) - 15.0).abs() - 2.25
                    } else {
                        let left_cap = (u - 17.0).hypot(v - 32.0) - 2.25;
                        let right_cap = (u - 47.0).hypot(v - 32.0) - 2.25;
                        left_cap.min(right_cap)
                    };
                    let left_cup = sdf_rounded_box(u - 16.5, v - 37.0, 3.5, 7.0, 3.5);
                    let right_cup = sdf_rounded_box(u - 47.5, v - 37.0, 3.5, 7.0, 3.5);
                    smooth_coverage(arc_d.min(left_cup).min(right_cup), aa)
                }
                IconGlyph::Bolt => {
                    const BOLT: [(f32, f32); 6] = [
                        (35.0, 12.0),
                        (18.0, 34.0),
                        (31.0, 34.0),
                        (27.0, 52.0),
                        (46.0, 29.0),
                        (33.0, 29.0),
                    ];
                    let d = sdf_polygon(u, v, &BOLT);
                    smooth_coverage(d, aa)
                }
                IconGlyph::Wave => {
                    const BARS: [(f32, f32); 5] = [
                        (16.0, 16.0),
                        (24.0, 28.0),
                        (32.0, 36.0),
                        (40.0, 24.0),
                        (48.0, 14.0),
                    ];
                    let mut min_d = f32::MAX;
                    for (bx, bh) in BARS {
                        let d = sdf_rounded_box(u - bx, v - 32.0, 2.5, bh * 0.5, 2.5);
                        if d < min_d {
                            min_d = d;
                        }
                    }
                    smooth_coverage(min_d, aa)
                }
                IconGlyph::Text => sample_badge_text(u, v, &text_chars),
            };

            blend_over(&mut px, accent, glyph_cov);

            let idx = ((y as usize) * (size as usize) + (x as usize)) * 4;
            rgba[idx] = (px[0] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = (px[1] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = (px[2] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (px[3] * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    RgbaImage {
        width: size,
        height: size,
        rgba,
    }
}

/// Encodes an `RgbaImage` as `[width_u32_le, height_u32_le, ...rgba]`.
pub fn encode_icon_blob(img: &RgbaImage) -> Vec<u8> {
    let mut blob = Vec::with_capacity(8 + img.rgba.len());
    blob.extend_from_slice(&img.width.to_le_bytes());
    blob.extend_from_slice(&img.height.to_le_bytes());
    blob.extend_from_slice(&img.rgba);
    blob
}

/// Decodes a `[width_u32_le, height_u32_le, ...rgba]` blob, returning `None` on
/// truncated headers, zero dimensions, arithmetic overflow, or mismatched byte count.
pub fn decode_icon_blob(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() < 8 {
        return None;
    }
    let width = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let height = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if width == 0 || height == 0 {
        return None;
    }
    let expected_u32 = width.checked_mul(height)?.checked_mul(4)?;
    let expected_len = usize::try_from(expected_u32).ok()?;
    let payload = &bytes[8..];
    if payload.len() != expected_len {
        return None;
    }
    Some(RgbaImage {
        width,
        height,
        rgba: payload.to_vec(),
    })
}

/// Loads `custom-tray-icon.rgba` from `data_dir`, returning `None` if missing, unreadable, or corrupt.
pub fn load_saved_icon_from(data_dir: &Path) -> Option<RgbaImage> {
    let path = custom_icon_path_in(data_dir);
    let bytes = fs::read(path).ok()?;
    decode_icon_blob(&bytes)
}

/// Validates and persists `img` to `custom-tray-icon.rgba` inside `data_dir`.
pub fn save_icon_to(data_dir: &Path, img: &RgbaImage) -> Result<(), HidError> {
    let expected_len = img
        .width
        .checked_mul(img.height)
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| usize::try_from(n).ok());

    let Some(expected) = expected_len else {
        return Err(HidError::InvalidIcon(format!(
            "Icon dimensions {}x{} overflow RGBA buffer size",
            img.width, img.height
        )));
    };

    if img.width == 0 || img.height == 0 || img.rgba.len() != expected {
        return Err(HidError::InvalidIcon(format!(
            "Expected {} bytes for {}x{} RGBA icon, got {}",
            expected,
            img.width,
            img.height,
            img.rgba.len()
        )));
    }

    let path = custom_icon_path_in(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, encode_icon_blob(img))?;
    Ok(())
}

/// Removes `custom-tray-icon.rgba` inside `data_dir` if present.
pub fn reset_saved_icon_in(data_dir: &Path) -> Result<(), HidError> {
    let path = custom_icon_path_in(data_dir);
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn smooth_coverage(signed_dist: f32, aa: f32) -> f32 {
    ((aa - signed_dist) / (2.0 * aa)).clamp(0.0, 1.0)
}

fn blend_over(dst: &mut [f32; 4], rgb: [u8; 3], src_a: f32) {
    if src_a <= 0.0 {
        return;
    }
    let sr = rgb[0] as f32 / 255.0;
    let sg = rgb[1] as f32 / 255.0;
    let sb = rgb[2] as f32 / 255.0;
    let out_a = src_a + dst[3] * (1.0 - src_a);
    if out_a <= 1e-6 {
        return;
    }
    dst[0] = (sr * src_a + dst[0] * dst[3] * (1.0 - src_a)) / out_a;
    dst[1] = (sg * src_a + dst[1] * dst[3] * (1.0 - src_a)) / out_a;
    dst[2] = (sb * src_a + dst[2] * dst[3] * (1.0 - src_a)) / out_a;
    dst[3] = out_a;
}

fn sdf_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn sdf_polygon(px: f32, py: f32, verts: &[(f32, f32)]) -> f32 {
    let n = verts.len();
    let mut min_dist_sq = f32::MAX;
    let mut inside = false;

    for i in 0..n {
        let (ax, ay) = verts[i];
        let (bx, by) = verts[(i + 1) % n];

        let ex = bx - ax;
        let ey = by - ay;
        let wx = px - ax;
        let wy = py - ay;
        let denom = ex * ex + ey * ey;
        let t = if denom > 0.0 {
            ((wx * ex + wy * ey) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = wx - ex * t;
        let cy = wy - ey * t;
        let d_sq = cx * cx + cy * cy;
        if d_sq < min_dist_sq {
            min_dist_sq = d_sq;
        }

        let cond = (ay > py) != (by > py);
        if cond {
            let x_intersect = ax + (py - ay) * (bx - ax) / (by - ay);
            if px < x_intersect {
                inside = !inside;
            }
        }
    }

    let dist = min_dist_sq.sqrt();
    if inside {
        -dist
    } else {
        dist
    }
}

fn sample_badge_text(u: f32, v: f32, chars: &[char]) -> f32 {
    if chars.is_empty() {
        return 0.0;
    }
    let pixel_size = match chars.len() {
        1 => 4.0f32,
        2 => 3.2f32,
        _ => 2.4f32,
    };
    let char_w = 5.0 * pixel_size;
    let char_h = 7.0 * pixel_size;
    let gap = pixel_size;
    let total_w = chars.len() as f32 * char_w + (chars.len().saturating_sub(1)) as f32 * gap;
    let start_x = 32.0 - total_w * 0.5;
    let start_y = 32.0 - char_h * 0.5;

    if v < start_y || v >= start_y + char_h {
        return 0.0;
    }
    let row = ((v - start_y) / pixel_size).floor() as usize;
    if row >= 7 {
        return 0.0;
    }

    for (idx, &ch) in chars.iter().enumerate() {
        let cx = start_x + idx as f32 * (char_w + gap);
        if u >= cx && u < cx + char_w {
            let col = ((u - cx) / pixel_size).floor() as usize;
            if col < 5 {
                let bitmap = glyph_5x7(ch);
                if (bitmap[row] >> (4 - col)) & 1 == 1 {
                    return 1.0;
                }
            }
            return 0.0;
        }
    }
    0.0
}

/// 5x7 uppercase ASCII bitmap font (each byte's lower 5 bits represent columns left-to-right).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        _ => [0x00, 0x0E, 0x11, 0x11, 0x11, 0x0E, 0x00],
    }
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
        std::env::temp_dir().join(format!("moondrop_icon_{label}_{nanos}"))
    }

    #[test]
    fn icon_blob_round_trips_and_rejects_corrupt_data() {
        let img = render_default_moondrop_icon(64);
        assert_eq!(img.rgba.len(), 64 * 64 * 4);
        let blob = encode_icon_blob(&img);
        assert_eq!(decode_icon_blob(&blob), Some(img));
        assert_eq!(decode_icon_blob(&[1, 2, 3]), None); // truncated header
        assert_eq!(decode_icon_blob(&[0, 0, 0, 0, 64, 0, 0, 0]), None); // 0 width
        assert_eq!(decode_icon_blob(&[64, 0, 0, 0, 0, 0, 0, 0]), None); // 0 height
        assert_eq!(
            decode_icon_blob(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]),
            None
        ); // overflow
           // Mismatched length (header says 2x2 = 16 bytes, only 4 provided)
        assert_eq!(
            decode_icon_blob(&[2, 0, 0, 0, 2, 0, 0, 0, 255, 0, 0, 255]),
            None
        );
    }

    #[test]
    fn custom_icon_renders_all_shapes_and_glyphs_with_visible_pixels() {
        let shapes = [IconShape::Circle, IconShape::Squircle, IconShape::None];
        let glyphs = [
            IconGlyph::Headphone,
            IconGlyph::Bolt,
            IconGlyph::Wave,
            IconGlyph::Text,
        ];

        for shape in shapes {
            for glyph in glyphs {
                let spec = IconSpec {
                    shape,
                    glyph,
                    color_rgb: [0x5b, 0xa6, 0xff],
                    badge_text: String::from("MD"),
                };
                let img = render_custom_icon(&spec, 64);
                assert_eq!(img.width, 64);
                assert_eq!(img.height, 64);
                assert_eq!(img.rgba.len(), 64 * 64 * 4);
                assert!(
                    img.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                    "expected visible pixels for {:?}/{:?}",
                    shape,
                    glyph
                );
            }
        }
    }

    #[test]
    fn saved_icon_persistence_round_trips_and_handles_corrupt_file() {
        let dir = unique_temp_dir("persist");
        let img = render_custom_icon(&IconSpec::default(), 64);

        save_icon_to(&dir, &img).unwrap();
        assert_eq!(load_saved_icon_from(&dir), Some(img));

        // Corrupt file falls back to None
        let path = custom_icon_path_in(&dir);
        fs::write(&path, [0x01, 0x02]).unwrap();
        assert_eq!(load_saved_icon_from(&dir), None);

        // Reset removes the file cleanly (and is idempotent)
        reset_saved_icon_in(&dir).unwrap();
        reset_saved_icon_in(&dir).unwrap();
        assert_eq!(load_saved_icon_from(&dir), None);

        let _ = fs::remove_dir_all(&dir);
    }
}
