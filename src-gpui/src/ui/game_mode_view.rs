use gpui_kit::base::InteractiveElementExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, rgb, rgba, AnimationExt as _, Context, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    ScrollHandle, SharedString, SpringAnimation, StatefulInteractiveElement as _, Styled, Window,
};

use crate::game_detector::{normalize_exe_name, GameRule, KNOWN_GAME_CATALOG};
use crate::saved_presets::{compact_preset_title, SavedPreset};
use crate::state::{preset_short_name, PRESETS};

use super::game_icons::{game_icon_for_exe, game_icon_for_rule, render_game_icon};
use super::{motion, palette, render_scroll_edge_feathers, MoondropAppView, ScrollTarget};

/// Preset selector ordering tailored for Game Mode rule mapping (`FPS 1`, `FPS 2`, `Music`, `3A Cinema`, `Default`).
pub const GAME_MODE_PRESET_ORDER: [u8; 5] = [3, 4, 1, 2, 0];

/// Returns `true` when `rule` matches the user's case-insensitive search query against
/// its display name, `.exe` name, or mapped preset label.
pub fn rule_matches_query(rule: &GameRule, query: &str) -> bool {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    let preset_label = preset_short_name(rule.preset_index).to_ascii_lowercase();
    rule.display_name.to_ascii_lowercase().contains(&needle)
        || rule.exe_name.to_ascii_lowercase().contains(&needle)
        || preset_label.contains(&needle)
}

/// Derives a display name from explicit user input or falls back to the normalized `.exe` stem.
pub fn derive_display_name(exe_input: &str, display_input: &str) -> String {
    let trimmed_display = display_input.trim();
    if !trimmed_display.is_empty() {
        return trimmed_display.to_string();
    }
    let norm = normalize_exe_name(exe_input);
    norm.trim_end_matches(".exe").to_string()
}

/// Filters running process names by an optional case-insensitive search needle.
pub fn filter_running_exes(running: &[String], query: &str) -> Vec<String> {
    let needle = query.trim().to_ascii_lowercase();
    running
        .iter()
        .filter(|exe| needle.is_empty() || exe.to_ascii_lowercase().contains(&needle))
        .cloned()
        .collect()
}

fn preset_accent_hex(preset_index: u8) -> u32 {
    PRESETS
        .iter()
        .find(|p| p.index == preset_index)
        .map(|p| p.accent_hex)
        .unwrap_or(palette::ACCENT)
}

fn rule_target_label(
    rule: &GameRule,
    official_presets: &[SavedPreset],
    saved_presets: &[SavedPreset],
) -> String {
    if let Some(saved_id) = rule.saved_preset_id.as_deref() {
        if let Some(saved) = saved_presets
            .iter()
            .chain(official_presets.iter())
            .find(|p| p.id == saved_id)
        {
            return format!("★ {}", compact_preset_title(&saved.title));
        }
    }
    preset_short_name(rule.preset_index).to_string()
}

/// Renders the Auto Game Mode view: master toggles, live detection pill, Add/Map Game form
/// with expandable running `.exe` picker, and searchable rule list.
pub fn render_game_mode_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let status = &view.game_status;
    let enabled = status.enabled;
    let revert_on_exit = status.revert_on_exit;
    let default_preset = status.default_preset_index;
    let selected_preset = view.game_selected_preset;
    let selected_saved_id = view.game_selected_saved_preset_id.as_deref();

    let search_query = view.game_search_input.read(cx).value().to_string();
    let needle_lc = search_query.trim().to_ascii_lowercase();
    let total_rules = status.rules.len();
    let filtered_rules: Vec<GameRule> = status
        .rules
        .iter()
        .filter(|r| {
            rule_matches_query(r, &search_query)
                || (!needle_lc.is_empty()
                    && rule_target_label(r, &view.official_presets, &view.saved_presets)
                        .to_ascii_lowercase()
                        .contains(&needle_lc))
        })
        .cloned()
        .collect();
    let filtered_count = filtered_rules.len();

    let detected_game = status
        .detected_game_name
        .clone()
        .or_else(|| status.detected_exe.clone());
    let detected_exe = status.detected_exe.clone();
    let detected_preset: Option<String> = status
        .active_rule_saved_preset_id
        .as_deref()
        .and_then(|id| view.saved_preset_title(id))
        .map(|t| format!("★ {t}"))
        .or_else(|| {
            status
                .active_rule_preset
                .map(|i| preset_short_name(i).to_string())
        });

    let picker_open = view.game_picker_open;
    let picker_loading = view.game_picker_loading;
    let exe_input_query = view.game_exe_input.read(cx).value().to_string();
    let filtered_running = filter_running_exes(&view.running_exes, &exe_input_query);

    div()
        .w_full()
        .px(px(24.0))
        .py(px(20.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            // 1. Engine controls + live Active Game pill card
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
                        .w_full()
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
                                        .child(s.game_title),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.game_subtitle),
                                ),
                        )
                        .child(render_active_game_pill(
                            enabled,
                            detected_game,
                            detected_exe,
                            detected_preset,
                            s,
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(rgb(palette::BORDER_SUBTLE))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(20.0))
                                .child(
                                    Switch::new("game-mode-master-switch")
                                        .checked(enabled)
                                        .label(s.game_master_switch)
                                        .on_click(cx.listener(
                                            |this, checked: &bool, _window, cx| {
                                                this.set_game_mode_enabled(*checked, cx);
                                            },
                                        )),
                                )
                                .child(
                                    Switch::new("game-mode-revert-switch")
                                        .checked(revert_on_exit)
                                        .label(s.game_revert_switch)
                                        .on_click(cx.listener(
                                            |this, checked: &bool, _window, cx| {
                                                this.set_game_mode_revert_on_exit(*checked, cx);
                                            },
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.game_exit_preset),
                                )
                                .children(GAME_MODE_PRESET_ORDER.into_iter().map(|preset_idx| {
                                    let is_default = default_preset == preset_idx;
                                    let btn = Button::new(SharedString::from(format!(
                                        "default-revert-preset-{preset_idx}"
                                    )))
                                    .xsmall()
                                    .label(preset_short_name(preset_idx))
                                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                                        this.set_game_mode_default_preset(preset_idx, cx);
                                    }));
                                    if is_default {
                                        btn.primary()
                                    } else {
                                        btn.secondary()
                                    }
                                })),
                        ),
                ),
        )
        .child(
            // Split 2-column Studio Obsidian workbench: Left = Assign Game → EQ, Right = Your Assigned Rules
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(14.0))
                .child(
                    // 2. Add / Map Game form + Running .exe picker
                    div()
                        .flex_1()
                        .min_w(px(360.0))
                        .overflow_hidden()
                        .p(px(16.0))
                        .rounded(px(10.0))
                        .bg(rgb(palette::BG_TILE))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_PRIMARY))
                                                .child(s.game_assign_title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(rgb(palette::TEXT_SECONDARY))
                                                .child(s.game_assign_steps),
                                        ),
                                )
                                .child(
                                    div().flex_shrink_0().child(
                                        Button::new("toggle-running-exe-picker")
                                            .secondary()
                                            .small()
                                            .loading(picker_loading)
                                            .label(if picker_open {
                                                s.game_hide_running
                                            } else {
                                                s.game_show_running
                                            })
                                            .on_click(cx.listener(|this, _ev, window, cx| {
                                                this.toggle_running_exe_picker(window, cx);
                                            })),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(210.0))
                                        .child(Input::new(&view.game_exe_input).small()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(190.0))
                                        .child(Input::new(&view.game_display_input).small()),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child(s.game_quick_fill_hint),
                                )
                                .child(div().w_full().flex().flex_wrap().gap(px(6.0)).children(
                                    KNOWN_GAME_CATALOG.iter().enumerate().map(
                                        |(c_idx, (exe, title))| {
                                            let is_filled =
                                                normalize_exe_name(&exe_input_query) == *exe;
                                            let exe_str = (*exe).to_string();
                                            let title_str = (*title).to_string();
                                            let icon = game_icon_for_exe(exe);

                                            div()
                                                .id(SharedString::from(format!(
                                                    "quick-fill-game-{c_idx}"
                                                )))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(px(6.0))
                                                .bg(if is_filled {
                                                    rgba(palette::ACCENT_SOFT)
                                                } else {
                                                    rgb(palette::BG_PANEL)
                                                })
                                                .border_1()
                                                .border_color(if is_filled {
                                                    rgb(palette::ACCENT)
                                                } else {
                                                    rgb(palette::BORDER_PANEL)
                                                })
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(rgb(palette::BG_HOVER))
                                                        .border_color(rgb(palette::ACCENT))
                                                })
                                                .active(|s| s.bg(rgb(palette::BG_PANEL)))
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .when_some(icon, |chip, img_arc| {
                                                    chip.child(render_game_icon(
                                                        img_arc, 16.0, 4.0, 0xffffff22,
                                                    ))
                                                })
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(if is_filled {
                                                            rgb(palette::TEXT_PRIMARY)
                                                        } else {
                                                            rgb(palette::TEXT_SECONDARY)
                                                        })
                                                        .child(*title),
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _ev, window, cx| {
                                                        this.quick_fill_game(
                                                            &exe_str, &title_str, window, cx,
                                                        );
                                                    },
                                                ))
                                        },
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .w_full()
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
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(
                                                    if selected_preset.is_none()
                                                        && selected_saved_id.is_none()
                                                    {
                                                        rgb(palette::WARNING)
                                                    } else {
                                                        rgb(palette::TEXT_SECONDARY)
                                                    },
                                                )
                                                .child(
                                                    if selected_preset.is_none()
                                                        && selected_saved_id.is_none()
                                                    {
                                                        s.game_pick_eq_prompt
                                                    } else {
                                                        s.game_assigned_eq_label
                                                    },
                                                ),
                                        )
                                        .children(GAME_MODE_PRESET_ORDER.into_iter().map(
                                            |preset_idx| {
                                                let is_selected = selected_saved_id.is_none()
                                                    && selected_preset == Some(preset_idx);
                                                let btn = Button::new(SharedString::from(format!(
                                                    "form-preset-{preset_idx}"
                                                )))
                                                .small()
                                                .label(preset_short_name(preset_idx))
                                                .on_click(cx.listener(
                                                    move |this, _ev, _window, cx| {
                                                        this.game_selected_preset =
                                                            Some(preset_idx);
                                                        this.game_selected_saved_preset_id = None;
                                                        cx.notify();
                                                    },
                                                ));
                                                if is_selected {
                                                    btn.primary()
                                                } else {
                                                    btn.secondary()
                                                }
                                            },
                                        ))
                                        .children(
                                            view.official_presets
                                                .iter()
                                                .chain(view.saved_presets.iter())
                                                .enumerate()
                                                .map(|(s_idx, saved)| {
                                                    let is_selected = selected_saved_id
                                                        == Some(saved.id.as_str());
                                                    let id_click = saved.id.clone();
                                                    let btn = Button::new(SharedString::from(
                                                        format!("form-saved-preset-{s_idx}"),
                                                    ))
                                                    .small()
                                                    .label(format!(
                                                        "★ {}",
                                                        compact_preset_title(&saved.title)
                                                    ))
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _window, cx| {
                                                            this.game_selected_preset = None;
                                                            this.game_selected_saved_preset_id =
                                                                Some(id_click.clone());
                                                            cx.notify();
                                                        },
                                                    ));
                                                    if is_selected {
                                                        btn.primary()
                                                    } else {
                                                        btn.secondary()
                                                    }
                                                }),
                                        ),
                                )
                                .child(
                                    Button::new("add-update-game-rule")
                                        .primary()
                                        .small()
                                        .disabled(
                                            normalize_exe_name(&exe_input_query).is_empty()
                                                || (selected_preset.is_none()
                                                    && selected_saved_id.is_none()),
                                        )
                                        .label(s.game_assign_btn)
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.submit_game_rule_form(window, cx);
                                        })),
                                ),
                        )
                        .child(render_running_exe_picker(
                            picker_open,
                            &filtered_running,
                            view.running_exes.len(),
                            picker_loading,
                            &view.running_exes_scroll_handle,
                            s,
                            cx,
                        )),
                )
                .child(
                    // 3. Searchable rules list card
                    div()
                        .flex_1()
                        .min_w(px(320.0))
                        .overflow_hidden()
                        .p(px(16.0))
                        .rounded(px(10.0))
                        .bg(rgb(palette::BG_TILE))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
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
                                                .child(s.game_rules_title),
                                        )
                                        .child(
                                            div()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(99.0))
                                                .bg(rgb(palette::BG_ELEVATED))
                                                .border_1()
                                                .border_color(rgb(palette::BORDER_SUBTLE))
                                                .text_size(px(11.0))
                                                .text_color(rgb(palette::TEXT_SECONDARY))
                                                .child(format!("{filtered_count} / {total_rules}")),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .w(px(230.0))
                                                .child(Input::new(&view.game_search_input).small()),
                                        )
                                        .child(
                                            Button::new("reset-game-rules")
                                                .secondary()
                                                .small()
                                                .disabled(total_rules == 0)
                                                .label(s.game_clear_all)
                                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                                    this.reset_game_rules(cx);
                                                })),
                                        ),
                                ),
                        )
                        .child({
                            let rules_offset_y: f32 =
                                view.game_rules_scroll_handle.offset().y.into();
                            let rules_max_y: f32 =
                                view.game_rules_scroll_handle.max_offset().y.into();
                            div()
                                .relative()
                                .w_full()
                                .rounded(px(8.0))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("game-rules-scroll")
                                        .w_full()
                                        .max_h(px(340.0))
                                        .overflow_y_scroll()
                                        .track_scroll(&view.game_rules_scroll_handle)
                                        .lock_scroll_axis()
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_col()
                                                .gap(px(6.0))
                                                .on_scroll(cx.listener(
                                                    |this, event, window, cx| {
                                                        this.handle_scroll_wheel_for(
                                                            ScrollTarget::GameRules,
                                                            event,
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .when(filtered_rules.is_empty(), |list| {
                                                    list.child(
                                                        div()
                                                            .w_full()
                                                            .px(px(16.0))
                                                            .py(px(22.0))
                                                            .rounded(px(8.0))
                                                            .bg(rgb(palette::BG_PANEL))
                                                            .border_1()
                                                            .border_color(rgb(
                                                                palette::BORDER_PANEL,
                                                            ))
                                                            .text_center()
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(palette::TEXT_MUTED))
                                                            .child(if total_rules == 0 {
                                                                s.game_rules_empty
                                                            } else {
                                                                s.game_rules_no_match
                                                            }),
                                                    )
                                                })
                                                .children(
                                                    filtered_rules.into_iter().enumerate().map(
                                                        |(idx, rule)| {
                                                            let is_newly_added =
                                                                view.game_rule_add_gen > 0
                                                                    && view
                                                                        .last_added_game_rule_exe
                                                                        .as_deref()
                                                                        .is_some_and(|e| {
                                                                            e.eq_ignore_ascii_case(
                                                                                &rule.exe_name,
                                                                            )
                                                                        });
                                                            render_game_rule_row(
                                                                idx,
                                                                rule,
                                                                &view.official_presets,
                                                                &view.saved_presets,
                                                                status.detected_exe.as_deref(),
                                                                is_newly_added,
                                                                view.game_rule_add_gen,
                                                                s,
                                                                cx,
                                                            )
                                                        },
                                                    ),
                                                ),
                                        ),
                                )
                                .child(render_scroll_edge_feathers(
                                    rules_offset_y,
                                    rules_max_y,
                                    palette::BG_TILE,
                                    palette::BG_PANEL,
                                    true,
                                ))
                                .vertical_scrollbar(&view.game_rules_scroll_handle)
                        }),
                ),
        )
}

fn render_active_game_pill(
    enabled: bool,
    detected_game: Option<String>,
    detected_exe: Option<String>,
    detected_preset: Option<String>,
    s: &'static crate::i18n::Strings,
) -> impl IntoElement {
    if let Some(name) = detected_game {
        let detail = match (detected_exe, detected_preset) {
            (Some(exe), Some(preset)) => format!("{exe} • {preset}"),
            (None, Some(preset)) => format!("EQ → {preset}"),
            (Some(exe), None) => exe,
            (None, None) => "Detected".to_string(),
        };
        div()
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(99.0))
            .bg(rgba(0x34d3991e))
            .border_1()
            .border_color(rgba(0x34d39966))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .size(px(8.0))
                    .rounded(px(99.0))
                    .bg(rgb(palette::SUCCESS)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette::TEXT_PRIMARY))
                    .child(format!("Active Game: {name}")),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(palette::SUCCESS))
                    .child(detail),
            )
    } else {
        let (dot_color, label) = if enabled {
            (rgb(palette::ACCENT), s.game_active_none)
        } else {
            (rgb(palette::TEXT_MUTED), s.auto_detect_paused)
        };
        div()
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(99.0))
            .bg(rgb(palette::BG_PANEL))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().size(px(8.0)).rounded(px(99.0)).bg(dot_color))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(palette::TEXT_SECONDARY))
                    .child(label),
            )
    }
}

fn render_running_exe_picker(
    open: bool,
    exes: &[String],
    total_count: usize,
    loading: bool,
    scroll_handle: &ScrollHandle,
    s: &'static crate::i18n::Strings,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let target = if open { 1.0_f32 } else { 0.0_f32 };
    let run_offset_y: f32 = scroll_handle.offset().y.into();
    let run_max_y: f32 = scroll_handle.max_offset().y.into();
    let inner = div()
        .w_full()
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(rgb(palette::BG_PANEL))
        .border_1()
        .border_color(rgb(palette::BORDER_PANEL))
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
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(if loading {
                            s.game_scanning_procs.to_string()
                        } else {
                            format!("{} ({} / {total_count})", s.game_show_running, exes.len())
                        }),
                )
                .child(
                    Button::new("rescan-running-exes")
                        .ghost()
                        .xsmall()
                        .disabled(loading)
                        .label(s.game_rescan)
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.refresh_running_exes(window, cx);
                        })),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id("running-exes-scroll")
                        .w_full()
                        .max_h(px(136.0))
                        .overflow_y_scroll()
                        .track_scroll(scroll_handle)
                        .lock_scroll_axis()
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_wrap()
                                .gap(px(6.0))
                                .on_scroll(cx.listener(|this, event, window, cx| {
                                    this.handle_scroll_wheel_for(
                                        ScrollTarget::RunningExes,
                                        event,
                                        window,
                                        cx,
                                    );
                                }))
                                .when(loading && exes.is_empty(), |el| {
                                    const CHIP_WIDTHS: [f32; 8] =
                                        [74.0, 102.0, 86.0, 118.0, 68.0, 96.0, 82.0, 108.0];
                                    el.children(CHIP_WIDTHS.into_iter().enumerate().map(
                                        |(idx, w)| {
                                            div()
                                                .w(px(w))
                                                .h(px(24.0))
                                                .rounded(px(6.0))
                                                .with_animation(
                                                    ("running-exe-skel", idx),
                                                    motion::skeleton_animation(),
                                                    move |chip, phase| {
                                                        chip.bg(motion::skeleton_shimmer_bg(
                                                            phase, idx,
                                                        ))
                                                    },
                                                )
                                        },
                                    ))
                                })
                                .when(exes.is_empty() && !loading, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(rgb(palette::TEXT_MUTED))
                                            .child(s.game_no_procs),
                                    )
                                })
                                .children(exes.iter().enumerate().map(|(idx, exe)| {
                                    let exe_click = exe.clone();
                                    div()
                                        .id(SharedString::from(format!("running-exe-chip-{idx}")))
                                        .px(px(9.0))
                                        .py(px(4.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(palette::BG_TILE))
                                        .border_1()
                                        .border_color(rgb(palette::BORDER))
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(rgb(palette::TEXT_PRIMARY))
                                        .hover(|s| {
                                            s.bg(rgba(palette::ACCENT_SOFT))
                                                .border_color(rgb(palette::ACCENT))
                                                .text_color(rgb(palette::ACCENT))
                                        })
                                        .active(|s| s.bg(rgb(palette::BG_PANEL)))
                                        .on_click(cx.listener(move |this, _ev, window, cx| {
                                            this.select_running_exe(&exe_click, window, cx);
                                        }))
                                        .child(exe.clone())
                                })),
                        ),
                )
                .child(render_scroll_edge_feathers(
                    run_offset_y,
                    run_max_y,
                    palette::BG_PANEL,
                    palette::BG_APP,
                    true,
                ))
                .vertical_scrollbar(scroll_handle),
        );

    div().w_full().overflow_hidden().with_spring(
        "running-exe-picker-expander",
        SpringAnimation::new(motion::SPRING_SIDEBAR).to(target),
        move |outer, progress| {
            let (max_h_px, mt_px, content_opacity) = motion::expander_metrics(progress, 196.0, 4.0);
            if max_h_px <= 0.5 {
                outer.h(px(0.0)).mt(px(0.0))
            } else {
                outer
                    .max_h(px(max_h_px))
                    .mt(px(mt_px))
                    .child(inner.opacity(content_opacity))
            }
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn render_game_rule_row(
    idx: usize,
    rule: GameRule,
    official_presets: &[SavedPreset],
    saved_presets: &[SavedPreset],
    active_detected_exe: Option<&str>,
    is_newly_added: bool,
    add_gen: u64,
    s: &'static crate::i18n::Strings,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let is_detected = active_detected_exe
        .map(|d| d.eq_ignore_ascii_case(&rule.exe_name))
        .unwrap_or(false);
    let accent = if rule.saved_preset_id.is_some() {
        palette::ACCENT
    } else {
        preset_accent_hex(rule.preset_index)
    };
    let accent_soft = (accent << 8) | 0x22;
    let accent_border = (accent << 8) | 0x66;
    let preset_label = rule_target_label(&rule, official_presets, saved_presets);
    let rule_icon = game_icon_for_rule(
        rule.saved_preset_id.as_deref(),
        &rule.exe_name,
        &rule.display_name,
    );

    let exe_spring_key = rule.exe_name.clone();
    let exe_for_toggle = rule.exe_name.clone();
    let display_for_toggle = rule.display_name.clone();
    let preset_for_toggle = rule.preset_index;
    let saved_for_toggle = rule.saved_preset_id.clone();

    let exe_for_edit = rule.exe_name.clone();
    let display_for_edit = rule.display_name.clone();
    let preset_for_edit = rule.preset_index;
    let saved_for_edit = rule.saved_preset_id.clone();

    let exe_for_delete = rule.exe_name.clone();
    let rule_for_ctx = rule.clone();
    let enabled_target = if rule.enabled { 1.0_f32 } else { 0.0_f32 };

    let row = div()
        .id(SharedString::from(format!("game-rule-row-{idx}")))
        .w_full()
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(8.0))
        .border_1()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_game_rule_context_menu(rule_for_ctx.clone(), ev.position, window, cx);
            }),
        )
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(div().size(px(8.0)).rounded(px(99.0)).bg(if is_detected {
                    rgb(palette::SUCCESS)
                } else if rule.enabled {
                    rgb(accent)
                } else {
                    rgb(palette::TEXT_MUTED)
                }))
                .when_some(rule_icon, |row, icon| {
                    row.child(render_game_icon(
                        icon,
                        28.0,
                        7.0,
                        if is_detected { 0x34d399cc } else { 0xffffff22 },
                    ))
                })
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
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if rule.enabled {
                                            rgb(palette::TEXT_PRIMARY)
                                        } else {
                                            rgb(palette::TEXT_MUTED)
                                        })
                                        .child(rule.display_name),
                                )
                                .when(is_detected, |el| {
                                    el.child(
                                        div()
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(99.0))
                                            .bg(rgb(palette::SUCCESS))
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(0x0b1220))
                                            .child("LIVE"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(rule.exe_name),
                        ),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(99.0))
                        .bg(rgba(accent_soft))
                        .border_1()
                        .border_color(rgba(accent_border))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(accent))
                        .child(preset_label),
                )
                .child(
                    Switch::new(SharedString::from(format!("rule-toggle-{idx}")))
                        .checked(rule.enabled)
                        .on_click(cx.listener(move |this, checked: &bool, _window, cx| {
                            this.toggle_game_rule(
                                &exe_for_toggle,
                                &display_for_toggle,
                                preset_for_toggle,
                                saved_for_toggle.clone(),
                                *checked,
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("rule-edit-{idx}")))
                        .ghost()
                        .xsmall()
                        .label(s.game_edit)
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            this.load_rule_into_form(
                                &exe_for_edit,
                                &display_for_edit,
                                preset_for_edit,
                                saved_for_edit.clone(),
                                window,
                                cx,
                            );
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("rule-delete-{idx}")))
                        .danger()
                        .xsmall()
                        .label(s.game_delete)
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.delete_game_rule(&exe_for_delete, cx);
                        })),
                ),
        )
        .with_spring(
            SharedString::from(format!("game-rule-enabled-{exe_spring_key}")),
            SpringAnimation::new(motion::SPRING_SNAP).to(enabled_target),
            move |card, emphasis| {
                let t = emphasis.clamp(0.0, 1.0);
                if is_detected {
                    card.bg(rgba(0x34d39916))
                        .border_color(rgba(0x34d39966))
                        .opacity(motion::lerp_f32(0.75, 1.0, t))
                } else {
                    let bg =
                        motion::lerp_rgb_alpha(palette::BG_APP, 0xFF, palette::BG_PANEL, 0xFF, t);
                    let border = motion::lerp_rgb_alpha(
                        palette::BORDER_SUBTLE,
                        0xFF,
                        palette::BORDER_PANEL,
                        0xFF,
                        t,
                    );
                    card.bg(bg)
                        .border_color(border)
                        .opacity(motion::lerp_f32(0.72, 1.0, t))
                }
            },
        );

    if is_newly_added {
        div()
            .relative()
            .w_full()
            .child(row)
            .with_animation(
                ("game-rule-added-enter", add_gen),
                motion::enter_animation(motion::DURATION_PANEL),
                |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
            )
            .into_any_element()
    } else {
        row.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_matches_query_checks_display_name_exe_and_preset_case_insensitively() {
        let rule = GameRule {
            exe_name: "cs2.exe".to_string(),
            display_name: "Counter-Strike 2".to_string(),
            preset_index: 3,
            saved_preset_id: None,
            enabled: true,
        };

        assert!(rule_matches_query(&rule, ""));
        assert!(rule_matches_query(&rule, "   "));
        assert!(rule_matches_query(&rule, "counter"));
        assert!(rule_matches_query(&rule, "CS2.EXE"));
        assert!(rule_matches_query(&rule, "fps 1"));
        assert!(!rule_matches_query(&rule, "valorant"));
        assert!(!rule_matches_query(&rule, "music"));
    }

    #[test]
    fn derive_display_name_uses_custom_title_or_falls_back_to_exe_stem() {
        assert_eq!(derive_display_name("cs2.exe", "CS 2"), "CS 2");
        assert_eq!(derive_display_name("C:\\Games\\R5Apex.EXE", "  "), "r5apex");
        assert_eq!(derive_display_name("eldenring", ""), "eldenring");
        assert_eq!(derive_display_name("   ", ""), "");
    }

    #[test]
    fn filter_running_exes_filters_case_insensitively() {
        let exes = vec![
            "cs2.exe".to_string(),
            "explorer.exe".to_string(),
            "VALORANT-Win64-Shipping.exe".to_string(),
        ];
        assert_eq!(filter_running_exes(&exes, "").len(), 3);
        assert_eq!(
            filter_running_exes(&exes, "val"),
            vec!["VALORANT-Win64-Shipping.exe".to_string()]
        );
        assert!(filter_running_exes(&exes, "nomatch").is_empty());
    }
}
