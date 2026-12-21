use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::Sizable as _;
use gpui_kit::{
    canvas, div, fill, point, prelude::FluentBuilder as _, px, rgb, rgba, size, Bounds, Context,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Window,
};

use crate::i18n::Language;
use crate::icon::{IconGlyph, IconShape, RgbaImage};

use super::{palette, MoondropAppView};

/// Maximum character count allowed in the custom tray icon badge text.
pub const MAX_BADGE_TEXT_LEN: usize = 3;

/// Preset accent color swatches for the custom tray icon editor.
pub const ACCENT_SWATCHES: [(&str, [u8; 3], u32); 7] = [
    ("Sky Blue", [0x5b, 0xa6, 0xff], 0x5ba6ff),
    ("Coral Red", [0xff, 0x6b, 0x6b], 0xff6b6b),
    ("Amber Gold", [0xfe, 0xca, 0x57], 0xfeca57),
    ("Mint Teal", [0x1d, 0xd1, 0xa1], 0x1dd1a1),
    ("Soft Violet", [0xa2, 0x9b, 0xfe], 0xa29bfe),
    ("Neon Pink", [0xf3, 0x68, 0xe0], 0xf368e0),
    ("Pure White", [0xff, 0xff, 0xff], 0xffffff),
];

const SHAPE_OPTIONS: [(IconShape, &str); 3] = [
    (IconShape::Circle, "Circle"),
    (IconShape::Squircle, "Squircle"),
    (IconShape::None, "Clear"),
];

const GLYPH_OPTIONS: [(IconGlyph, &str); 4] = [
    (IconGlyph::Headphone, "IEM"),
    (IconGlyph::Bolt, "Bolt"),
    (IconGlyph::Wave, "EQ"),
    (IconGlyph::Text, "Text"),
];

/// Sanitizes custom tray badge text: trims surrounding whitespace, strips control characters,
/// uppercases ASCII letters, and truncates to at most 3 characters.
pub fn sanitize_badge_text(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .take(MAX_BADGE_TEXT_LEN)
        .collect()
}

/// Renders the Settings & Tray Icon Editor view.
pub fn render_settings_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let current_lang = view.language;
    let autostart = view.autostart_enabled;
    let lightweight = view.lightweight_mode;
    let spec = &view.icon_spec;
    let preview_img = view.icon_preview.clone();
    let is_text_glyph = spec.glyph == IconGlyph::Text;

    div()
        .w_full()
        .px(px(24.0))
        .py(px(20.0))
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette::TEXT_PRIMARY))
                .child(s.settings_title),
        )
        .child(
            // 0. Language Selector Card
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.settings_lang_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(s.settings_lang_desc),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .children(Language::ALL.into_iter().map(|lang| {
                            let active = current_lang == lang;
                            let btn = Button::new(SharedString::from(format!(
                                "settings-lang-{:?}",
                                lang
                            )))
                            .small()
                            .label(lang.native_name())
                            .on_click(cx.listener(
                                move |this, _ev, window, cx| {
                                    this.set_language(lang, window, cx);
                                },
                            ));
                            if active {
                                btn.primary()
                            } else {
                                btn.secondary()
                            }
                        })),
                ),
        )
        .child(
            // 1. Behavior Card
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.settings_behavior_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(s.settings_behavior_desc),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .rounded(px(8.0))
                        .bg(rgb(palette::BG_PANEL))
                        .border_1()
                        .border_color(rgb(palette::BORDER_PANEL))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette::TEXT_PRIMARY))
                                        .child(s.settings_autostart_title),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.settings_autostart_desc),
                                ),
                        )
                        .child(
                            Switch::new("settings-autostart-switch")
                                .checked(autostart)
                                .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                    this.set_autostart_enabled(*checked, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .rounded(px(8.0))
                        .bg(rgb(palette::BG_PANEL))
                        .border_1()
                        .border_color(rgb(palette::BORDER_PANEL))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette::TEXT_PRIMARY))
                                        .child(s.settings_lightweight_title),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.settings_lightweight_desc),
                                ),
                        )
                        .child(
                            Switch::new("settings-lightweight-switch")
                                .checked(lightweight)
                                .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                    this.set_lightweight_mode(*checked, cx);
                                })),
                        ),
                ),
        )
        .child(
            // 2. Settings, Custom EQ & Favourites JSON Backup Card
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.settings_backup_title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(format!(
                                    "JSON · {} ★ / {} EQ / {} {}",
                                    view.favorites.len(),
                                    view.saved_presets.len(),
                                    view.game_status.rules.len(),
                                    s.game_rules_title
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Button::new("settings-import-backup")
                                .secondary()
                                .small()
                                .label(s.settings_import_backup)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.import_backup_via_dialog(window, cx);
                                })),
                        )
                        .child(
                            Button::new("settings-export-backup")
                                .primary()
                                .small()
                                .label(s.settings_export_backup)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.export_backup_via_dialog(window, cx);
                                })),
                        ),
                ),
        )
        .child(
            // 3. Live Tray Icon Editor Card
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette::TEXT_PRIMARY))
                                        .child(s.settings_icon_title),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.settings_icon_desc),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Button::new("icon-reset-default")
                                        .secondary()
                                        .small()
                                        .label(s.settings_reset_default)
                                        .on_click(cx.listener(|this, _ev, _window, cx| {
                                            this.reset_tray_icon(cx);
                                        })),
                                )
                                .child(
                                    Button::new("icon-apply-tray")
                                        .primary()
                                        .small()
                                        .label(s.settings_apply_tray)
                                        .on_click(cx.listener(|this, _ev, _window, cx| {
                                            this.apply_custom_tray_icon(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .gap(px(20.0))
                        .child(render_icon_preview_panel(
                            preview_img,
                            s.settings_live_preview,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(300.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .child(
                                    // Shape selector
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_SECONDARY))
                                                .child(s.settings_badge_shape),
                                        )
                                        .child(div().flex().items_center().gap(px(8.0)).children(
                                            SHAPE_OPTIONS.into_iter().map(|(shape, key_label)| {
                                                let active = spec.shape == shape;
                                                let label = match shape {
                                                    IconShape::Circle => s.shape_circle,
                                                    IconShape::Squircle => s.shape_squircle,
                                                    IconShape::None => s.shape_clear,
                                                };
                                                let btn = Button::new(SharedString::from(format!(
                                                    "icon-shape-{key_label}"
                                                )))
                                                .small()
                                                .label(label)
                                                .on_click(cx.listener(
                                                    move |this, _ev, _window, cx| {
                                                        this.set_icon_shape(shape, cx);
                                                    },
                                                ));
                                                if active {
                                                    btn.primary()
                                                } else {
                                                    btn.secondary()
                                                }
                                            }),
                                        )),
                                )
                                .child(
                                    // Glyph selector
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_SECONDARY))
                                                .child(s.settings_fg_glyph),
                                        )
                                        .child(div().flex().items_center().gap(px(8.0)).children(
                                            GLYPH_OPTIONS.into_iter().map(|(glyph, key_label)| {
                                                let active = spec.glyph == glyph;
                                                let label = match glyph {
                                                    IconGlyph::Headphone => s.glyph_iem,
                                                    IconGlyph::Bolt => s.glyph_bolt,
                                                    IconGlyph::Wave => s.glyph_eq,
                                                    IconGlyph::Text => s.glyph_text,
                                                };
                                                let btn = Button::new(SharedString::from(format!(
                                                    "icon-glyph-{key_label}"
                                                )))
                                                .small()
                                                .label(label)
                                                .on_click(cx.listener(
                                                    move |this, _ev, _window, cx| {
                                                        this.set_icon_glyph(glyph, cx);
                                                    },
                                                ));
                                                if active {
                                                    btn.primary()
                                                } else {
                                                    btn.secondary()
                                                }
                                            }),
                                        )),
                                )
                                .child(
                                    // Badge Text input
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                                        .child(s.settings_badge_text),
                                                )
                                                .when(!is_text_glyph, |el| {
                                                    el.child(
                                                        div()
                                                            .text_size(px(10.5))
                                                            .text_color(rgb(palette::TEXT_MUTED))
                                                            .child(s.settings_badge_text_hint),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .w(px(160.0))
                                                .child(Input::new(&view.icon_badge_input).small()),
                                        ),
                                )
                                .child(
                                    // Accent color swatches
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_SECONDARY))
                                                .child(s.settings_accent_color),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(10.0))
                                                .children(
                                                    ACCENT_SWATCHES.into_iter().enumerate().map(
                                                        |(idx, (_name, color_rgb, hex))| {
                                                            let selected =
                                                                spec.color_rgb == color_rgb;
                                                            div()
                                                            .id(SharedString::from(format!(
                                                                "icon-swatch-{idx}"
                                                            )))
                                                            .size(px(28.0))
                                                            .rounded(px(99.0))
                                                            .cursor_pointer()
                                                            .bg(rgb(hex))
                                                            .border_2()
                                                            .border_color(if selected {
                                                                rgb(palette::TEXT_PRIMARY)
                                                            } else {
                                                                rgba(0x00000044)
                                                            })
                                                            .when(selected, |el| {
                                                                el.p(px(2.0))
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _window, cx| {
                                                                    this.set_icon_color(
                                                                        color_rgb, cx,
                                                                    );
                                                                },
                                                            ))
                                                        },
                                                    ),
                                                ),
                                        ),
                                ),
                        ),
                ),
        )
}

/// Renders the live 64×64 RGBA buffer directly onto a GPUI canvas using scanline RLE quads
/// over a dark checkerboard, guaranteeing pixel-identical parity with the native Windows tray icon.
fn render_icon_preview_panel(img: RgbaImage, preview_label: &'static str) -> impl IntoElement {
    div()
        .p(px(16.0))
        .rounded(px(10.0))
        .bg(rgb(palette::BG_PANEL))
        .border_1()
        .border_color(rgb(palette::BORDER_PANEL))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .size(px(96.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(palette::BORDER))
                .child(
                    canvas(
                        move |_bounds, _window, _cx| {},
                        move |bounds, (), window, _cx| {
                            paint_rgba_preview(bounds, &img, window);
                        },
                    )
                    .size_full(),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette::TEXT_SECONDARY))
                .child(preview_label),
        )
}

pub(crate) fn paint_rgba_preview(
    bounds: Bounds<gpui_kit::Pixels>,
    img: &RgbaImage,
    window: &mut Window,
) {
    let origin_x = f32::from(bounds.origin.x);
    let origin_y = f32::from(bounds.origin.y);
    let total_w = f32::from(bounds.size.width);
    let total_h = f32::from(bounds.size.height);

    // Subtle 8x8 dark checkerboard background so transparency ("Clear" shape) is visible.
    let tiles = 8usize;
    let tile_w = total_w / tiles as f32;
    let tile_h = total_h / tiles as f32;
    for ty in 0..tiles {
        for tx in 0..tiles {
            let color = if (tx + ty) % 2 == 0 {
                rgb(0x1a1c22)
            } else {
                rgb(0x23262f)
            };
            window.paint_quad(fill(
                Bounds {
                    origin: point(
                        px(origin_x + tx as f32 * tile_w),
                        px(origin_y + ty as f32 * tile_h),
                    ),
                    size: size(px(tile_w.ceil()), px(tile_h.ceil())),
                },
                color,
            ));
        }
    }

    if img.width == 0 || img.height == 0 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    if img.rgba.len() != w * h * 4 {
        return;
    }

    // Center the icon with a 12px margin inside the 96x96 preview box (72x72 display size).
    let pad = 12.0f32.min(total_w * 0.15).min(total_h * 0.15);
    let draw_w = (total_w - pad * 2.0).max(1.0);
    let draw_h = (total_h - pad * 2.0).max(1.0);
    let cell_w = draw_w / w as f32;
    let cell_h = draw_h / h as f32;

    for y in 0..h {
        let row_offset = y * w * 4;
        let py = origin_y + pad + y as f32 * cell_h;
        let quad_h = (cell_h + 0.35).max(1.0);

        let mut x = 0usize;
        while x < w {
            let idx = row_offset + x * 4;
            let r = img.rgba[idx];
            let g = img.rgba[idx + 1];
            let b = img.rgba[idx + 2];
            let a = img.rgba[idx + 3];

            if a == 0 {
                x += 1;
                continue;
            }

            let start_x = x;
            x += 1;
            while x < w {
                let nidx = row_offset + x * 4;
                if img.rgba[nidx] == r
                    && img.rgba[nidx + 1] == g
                    && img.rgba[nidx + 2] == b
                    && img.rgba[nidx + 3] == a
                {
                    x += 1;
                } else {
                    break;
                }
            }

            let run_len = (x - start_x) as f32;
            let px_x = origin_x + pad + start_x as f32 * cell_w;
            let quad_w = (run_len * cell_w + 0.35).max(1.0);
            let packed = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32);

            window.paint_quad(fill(
                Bounds {
                    origin: point(px(px_x), px(py)),
                    size: size(px(quad_w), px(quad_h)),
                },
                rgba(packed),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_badge_text_trims_uppercases_and_enforces_three_char_limit() {
        assert_eq!(sanitize_badge_text("md"), "MD");
        assert_eq!(sanitize_badge_text("  fps123  "), "FPS");
        assert_eq!(sanitize_badge_text("a b c d"), "ABC");
        assert_eq!(sanitize_badge_text("r\t1\n2!"), "R12");
        assert_eq!(sanitize_badge_text("   "), "");
    }

    #[test]
    fn accent_swatches_contain_all_seven_expected_hex_colors() {
        let hexes: Vec<u32> = ACCENT_SWATCHES.iter().map(|(_, _, h)| *h).collect();
        assert_eq!(
            hexes,
            vec![0x5ba6ff, 0xff6b6b, 0xfeca57, 0x1dd1a1, 0xa29bfe, 0xf368e0, 0xffffff]
        );
        for (_, rgb_bytes, hex) in ACCENT_SWATCHES {
            assert_eq!(rgb_bytes[0], ((hex >> 16) & 0xFF) as u8);
            assert_eq!(rgb_bytes[1], ((hex >> 8) & 0xFF) as u8);
            assert_eq!(rgb_bytes[2], (hex & 0xFF) as u8);
        }
    }
}
