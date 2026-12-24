use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::Sizable as _;
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, rgb, rgba, AnimationExt as _, AnyElement, Context,
    FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, SharedString, SpringAnimation, StatefulInteractiveElement as _, Styled,
    Window,
};

use crate::peq::RAYS_PEQ_INDEX;
use crate::saved_presets::{
    compact_preset_title, hardware_favorite_key, parse_hardware_favorite_key,
    preset_badge_and_accent, SavedPreset,
};
use crate::state::{PresetMeta, PRESETS};

use super::game_icons::{game_icon_for_preset, render_game_icon};
use super::{
    motion, page_slot, palette, render_list_box, render_sliding_segmented_control, MoondropAppView,
    NavTab, PresetsSection, ScrollTarget, SegmentedOption, SegmentedTone,
};

/// Quick-set DAC global gain values (dB) matching the MOONDROP Hub quick buttons.
pub const QUICK_GAIN_PRESETS_DB: [f32; 4] = [-12.0, -6.0, -3.0, 0.0];

/// Returns `true` when a built-in hardware mode matches the user's case-insensitive search query.
pub fn preset_meta_matches_query(meta: &PresetMeta, query: &str) -> bool {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    meta.title.to_ascii_lowercase().contains(&needle)
        || meta.short_name.to_ascii_lowercase().contains(&needle)
        || meta.subtitle.to_ascii_lowercase().contains(&needle)
}

/// Returns `true` when an official game tuning or saved website preset matches the search query
/// by title, compact title, author, description, source, or tags.
pub fn saved_preset_matches_query(preset: &SavedPreset, query: &str) -> bool {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    preset.title.to_ascii_lowercase().contains(&needle)
        || compact_preset_title(&preset.title)
            .to_ascii_lowercase()
            .contains(&needle)
        || preset.author.to_ascii_lowercase().contains(&needle)
        || preset.desc.to_ascii_lowercase().contains(&needle)
        || preset.source.to_ascii_lowercase().contains(&needle)
        || preset
            .tags
            .iter()
            .any(|t| t.to_ascii_lowercase().contains(&needle))
}

/// Clamps DAC global gain to `[-18.0, 0.0]` dB (treating non-finite values as `0.0`)
/// and rounds to 0.1 dB for crisp UI display and hardware consistency.
pub fn clamp_global_gain_db(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    let clamped = db.clamp(-18.0, 0.0);
    let rounded = (clamped * 10.0).round() / 10.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// Formats a dB value with sign and 1 decimal place (e.g. `"-6.0 dB"`, `"+2.5 dB"`, `"0.0 dB"`).
pub fn format_db(db: f32) -> String {
    let clean = if db.is_finite() {
        let r = (db * 10.0).round() / 10.0;
        if r == 0.0 {
            0.0
        } else {
            r
        }
    } else {
        0.0
    };
    if clean > 0.0 {
        format!("+{clean:.1} dB")
    } else {
        format!("{clean:.1} dB")
    }
}

/// Formats a USB `VID:PID` pair, or `"—"` when disconnected.
pub fn format_vid_pid(vendor_id: u16, product_id: u16) -> String {
    if vendor_id == 0 && product_id == 0 {
        "—".to_string()
    } else {
        format!("{vendor_id:04X}:{product_id:04X}")
    }
}

pub(crate) fn hw_preset_glyph(index: u8) -> &'static str {
    match index {
        0 => "♪",
        3 => "◎",
        4 => "◈",
        1 => "♫",
        2 => "◆",
        _ => "•",
    }
}

/// Lays out tiles in strict equal-width 3-column rows (`gap: 10px`), using `basis(px(0.0))`
/// on every column slot and spacer so partial rows align to the exact same vertical spines.
fn render_three_col_grid(mut items: Vec<AnyElement>) -> impl IntoElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    while !items.is_empty() {
        let take = items.len().min(3);
        let chunk: Vec<AnyElement> = items.drain(..take).collect();
        let missing = 3 - chunk.len();
        let mut row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_stretch()
            .gap(px(10.0))
            .children(chunk.into_iter().map(|tile| {
                div()
                    .flex_1()
                    .flex_basis(px(0.0))
                    .min_w_0()
                    .flex()
                    .child(tile)
            }));
        for _ in 0..missing {
            row = row.child(div().flex_1().flex_basis(px(0.0)).min_w_0());
        }
        rows.push(row.into_any_element());
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .children(rows)
}

/// Renders the 1Terminal-inspired Home / Presets view inside the floating main panel:
/// header + instant search, 3 equal-width summary stat cards, frameless section headers,
/// and 3-column horizontal capsule tile grids.
pub fn render_presets_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let status = &view.device_status;
    let connected = status.connected;
    let busy = view.busy;
    let active_eq_index = status.active_eq_index;
    let search_query = view.presets_search_input.read(cx).value().to_string();
    let has_query = !search_query.trim().is_empty();
    let filter_gen = view.presets_filter_gen;

    let filtered_hw: Vec<&PresetMeta> = PRESETS
        .iter()
        .filter(|m| {
            // Match the names the user actually sees as well as the English originals.
            preset_meta_matches_query(m, &search_query)
                || [
                    s.hw_title(m.index, m.title),
                    s.hw_subtitle(m.index, m.subtitle),
                ]
                .iter()
                .any(|t| {
                    t.to_lowercase()
                        .contains(&search_query.trim().to_lowercase())
                })
        })
        .collect();
    let filtered_official: Vec<&SavedPreset> = view
        .official_presets
        .iter()
        .filter(|p| saved_preset_matches_query(p, &search_query))
        .collect();
    let filtered_saved: Vec<&SavedPreset> = view
        .saved_presets
        .iter()
        .filter(|p| saved_preset_matches_query(p, &search_query))
        .collect();

    let total_catalog = PRESETS.len() + view.official_presets.len() + view.saved_presets.len();
    let total_matches = filtered_hw.len() + filtered_official.len() + filtered_saved.len();
    let no_search_matches = has_query && total_matches == 0;
    let section = view.presets_section;
    // Searching looks through every section at once.
    let shows = |target: PresetsSection| has_query || section == target;

    page_slot()
        .px(px(24.0))
        .py(px(16.0))
        .gap(px(14.0))
        // Row 1: Page Title + Instant Search Bar
        .child(render_presets_header_row(
            view,
            has_query,
            total_matches,
            total_catalog,
            cx,
        ))
        // Row 2: 3 Equal-Width Summary Stat Cards (visible when not searching)
        .when(!has_query, |col| {
            col.child(render_summary_stat_cards(view, connected, cx))
        })
        // Empty Search State
        .when(no_search_matches, |col| {
            col.child(
                div()
                    .w_full()
                    .px(px(20.0))
                    .py(px(28.0))
                    .rounded(px(10.0))
                    .bg(rgb(palette::BG_TILE))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(palette::TEXT_PRIMARY))
                            .child(view.language.no_presets_match(search_query.trim())),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(palette::TEXT_MUTED))
                            .child(s.search_hint),
                    )
                    .child(
                        Button::new("presets-empty-clear-search")
                            .secondary()
                            .small()
                            .label(s.clear_search)
                            .on_click(cx.listener(|this, _ev, window, cx| {
                                this.clear_presets_search(window, cx);
                            })),
                    ),
            )
        })
        .when(!has_query, |col| {
            col.child(render_presets_section_tabs(view, section, cx))
        })
        .when(!no_search_matches, |col| {
            let sections = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(16.0))
                // Section 1: Pinned Favourites (frameless header + calm empty hint or capsule tiles)
                .when(!has_query && section == PresetsSection::Main, |col| {
                    col.child(render_favorites_section(
                        view,
                        connected,
                        active_eq_index,
                        busy,
                        cx,
                    ))
                })
                // Section 2: Hardware Modes (3-column horizontal capsule tiles)
                .when(
                    !filtered_hw.is_empty() && shows(PresetsSection::Main),
                    |col| {
                        col.child(render_hardware_modes_section(
                            view,
                            &filtered_hw,
                            has_query,
                            filter_gen,
                            connected,
                            active_eq_index,
                            busy,
                            cx,
                        ))
                    },
                )
                // Section 3: Official Game Tunings (12 offline, 3-column horizontal capsule tiles)
                .when(
                    !filtered_official.is_empty() && shows(PresetsSection::Official),
                    |col| {
                        col.child(render_official_game_presets_section(
                            view,
                            &filtered_official,
                            has_query,
                            filter_gen,
                            connected,
                            active_eq_index,
                            busy,
                            cx,
                        ))
                    },
                )
                // Section 4: Saved Website Presets
                .when(
                    shows(PresetsSection::Saved) && !(has_query && filtered_saved.is_empty()),
                    |col| {
                        col.child(render_saved_presets_section(
                            view,
                            &filtered_saved,
                            has_query,
                            filter_gen,
                            connected,
                            active_eq_index,
                            busy,
                            cx,
                        ))
                    },
                );
            col.child(render_list_box(
                "presets-list",
                ScrollTarget::PageList,
                &view.page_list_scroll_handle,
                palette::BG_PANEL,
                palette::BG_APP,
                sections,
                cx,
            ))
        })
}

fn render_presets_section_tabs(
    view: &MoondropAppView,
    selected: PresetsSection,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let lang = view.language;
    let options = PresetsSection::ALL
        .into_iter()
        .map(|section| SegmentedOption {
            id: SharedString::from(format!("presets-section-{section:?}")),
            label: SharedString::from(match section {
                PresetsSection::Main => lang.presets_section_main().to_string(),
                PresetsSection::Official => format!(
                    "{} {}",
                    lang.presets_section_official(),
                    view.official_presets.len()
                ),
                PresetsSection::Saved => format!(
                    "{} {}",
                    lang.presets_section_saved(),
                    view.saved_presets.len()
                ),
            }),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                this.set_presets_section(section, cx);
            })),
        })
        .collect();
    div().flex().child(render_sliding_segmented_control(
        "presets-section-seg",
        PresetsSection::ALL.iter().position(|&s| s == selected),
        128.0,
        false,
        SegmentedTone::Cyan,
        options,
    ))
}

fn render_presets_header_row(
    view: &MoondropAppView,
    has_query: bool,
    total_matches: usize,
    total_catalog: usize,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let count_text = if has_query {
        format!(
            "{total_matches} {}",
            if total_matches == 1 {
                s.count_match_singular
            } else {
                s.count_match_plural
            }
        )
    } else {
        format!("{total_catalog} {}", s.count_presets_suffix)
    };

    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette::TEXT_PRIMARY))
                .child(s.presets_title),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(280.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&view.presets_search_input).small().prefix(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child("⌕"),
                                ),
                            ),
                        )
                        .when(has_query, |row| {
                            row.child(
                                Button::new("presets-search-clear")
                                    .ghost()
                                    .xsmall()
                                    .label("×")
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        this.clear_presets_search(window, cx);
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .bg(if has_query {
                            rgba(palette::ACCENT_SOFT)
                        } else {
                            rgb(palette::BG_TILE)
                        })
                        .border_1()
                        .border_color(if has_query {
                            rgba(palette::ACCENT_BORDER)
                        } else {
                            rgb(palette::BORDER)
                        })
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if has_query {
                            rgb(palette::ACCENT)
                        } else {
                            rgb(palette::TEXT_MUTED)
                        })
                        .child(count_text),
                ),
        )
}

fn render_summary_stat_cards(
    view: &MoondropAppView,
    connected: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let status = &view.device_status;
    let active_eq_index = status.active_eq_index;
    let is_custom_peq = connected && active_eq_index == RAYS_PEQ_INDEX;

    let (active_eq_title, active_eq_meta) = if connected {
        if is_custom_peq {
            let name = view
                .active_saved_preset_id
                .as_deref()
                .and_then(|id| view.saved_preset_title(id))
                .map(compact_preset_title)
                .unwrap_or_else(|| view.language.preset_short_name(RAYS_PEQ_INDEX).to_string());
            (name, s.custom_peq_slot_meta.to_string())
        } else {
            let name = PRESETS
                .iter()
                .find(|p| p.index == active_eq_index)
                .map(|p| s.hw_title(p.index, p.title).to_string())
                .unwrap_or_else(|| view.language.preset_short_name(active_eq_index).to_string());
            (name, s.onboard_hardware.to_string())
        }
    } else {
        (s.offline.to_string(), s.connect_rays_usb.to_string())
    };

    let gain_db = view.gain_preview_db;
    let gain_from = view.gain_display_from_db;
    let gain_gen = view.gain_glide_gen;

    let total_rules = view.game_status.rules.len();
    let enabled_rules = view.game_status.rules.iter().filter(|r| r.enabled).count();
    let detected_game = view
        .game_status
        .detected_game_name
        .clone()
        .or_else(|| view.game_status.detected_exe.clone());
    let game_meta = if let Some(game) = detected_game {
        (view.language.game_live_named(&game), true)
    } else if view.game_status.enabled {
        (s.monitoring_active.to_string(), false)
    } else {
        (s.auto_detect_paused.to_string(), false)
    };

    div()
        .w_full()
        .flex()
        .flex_row()
        .gap(px(12.0))
        // Stat 1: Active EQ
        .child(
            div()
                .id("stat-card-active-eq")
                .flex_1()
                .flex_basis(px(0.0))
                .min_w_0()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .cursor_pointer()
                .hover(|st| {
                    st.bg(rgb(palette::BG_HOVER))
                        .border_color(rgb(palette::TEXT_MUTED))
                })
                .active(|st| st.bg(rgb(palette::BG_PANEL)))
                .on_click(cx.listener(|this, _ev, window, cx| {
                    this.switch_to_tab(NavTab::Peq, window, cx);
                }))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(s.stat_active_eq),
                )
                .child({
                    let eq_val = div()
                        .relative()
                        .truncate()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if connected {
                            rgb(palette::TEXT_PRIMARY)
                        } else {
                            rgb(palette::TEXT_MUTED)
                        })
                        .child(active_eq_title);
                    if view.stat_active_eq_gen == 0 {
                        eq_val.into_any_element()
                    } else {
                        eq_val
                            .with_animation(
                                ("stat-active-eq-swap", view.stat_active_eq_gen),
                                motion::enter_animation(motion::DURATION_MICRO),
                                |el, t| el.opacity(t).top(px(motion::stat_value_slide_px(t))),
                            )
                            .into_any_element()
                    }
                })
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(if is_custom_peq {
                            rgb(palette::ACCENT)
                        } else {
                            rgb(palette::TEXT_MUTED)
                        })
                        .child(active_eq_meta),
                ),
        )
        // Stat 2: DAC Output Gain
        .child(
            div()
                .flex_1()
                .flex_basis(px(0.0))
                .min_w_0()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(s.stat_dac_gain),
                )
                .child({
                    let readout = div()
                        .whitespace_nowrap()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if connected {
                            rgb(palette::TEXT_PRIMARY)
                        } else {
                            rgb(palette::TEXT_MUTED)
                        });
                    if gain_gen == 0 {
                        readout.child(format_db(gain_db)).into_any_element()
                    } else {
                        readout
                            .with_animation(
                                ("stat-gain-glide", gain_gen),
                                motion::enter_animation(motion::DURATION_MICRO),
                                move |el, t| {
                                    let v = motion::lerp_f32(gain_from, gain_db, t);
                                    el.child(format_db(v))
                                },
                            )
                            .into_any_element()
                    }
                })
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(rgb(palette::TEXT_MUTED))
                        .child(if connected {
                            s.usb_hid_live_output
                        } else {
                            s.headroom_range
                        }),
                ),
        )
        // Stat 3: Auto Game Rules
        .child(
            div()
                .id("stat-card-game-rules")
                .flex_1()
                .flex_basis(px(0.0))
                .min_w_0()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .cursor_pointer()
                .hover(|st| {
                    st.bg(rgb(palette::BG_HOVER))
                        .border_color(rgb(palette::TEXT_MUTED))
                })
                .active(|st| st.bg(rgb(palette::BG_PANEL)))
                .on_click(cx.listener(|this, _ev, window, cx| {
                    this.switch_to_tab(NavTab::GameMode, window, cx);
                }))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(s.stat_auto_game_rules),
                )
                .child({
                    let rules_row = div()
                        .relative()
                        .flex()
                        .items_baseline()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(format!("{enabled_rules}")),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(format!("/ {total_rules}")),
                        );
                    if view.stat_game_rules_gen == 0 {
                        rules_row.into_any_element()
                    } else {
                        rules_row
                            .with_animation(
                                ("stat-game-rules-swap", view.stat_game_rules_gen),
                                motion::enter_animation(motion::DURATION_MICRO),
                                |el, t| el.opacity(t).top(px(motion::stat_value_slide_px(t))),
                            )
                            .into_any_element()
                    }
                })
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(if game_meta.1 {
                            rgb(palette::SUCCESS)
                        } else {
                            rgb(palette::TEXT_MUTED)
                        })
                        .child(game_meta.0),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_hardware_modes_section(
    view: &MoondropAppView,
    filtered_hw: &[&PresetMeta],
    has_query: bool,
    filter_gen: u64,
    connected: bool,
    active_eq_index: u8,
    busy: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let tiles: Vec<AnyElement> = filtered_hw
        .iter()
        .enumerate()
        .map(|(vis_idx, preset)| {
            let is_active = connected && active_eq_index == preset.index;
            let preset_idx = preset.index;
            let accent_hex = preset.accent_hex;
            let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
            let fav_key = hardware_favorite_key(preset.index);
            let is_fav = view.is_favorite(&fav_key);
            let hw_title = s.hw_title(preset.index, preset.title);
            let hw_sub = s.hw_subtitle(preset.index, preset.subtitle);
            let fav_title = hw_title.to_string();
            let ctx_title = fav_title.clone();
            let just_applied = is_active
                && view.preset_apply_confirm_gen > 0
                && view.last_applied_preset_key.as_deref() == Some(fav_key.as_str());
            let confirm_gen = view.preset_apply_confirm_gen;
            let animate_star = view.fav_star_anim_gen > 0
                && view.last_toggled_fav_key.as_deref() == Some(fav_key.as_str());

            let card = div()
                .id(SharedString::from(format!("preset-card-{}", preset.index)))
                .flex_1()
                .min_w_0()
                .px(px(14.0))
                .py(px(12.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .border_1()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_hardware_preset_context_menu(
                            preset_idx,
                            ctx_title.clone(),
                            ev.position,
                            window,
                            cx,
                        );
                    }),
                )
                .when(!busy && connected, |el| {
                    el.cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(palette::BG_HOVER))
                                .border_color(rgb(palette::TEXT_MUTED))
                        })
                        .active(|s| {
                            s.bg(rgb(palette::BG_PANEL))
                                .border_color(rgba(palette::ACCENT_BORDER))
                        })
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            this.apply_preset(preset_idx, window, cx);
                        }))
                })
                .when(!connected || busy, |el| el.opacity(0.65))
                .flex()
                .items_center()
                .gap(px(11.0))
                // Left 32×32 rounded icon badge
                .child(
                    div()
                        .size(px(32.0))
                        .flex_shrink_0()
                        .rounded(px(8.0))
                        .bg(rgb(palette::BG_PANEL))
                        .border_1()
                        .border_color(if is_active {
                            rgba(palette::ACCENT_BORDER_STRONG)
                        } else {
                            rgb(palette::BORDER)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.5))
                        .text_color(if is_active {
                            rgb(palette::ACCENT)
                        } else {
                            rgb(accent_hex)
                        })
                        .child(hw_preset_glyph(preset.index)),
                )
                // Middle title + 1-line subtitle
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_active {
                                    rgb(palette::ACCENT)
                                } else {
                                    rgb(palette::TEXT_PRIMARY)
                                })
                                .child(hw_title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(hw_sub),
                        ),
                )
                // Right status/badge + star button
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .when(just_applied, |row| {
                            row.child(render_applied_check_badge(("hw-applied", confirm_gen)))
                        })
                        .when(is_active && !just_applied, |row| {
                            row.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(palette::ACCENT_SOFT))
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette::ACCENT))
                                    .child(s.active_badge),
                            )
                        })
                        .when(!is_active, |row| {
                            row.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(palette::BG_PANEL))
                                    .text_size(px(10.0))
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child(s.direct_badge),
                            )
                        })
                        .child(render_star_button(
                            SharedString::from(format!("hw-fav-{}", preset.index)),
                            is_fav,
                            animate_star,
                            view.fav_star_anim_gen,
                            fav_key,
                            fav_title,
                            cx,
                        )),
                )
                .with_spring(
                    ("preset-card-spring", preset.index as usize),
                    SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                    move |card, emphasis| {
                        let t = emphasis.clamp(0.0, 1.0);
                        let bg = motion::lerp_rgb_alpha(palette::BG_TILE, 0xFF, 0x162429, 0xFF, t);
                        let border =
                            motion::lerp_rgb_alpha(palette::BORDER, 0xFF, palette::ACCENT, 0x88, t);
                        card.bg(bg).border_color(border)
                    },
                );

            if has_query && filter_gen > 0 {
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(card)
                    .with_animation(
                        (
                            "hw-filter-enter",
                            filter_gen.wrapping_mul(16).wrapping_add(vis_idx as u64),
                        ),
                        motion::staggered_enter_animation(motion::DURATION_MICRO, vis_idx, 25, 5),
                        |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
                    )
                    .into_any_element()
            } else {
                card.into_any_element()
            }
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.hardware_modes),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(format!("{}", filtered_hw.len())),
                        ),
                )
                .child(
                    div()
                        .id("presets-open-custom-eq")
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(if connected && active_eq_index == RAYS_PEQ_INDEX {
                            rgb(palette::ACCENT)
                        } else {
                            rgb(palette::TEXT_SECONDARY)
                        })
                        .hover(|st| st.text_color(rgb(palette::TEXT_PRIMARY)))
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.switch_to_tab(NavTab::Peq, window, cx);
                        }))
                        .child(if connected && active_eq_index == RAYS_PEQ_INDEX {
                            s.custom_peq_active_arrow
                        } else {
                            s.open_custom_eq
                        }),
                ),
        )
        .child(render_three_col_grid(tiles))
}

fn render_applied_check_badge(anim_id: (&'static str, u64)) -> impl IntoElement {
    div()
        .relative()
        .px(px(5.5))
        .py(px(1.5))
        .rounded(px(4.0))
        .bg(rgba(0x2dd48f22))
        .border_1()
        .border_color(rgba(0x2dd48f66))
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette::SUCCESS))
        .child("✓")
        .with_animation(
            anim_id,
            motion::enter_animation(motion::DURATION_MICRO),
            |badge, t| badge.opacity(t).top(px(2.0 * (1.0 - t))),
        )
}

fn render_star_button(
    id: SharedString,
    is_fav: bool,
    animate_pop: bool,
    anim_gen: u64,
    key: String,
    label: String,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let base = div()
        .id(id.clone())
        .relative()
        .px(px(4.5))
        .py(px(1.5))
        .rounded(px(5.0))
        .cursor_pointer()
        .text_size(px(12.5))
        .text_color(if is_fav {
            rgb(palette::WARNING)
        } else {
            rgb(palette::TEXT_MUTED)
        })
        .hover(|s| s.bg(rgba(0xf5a52422)).text_color(rgb(palette::WARNING)))
        .on_click(cx.listener(move |this, _ev, _window, cx| {
            cx.stop_propagation();
            this.toggle_favorite(key.clone(), label.clone(), cx);
        }));

    if animate_pop {
        base.child(
            div()
                .relative()
                .child(if is_fav { "★" } else { "☆" })
                .with_animation(
                    SharedString::from(format!("star-pop-{id}-{anim_gen}")),
                    motion::enter_animation(motion::DURATION_MICRO),
                    move |star, t| {
                        let lift = motion::star_pop_lift_px(t);
                        let halo = motion::star_pop_halo_alpha(t);
                        star.top(px(lift)).when(is_fav && halo > 0.02, |el| {
                            el.bg(gpui_kit::Rgba {
                                r: 0.96,
                                g: 0.65,
                                b: 0.14,
                                a: halo * 0.5,
                            })
                            .rounded(px(4.0))
                        })
                    },
                ),
        )
        .into_any_element()
    } else {
        base.child(if is_fav { "★" } else { "☆" })
            .into_any_element()
    }
}

fn wrap_fav_tile_transition(tile: AnyElement, fav_key: &str, view: &MoondropAppView) -> AnyElement {
    let is_removing = view.fav_removing_key.as_deref() == Some(fav_key);
    let is_just_added = view.fav_star_anim_gen > 0
        && view.last_fav_was_added
        && view.last_toggled_fav_key.as_deref() == Some(fav_key);

    if is_removing {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .child(tile)
            .with_animation(
                SharedString::from(format!("fav-tile-exit-{fav_key}-{}", view.fav_remove_gen)),
                motion::enter_animation(motion::DURATION_TOAST_EXIT),
                |el, t| {
                    el.opacity((1.0 - t).clamp(0.0, 1.0))
                        .top(px(motion::SLIDE_STAT_PX * t))
                },
            )
            .into_any_element()
    } else if is_just_added {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .child(tile)
            .with_animation(
                SharedString::from(format!(
                    "fav-tile-enter-{fav_key}-{}",
                    view.fav_star_anim_gen
                )),
                motion::enter_animation(motion::DURATION_PANEL),
                |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
            )
            .into_any_element()
    } else {
        tile
    }
}

fn render_favorites_section(
    view: &MoondropAppView,
    connected: bool,
    active_eq_index: u8,
    busy: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let active_saved_id = view.active_saved_preset_id.as_deref();
    let fav_tiles: Vec<AnyElement> = view
        .favorites
        .iter()
        .enumerate()
        .filter_map(|(idx, fav_key)| {
            if let Some(hw_idx) = parse_hardware_favorite_key(fav_key) {
                let meta = PRESETS.iter().find(|p| p.index == hw_idx)?;
                let is_active = connected && active_eq_index == meta.index;
                let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
                let key_clone = fav_key.clone();
                let title_clone = s.hw_title(meta.index, meta.title).to_string();
                let ctx_title = title_clone.clone();

                let tile = div()
                    .id(SharedString::from(format!("fav-card-{fav_key}")))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .border_1()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_hardware_preset_context_menu(
                                hw_idx,
                                ctx_title.clone(),
                                ev.position,
                                window,
                                cx,
                            );
                        }),
                    )
                    .when(connected && !busy, |el| {
                        el.cursor_pointer()
                            .hover(|s| {
                                s.bg(rgb(palette::BG_HOVER))
                                    .border_color(rgba(palette::ACCENT_BORDER))
                            })
                            .active(|s| {
                                s.bg(rgb(palette::BG_PANEL))
                                    .border_color(rgba(palette::ACCENT_BORDER))
                            })
                            .on_click(cx.listener(move |this, _ev, window, cx| {
                                this.apply_preset(hw_idx, window, cx);
                            }))
                    })
                    .when(!connected || busy, |el| el.opacity(0.65))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_shrink_0()
                            .rounded(px(7.0))
                            .bg(rgb(palette::BG_PANEL))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .text_color(if is_active {
                                rgb(palette::ACCENT)
                            } else {
                                rgb(meta.accent_hex)
                            })
                            .child(hw_preset_glyph(meta.index)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_active {
                                rgb(palette::ACCENT)
                            } else {
                                rgb(palette::TEXT_PRIMARY)
                            })
                            .child(s.hw_title(meta.index, meta.title)),
                    )
                    .child(render_star_button(
                        SharedString::from(format!("fav-unstar-{idx}")),
                        true,
                        view.fav_star_anim_gen > 0
                            && view.last_toggled_fav_key.as_deref() == Some(key_clone.as_str()),
                        view.fav_star_anim_gen,
                        key_clone,
                        title_clone,
                        cx,
                    ))
                    .with_spring(
                        SharedString::from(format!("fav-spring-{fav_key}")),
                        SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                        |card, emphasis| {
                            let t = emphasis.clamp(0.0, 1.0);
                            let bg =
                                motion::lerp_rgb_alpha(palette::BG_TILE, 0xFF, 0x162429, 0xFF, t);
                            let border = motion::lerp_rgb_alpha(
                                palette::BORDER,
                                0xFF,
                                palette::ACCENT,
                                0x88,
                                t,
                            );
                            card.bg(bg).border_color(border)
                        },
                    )
                    .into_any_element();

                Some(wrap_fav_tile_transition(tile, fav_key, view))
            } else {
                let preset = view
                    .saved_presets
                    .iter()
                    .chain(view.official_presets.iter())
                    .find(|p| p.id == *fav_key)?;
                let is_active = connected
                    && active_eq_index == RAYS_PEQ_INDEX
                    && active_saved_id == Some(preset.id.as_str());
                let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
                let (badge, accent_hex) = preset_badge_and_accent(&preset.id);
                let game_icon = game_icon_for_preset(&preset.id, &preset.title);
                let id_apply = preset.id.clone();
                let title_apply = preset.title.clone();
                let id_ctx = preset.id.clone();
                let title_ctx = preset.title.clone();
                let is_user_saved = view.saved_presets.iter().any(|p| p.id == preset.id);
                let key_clone = fav_key.clone();
                let title_star = preset.title.clone();

                let tile = div()
                    .id(SharedString::from(format!("fav-card-{fav_key}")))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .border_1()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_saved_preset_context_menu(
                                id_ctx.clone(),
                                title_ctx.clone(),
                                is_user_saved,
                                ev.position,
                                window,
                                cx,
                            );
                        }),
                    )
                    .when(connected && !busy, |el| {
                        el.cursor_pointer()
                            .hover(|s| {
                                s.bg(rgb(palette::BG_HOVER))
                                    .border_color(rgba(palette::ACCENT_BORDER))
                            })
                            .active(|s| {
                                s.bg(rgb(palette::BG_PANEL))
                                    .border_color(rgba(palette::ACCENT_BORDER))
                            })
                            .on_click(cx.listener(move |this, _ev, window, cx| {
                                this.apply_saved_preset(
                                    id_apply.clone(),
                                    title_apply.clone(),
                                    window,
                                    cx,
                                );
                            }))
                    })
                    .when(!connected || busy, |el| el.opacity(0.65))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(if let Some(icon) = game_icon {
                        render_game_icon(
                            icon,
                            28.0,
                            7.0,
                            if is_active { 0x22d3ee99 } else { 0xffffff1a },
                        )
                        .into_any_element()
                    } else {
                        div()
                            .size(px(28.0))
                            .flex_shrink_0()
                            .rounded(px(7.0))
                            .bg(rgb(palette::BG_PANEL))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(accent_hex))
                            .child(badge)
                            .into_any_element()
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_active {
                                rgb(palette::ACCENT)
                            } else {
                                rgb(palette::TEXT_PRIMARY)
                            })
                            .child(compact_preset_title(&preset.title)),
                    )
                    .child(render_star_button(
                        SharedString::from(format!("fav-unstar-{idx}")),
                        true,
                        view.fav_star_anim_gen > 0
                            && view.last_toggled_fav_key.as_deref() == Some(key_clone.as_str()),
                        view.fav_star_anim_gen,
                        key_clone,
                        title_star,
                        cx,
                    ))
                    .with_spring(
                        SharedString::from(format!("fav-spring-{fav_key}")),
                        SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                        |card, emphasis| {
                            let t = emphasis.clamp(0.0, 1.0);
                            let bg =
                                motion::lerp_rgb_alpha(palette::BG_TILE, 0xFF, 0x162429, 0xFF, t);
                            let border = motion::lerp_rgb_alpha(
                                palette::BORDER,
                                0xFF,
                                palette::ACCENT,
                                0x88,
                                t,
                            );
                            card.bg(bg).border_color(border)
                        },
                    )
                    .into_any_element();

                Some(wrap_fav_tile_transition(tile, fav_key, view))
            }
        })
        .collect();

    div()
        .w_full()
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
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.pinned_favourites),
                        )
                        .when(!fav_tiles.is_empty(), |row| {
                            row.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child(format!("{}", fav_tiles.len())),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(palette::TEXT_MUTED))
                        .child(s.synced_with_tray),
                ),
        )
        .when(fav_tiles.is_empty(), |col| {
            col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(palette::TEXT_MUTED))
                    .child(s.pinned_favourites_empty),
            )
        })
        .when(!fav_tiles.is_empty(), |col| {
            col.child(render_three_col_grid(fav_tiles))
        })
}

#[allow(clippy::too_many_arguments)]
fn render_official_game_presets_section(
    view: &MoondropAppView,
    official_presets: &[&SavedPreset],
    has_query: bool,
    filter_gen: u64,
    connected: bool,
    active_eq_index: u8,
    busy: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let favorites = &view.favorites;
    let active_saved_id = view.active_saved_preset_id.as_deref();

    let tiles: Vec<AnyElement> = official_presets
        .iter()
        .enumerate()
        .map(|(idx, preset)| {
            let is_active = connected
                && active_eq_index == RAYS_PEQ_INDEX
                && active_saved_id == Some(preset.id.as_str());
            let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
            let (badge, accent_hex) = preset_badge_and_accent(&preset.id);
            let game_icon = game_icon_for_preset(&preset.id, &preset.title);
            let icon_border = if is_active { 0x22d3ee99 } else { 0xffffff1a };
            let id_apply = preset.id.clone();
            let title_apply = preset.title.clone();
            let id_ctx = preset.id.clone();
            let title_ctx = preset.title.clone();
            let id_edit = preset.id.clone();
            let is_fav = favorites.iter().any(|k| k == &preset.id);
            let fav_key = preset.id.clone();
            let fav_title = preset.title.clone();
            let just_applied = is_active
                && view.preset_apply_confirm_gen > 0
                && view.last_applied_preset_key.as_deref() == Some(preset.id.as_str());
            let confirm_gen = view.preset_apply_confirm_gen;
            let animate_star = view.fav_star_anim_gen > 0
                && view.last_toggled_fav_key.as_deref() == Some(preset.id.as_str());
            let display_title = compact_preset_title(&preset.title);

            let card = div()
                .id(SharedString::from(format!(
                    "official-game-card-{}",
                    preset.id
                )))
                .flex_1()
                .min_w_0()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .border_1()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_saved_preset_context_menu(
                            id_ctx.clone(),
                            title_ctx.clone(),
                            false,
                            ev.position,
                            window,
                            cx,
                        );
                    }),
                )
                .when(connected && !busy, |el| {
                    el.cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(palette::BG_HOVER))
                                .border_color(rgb(palette::TEXT_MUTED))
                        })
                        .active(|s| {
                            s.bg(rgb(palette::BG_PANEL))
                                .border_color(rgba(palette::ACCENT_BORDER))
                        })
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            this.apply_saved_preset(
                                id_apply.clone(),
                                title_apply.clone(),
                                window,
                                cx,
                            );
                        }))
                })
                .when(!connected || busy, |el| el.opacity(0.65))
                .flex()
                .items_center()
                .gap(px(10.0))
                // Left 32×32 rounded game PNG icon
                .child(if let Some(icon) = game_icon {
                    render_game_icon(icon, 32.0, 7.0, icon_border).into_any_element()
                } else {
                    div()
                        .size(px(32.0))
                        .flex_shrink_0()
                        .rounded(px(7.0))
                        .bg(rgb(palette::BG_PANEL))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent_hex))
                        .child(badge)
                        .into_any_element()
                })
                // Middle game title (truncated cleanly)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_active {
                                    rgb(palette::ACCENT)
                                } else {
                                    rgb(palette::TEXT_PRIMARY)
                                })
                                .child(display_title),
                        )
                        .when(just_applied, |row| {
                            row.child(render_applied_check_badge((
                                "official-applied",
                                confirm_gen,
                            )))
                        }),
                )
                // Right muted PEQ badge + star button
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "official-game-peq-{}",
                                    preset.id
                                )))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(rgb(palette::BG_PANEL))
                                .border_1()
                                .border_color(rgb(palette::BORDER))
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette::TEXT_MUTED))
                                .hover(|s| {
                                    s.border_color(rgba(palette::ACCENT_BORDER))
                                        .text_color(rgb(palette::ACCENT))
                                })
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    cx.stop_propagation();
                                    this.load_saved_preset_to_peq(&id_edit, window, cx);
                                }))
                                .child("PEQ"),
                        )
                        .child(render_star_button(
                            SharedString::from(format!("official-fav-{}", preset.id)),
                            is_fav,
                            animate_star,
                            view.fav_star_anim_gen,
                            fav_key,
                            fav_title,
                            cx,
                        )),
                )
                .with_spring(
                    SharedString::from(format!("official-spring-{}", preset.id)),
                    SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                    |card, emphasis| {
                        let t = emphasis.clamp(0.0, 1.0);
                        let bg = motion::lerp_rgb_alpha(palette::BG_TILE, 0xFF, 0x162429, 0xFF, t);
                        let border =
                            motion::lerp_rgb_alpha(palette::BORDER, 0xFF, palette::ACCENT, 0x88, t);
                        card.bg(bg).border_color(border)
                    },
                );

            if has_query && filter_gen > 0 {
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(card)
                    .with_animation(
                        (
                            "official-filter-enter",
                            filter_gen.wrapping_mul(32).wrapping_add(idx as u64),
                        ),
                        motion::staggered_enter_animation(motion::DURATION_MICRO, idx, 25, 6),
                        |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
                    )
                    .into_any_element()
            } else {
                card.into_any_element()
            }
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.official_game_tunings),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(if has_query {
                                    format!("{} {}", official_presets.len(), s.count_matched_suffix)
                                } else {
                                    format!("{} {}", official_presets.len(), s.count_offline_suffix)
                                }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(palette::TEXT_MUTED))
                        .child(if view.auto_pre_gain_enabled {
                            s.auto_pre_gain_note
                        } else {
                            s.auto_pre_gain_off_note
                        }),
                ),
        )
        .child(render_three_col_grid(tiles))
}

#[allow(clippy::too_many_arguments)]
fn render_saved_presets_section(
    view: &MoondropAppView,
    saved_presets: &[&SavedPreset],
    has_query: bool,
    filter_gen: u64,
    connected: bool,
    active_eq_index: u8,
    busy: bool,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let favorites = &view.favorites;
    let active_saved_id = view.active_saved_preset_id.as_deref();

    let tiles: Vec<AnyElement> = saved_presets
        .iter()
        .enumerate()
        .map(|(idx, preset)| {
            let is_active = connected
                && active_eq_index == RAYS_PEQ_INDEX
                && active_saved_id == Some(preset.id.as_str());
            let active_target = if is_active { 1.0_f32 } else { 0.0_f32 };
            let id_apply = preset.id.clone();
            let title_apply = preset.title.clone();
            let id_ctx = preset.id.clone();
            let title_ctx = preset.title.clone();
            let id_edit = preset.id.clone();
            let id_remove = preset.id.clone();
            let is_fav = favorites.iter().any(|k| k == &preset.id);
            let fav_key = preset.id.clone();
            let fav_title = preset.title.clone();
            let just_applied = is_active
                && view.preset_apply_confirm_gen > 0
                && view.last_applied_preset_key.as_deref() == Some(preset.id.as_str());
            let confirm_gen = view.preset_apply_confirm_gen;
            let animate_star = view.fav_star_anim_gen > 0
                && view.last_toggled_fav_key.as_deref() == Some(preset.id.as_str());
            let game_icon = game_icon_for_preset(&preset.id, &preset.title);

            let card = div()
                .id(SharedString::from(format!(
                    "saved-preset-card-{}",
                    preset.id
                )))
                .flex_1()
                .min_w_0()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .border_1()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_saved_preset_context_menu(
                            id_ctx.clone(),
                            title_ctx.clone(),
                            true,
                            ev.position,
                            window,
                            cx,
                        );
                    }),
                )
                .when(connected && !busy, |el| {
                    el.cursor_pointer()
                        .hover(|s| {
                            s.bg(rgb(palette::BG_HOVER))
                                .border_color(rgb(palette::TEXT_MUTED))
                        })
                        .active(|s| {
                            s.bg(rgb(palette::BG_PANEL))
                                .border_color(rgba(palette::ACCENT_BORDER))
                        })
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            this.apply_saved_preset(
                                id_apply.clone(),
                                title_apply.clone(),
                                window,
                                cx,
                            );
                        }))
                })
                .when(!connected || busy, |el| el.opacity(0.65))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(if let Some(icon) = game_icon {
                    render_game_icon(
                        icon,
                        32.0,
                        7.0,
                        if is_active { 0x22d3ee99 } else { 0xffffff1a },
                    )
                    .into_any_element()
                } else {
                    div()
                        .size(px(32.0))
                        .flex_shrink_0()
                        .rounded(px(7.0))
                        .bg(rgb(palette::BG_PANEL))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(palette::ACCENT))
                        .child("EQ")
                        .into_any_element()
                })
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
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if is_active {
                                            rgb(palette::ACCENT)
                                        } else {
                                            rgb(palette::TEXT_PRIMARY)
                                        })
                                        .child(preset.title.clone()),
                                )
                                .when(just_applied, |row| {
                                    row.child(render_applied_check_badge((
                                        "saved-applied",
                                        confirm_gen,
                                    )))
                                }),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(format!(
                                    "{} · {}",
                                    view.language.preset_source_label(&preset.source),
                                    preset.author
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "saved-preset-edit-{}",
                                    preset.id
                                )))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(rgb(palette::BG_PANEL))
                                .border_1()
                                .border_color(rgb(palette::BORDER))
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette::TEXT_MUTED))
                                .hover(|s| {
                                    s.border_color(rgba(palette::ACCENT_BORDER))
                                        .text_color(rgb(palette::ACCENT))
                                })
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    cx.stop_propagation();
                                    this.load_saved_preset_to_peq(&id_edit, window, cx);
                                }))
                                .child("PEQ"),
                        )
                        .child(render_star_button(
                            SharedString::from(format!("saved-preset-fav-{}", preset.id)),
                            is_fav,
                            animate_star,
                            view.fav_star_anim_gen,
                            fav_key,
                            fav_title,
                            cx,
                        ))
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "saved-preset-del-{}",
                                    preset.id
                                )))
                                .px(px(4.5))
                                .py(px(1.5))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .hover(|s| s.bg(rgba(0xef444422)).text_color(rgb(palette::DANGER)))
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    cx.stop_propagation();
                                    this.remove_saved_preset(&id_remove, cx);
                                }))
                                .child("×"),
                        ),
                )
                .with_spring(
                    SharedString::from(format!("saved-spring-{}", preset.id)),
                    SpringAnimation::new(motion::SPRING_SNAP).to(active_target),
                    |card, emphasis| {
                        let t = emphasis.clamp(0.0, 1.0);
                        let bg = motion::lerp_rgb_alpha(palette::BG_TILE, 0xFF, 0x162429, 0xFF, t);
                        let border =
                            motion::lerp_rgb_alpha(palette::BORDER, 0xFF, palette::ACCENT, 0x88, t);
                        card.bg(bg).border_color(border)
                    },
                );

            if has_query && filter_gen > 0 {
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(card)
                    .with_animation(
                        (
                            "saved-filter-enter",
                            filter_gen.wrapping_mul(32).wrapping_add(idx as u64),
                        ),
                        motion::staggered_enter_animation(motion::DURATION_MICRO, idx, 25, 6),
                        |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
                    )
                    .into_any_element()
            } else {
                card.into_any_element()
            }
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette::TEXT_PRIMARY))
                                .child(s.saved_website_presets),
                        )
                        .when(!saved_presets.is_empty(), |row| {
                            row.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(palette::TEXT_MUTED))
                                    .child(format!("{}", saved_presets.len())),
                            )
                        }),
                )
                .child(
                    div()
                        .id("presets-browse-community")
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .hover(|st| st.text_color(rgb(palette::ACCENT)))
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.switch_to_tab(NavTab::Community, window, cx);
                        }))
                        .child(s.browse_community),
                ),
        )
        .when(tiles.is_empty(), |col| {
            col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(palette::TEXT_MUTED))
                    .child(s.saved_presets_empty),
            )
        })
        .when(!tiles.is_empty(), |col| {
            col.child(render_three_col_grid(tiles))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_global_gain_enforces_hardware_bounds_and_handles_non_finite() {
        assert_eq!(clamp_global_gain_db(-25.0), -18.0);
        assert_eq!(clamp_global_gain_db(-18.0), -18.0);
        assert_eq!(clamp_global_gain_db(-6.34), -6.3);
        assert_eq!(clamp_global_gain_db(4.5), 0.0);
        assert_eq!(clamp_global_gain_db(-0.0), 0.0);
        assert_eq!(clamp_global_gain_db(f32::NAN), 0.0);
        assert_eq!(clamp_global_gain_db(f32::INFINITY), 0.0);
    }

    #[test]
    fn format_db_and_vid_pid_produce_expected_labels() {
        assert_eq!(format_db(0.0), "0.0 dB");
        assert_eq!(format_db(-0.0), "0.0 dB");
        assert_eq!(format_db(-6.0), "-6.0 dB");
        assert_eq!(format_db(3.5), "+3.5 dB");
        assert_eq!(format_db(f32::NAN), "0.0 dB");
        assert_eq!(format_vid_pid(0x35d8, 0x011b), "35D8:011B");
        assert_eq!(format_vid_pid(0, 0), "—");
    }

    #[test]
    fn presets_search_filters_hardware_official_and_saved_presets() {
        let fps = &PRESETS[1]; // FPS Footsteps I / CS2 / Valorant / R6
        assert!(preset_meta_matches_query(fps, ""));
        assert!(preset_meta_matches_query(fps, "footsteps"));
        assert!(preset_meta_matches_query(fps, "VALO"));
        assert!(!preset_meta_matches_query(fps, "elden ring"));

        let official = crate::saved_presets::official_game_presets();
        let val_matches: Vec<_> = official
            .iter()
            .filter(|p| saved_preset_matches_query(p, "valorant"))
            .collect();
        assert_eq!(val_matches.len(), 1);
        assert!(val_matches[0].title.contains("Valorant"));

        let tag_matches: Vec<_> = official
            .iter()
            .filter(|p| saved_preset_matches_query(p, "Official"))
            .collect();
        assert_eq!(tag_matches.len(), 12);

        let none: Vec<_> = official
            .iter()
            .filter(|p| saved_preset_matches_query(p, "nonexistent-xyz"))
            .collect();
        assert!(none.is_empty());
    }
}
