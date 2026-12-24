use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{
    canvas, div, fill, point, prelude::FluentBuilder as _, px, rgb, rgba, size, Bounds, Context,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Window,
};

use crate::i18n::Language;
use crate::icon::{IconGlyph, IconShape, RgbaImage};
use crate::saved_presets::{AppFont, DefaultTab, GAME_POLL_INTERVAL_OPTIONS};
use crate::updater;

use super::presets_view::format_vid_pid;
use super::{
    nav_tab_for_default, page_slot, palette, render_sliding_segmented_control, MoondropAppView,
    SegmentedOption, SegmentedTone, SettingsSection, UpdateState,
};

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
    (IconShape::Circle, "circle"),
    (IconShape::Squircle, "squircle"),
    (IconShape::None, "clear"),
];

const GLYPH_OPTIONS: [(IconGlyph, &str); 4] = [
    (IconGlyph::Headphone, "iem"),
    (IconGlyph::Bolt, "bolt"),
    (IconGlyph::Wave, "eq"),
    (IconGlyph::Text, "text"),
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

fn section_card(title: &'static str, subtitle: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .w_full()
        .p(px(14.0))
        .rounded(px(10.0))
        .bg(rgb(palette::BG_TILE))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .flex()
        .flex_col()
        .gap(px(9.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_PRIMARY))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(subtitle.into()),
                ),
        )
}

fn setting_row(
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .w_full()
        .px(px(13.0))
        .py(px(9.5))
        .rounded(px(8.0))
        .bg(rgb(palette::BG_PANEL))
        .border_1()
        .border_color(rgb(palette::BORDER_PANEL))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(220.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_PRIMARY))
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(palette::TEXT_SECONDARY))
                        .child(desc.into()),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

/// Update status with the one action that makes sense right now, plus the automatic check.
fn render_updates_card(
    view: &MoondropAppView,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let lang = view.language;
    let status = match &view.update {
        UpdateState::Idle => lang.update_not_checked().to_string(),
        UpdateState::Checking => lang.update_checking().to_string(),
        UpdateState::UpToDate => lang.update_up_to_date(updater::CURRENT_VERSION),
        UpdateState::Available(release) => lang.update_available(&release.version),
        UpdateState::Downloading { received, total } => {
            let received = received.load(std::sync::atomic::Ordering::Relaxed);
            lang.update_downloading(received * 100 / (*total).max(1))
        }
        UpdateState::Installing => lang.update_starting_installer().to_string(),
        UpdateState::Failed(err) => lang.update_failed(err),
    };
    let button = Button::new("settings-update-action").small();
    let action = match &view.update {
        UpdateState::Available(release) => match release.installer.clone() {
            Some(installer) if updater::is_installed_copy() => button
                .primary()
                .label(lang.update_btn_install())
                .on_click(cx.listener(move |this, _ev, window, cx| {
                    this.install_update(installer.clone(), window, cx);
                })),
            // A portable copy, or a release without an installer we can verify.
            _ => button
                .primary()
                .label(lang.update_btn_page())
                .on_click(|_ev, _window, cx| cx.open_url(updater::DOWNLOAD_PAGE)),
        },
        state => button
            .secondary()
            .loading(state.is_busy())
            .disabled(state.is_busy())
            .label(lang.update_btn_check())
            .on_click(cx.listener(|this, _ev, window, cx| {
                this.check_for_updates(false, window, cx);
            })),
    };
    section_card(lang.update_title(), lang.update_idle())
        .child(setting_row(
            status,
            format!(
                "{} {}",
                lang.strings().about_app_version,
                updater::CURRENT_VERSION
            ),
            action,
        ))
        .child(setting_row(
            lang.update_auto_title(),
            lang.update_auto_desc(),
            Switch::new("settings-auto-update-switch")
                .checked(view.auto_update_check)
                .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                    this.set_auto_update_check(*checked, cx);
                })),
        ))
}

fn about_meta_row(label: &'static str, value: impl Into<SharedString>) -> impl IntoElement {
    div()
        .w_full()
        .px(px(12.0))
        .py(px(8.5))
        .rounded(px(7.0))
        .bg(rgb(palette::BG_PANEL))
        .border_1()
        .border_color(rgb(palette::BORDER_PANEL))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(rgb(palette::TEXT_SECONDARY))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette::TEXT_PRIMARY))
                .child(value.into()),
        )
}

/// Renders the expanded 6-card 1Terminal-style Settings Center & Live Tray Icon Editor view.
pub fn render_settings_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let active_lang = view.language;
    let animations_enabled = view.animations_enabled;
    let sidebar_collapsed = view.sidebar_collapsed;
    let autostart = view.autostart_enabled;
    let lightweight = view.lightweight_mode;
    let default_tab = view.default_tab;
    let auto_pre_gain = view.auto_pre_gain_enabled;
    let poll_interval = view.game_poll_interval_secs;
    let game_toast = view.game_switch_toast_enabled;
    let confirm_reset = view.settings_confirm_reset;

    let spec = &view.icon_spec;
    let preview_img = view.icon_preview.clone();
    let is_text_glyph = spec.glyph == IconGlyph::Text;

    let config_dir_display = view.backend.data_dir_path().display().to_string();
    let status = &view.device_status;
    let device_fw_value = if status.connected {
        format!("{} · FW {}", status.product_name, status.firmware_version)
    } else {
        s.offline.to_string()
    };
    let usb_id_value = if status.connected {
        format_vid_pid(status.vendor_id, status.product_id)
    } else {
        "35D8:011B".to_string()
    };

    // Unified interruptible sliding segmented controls
    let lang_selected_ix = Language::ALL
        .iter()
        .position(|&l| l == active_lang)
        .unwrap_or(0);
    let lang_options: Vec<SegmentedOption> = Language::ALL
        .into_iter()
        .map(|lang| SegmentedOption {
            id: SharedString::from(format!("settings-lang-{}", lang.code())),
            label: SharedString::from(lang.native_name()),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, window, cx| {
                this.set_language(lang, window, cx);
            })),
        })
        .collect();

    let font_options: Vec<SegmentedOption> = AppFont::ALL
        .into_iter()
        .map(|font| SegmentedOption {
            id: SharedString::from(format!("settings-font-{font:?}")),
            label: SharedString::from(match font {
                AppFont::Cute => active_lang.settings_font_cute(),
                AppFont::System => active_lang.settings_font_system(),
            }),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                this.set_font(font, cx);
            })),
        })
        .collect();

    let default_tab_selected_ix = DefaultTab::ALL
        .iter()
        .position(|&t| t == default_tab)
        .unwrap_or(0);
    let default_tab_options: Vec<SegmentedOption> = DefaultTab::ALL
        .into_iter()
        .map(|tab| {
            let label = nav_tab_for_default(tab).localized_label(s);
            SegmentedOption {
                id: SharedString::from(format!("settings-default-tab-{:?}", tab)),
                label: SharedString::from(label),
                disabled: false,
                on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                    this.set_default_tab(tab, cx);
                })),
            }
        })
        .collect();

    let poll_selected_ix = GAME_POLL_INTERVAL_OPTIONS
        .iter()
        .position(|&secs| secs == poll_interval)
        .unwrap_or(0);
    let poll_interval_options: Vec<SegmentedOption> = GAME_POLL_INTERVAL_OPTIONS
        .into_iter()
        .map(|secs| SegmentedOption {
            id: SharedString::from(format!("settings-poll-{secs}s")),
            label: SharedString::from(format!("{secs}s")),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                this.set_game_poll_interval_secs(secs, cx);
            })),
        })
        .collect();

    let shape_selected_ix = SHAPE_OPTIONS
        .iter()
        .position(|(sh, _)| *sh == spec.shape)
        .unwrap_or(0);
    let shape_options: Vec<SegmentedOption> = SHAPE_OPTIONS
        .into_iter()
        .map(|(shape, id_key)| {
            let label = match shape {
                IconShape::Circle => s.shape_circle,
                IconShape::Squircle => s.shape_squircle,
                IconShape::None => s.shape_clear,
            };
            SegmentedOption {
                id: SharedString::from(format!("icon-shape-{id_key}")),
                label: SharedString::from(label),
                disabled: false,
                on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                    this.set_icon_shape(shape, cx);
                })),
            }
        })
        .collect();

    let glyph_selected_ix = GLYPH_OPTIONS
        .iter()
        .position(|(g, _)| *g == spec.glyph)
        .unwrap_or(0);
    let glyph_options: Vec<SegmentedOption> = GLYPH_OPTIONS
        .into_iter()
        .map(|(glyph, id_key)| {
            let label = match glyph {
                IconGlyph::Headphone => s.glyph_iem,
                IconGlyph::Bolt => s.glyph_bolt,
                IconGlyph::Wave => s.glyph_eq,
                IconGlyph::Text => s.glyph_text,
            };
            SegmentedOption {
                id: SharedString::from(format!("icon-glyph-{id_key}")),
                label: SharedString::from(label),
                disabled: false,
                on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                    this.set_icon_glyph(glyph, cx);
                })),
            }
        })
        .collect();

    let section = view.settings_section;
    let section_options = SettingsSection::ALL
        .into_iter()
        .map(|target| SegmentedOption {
            id: SharedString::from(format!("settings-section-{target:?}")),
            label: SharedString::from(match target {
                SettingsSection::General => active_lang.settings_section_general(),
                SettingsSection::Startup => active_lang.settings_section_startup(),
                SettingsSection::Audio => active_lang.settings_section_audio(),
                SettingsSection::Backup => active_lang.settings_section_backup(),
                SettingsSection::TrayIcon => active_lang.settings_section_icon(),
                SettingsSection::About => active_lang.settings_section_about(),
            }),
            disabled: false,
            on_click: Box::new(cx.listener(move |this, _ev, _window, cx| {
                this.set_settings_section(target, cx);
            })),
        })
        .collect();

    page_slot()
        .px(px(24.0))
        .py(px(16.0))
        .gap(px(12.0))
        // Page header + section tabs
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::TEXT_PRIMARY))
                        .child(s.settings_title),
                )
                .child(render_sliding_segmented_control(
                    "settings-section-seg",
                    SettingsSection::ALL.iter().position(|&t| t == section),
                    96.0,
                    false,
                    SegmentedTone::Cyan,
                    section_options,
                )),
        )
        // 1. Language & Appearance Card
        .when(section == SettingsSection::General, |page| {
            page.child(
                section_card(
                    s.settings_lang_appearance_title,
                    s.settings_lang_appearance_desc,
                )
                .child(setting_row(
                    s.settings_lang_title,
                    s.settings_lang_desc,
                    render_sliding_segmented_control(
                        "settings-lang-seg",
                        Some(lang_selected_ix),
                        74.0,
                        false,
                        SegmentedTone::Cyan,
                        lang_options,
                    ),
                ))
                .child(setting_row(
                    active_lang.settings_font_title(),
                    active_lang.settings_font_desc(),
                    render_sliding_segmented_control(
                        "settings-font-seg",
                        AppFont::ALL.iter().position(|&f| f == view.font),
                        74.0,
                        false,
                        SegmentedTone::Cyan,
                        font_options,
                    ),
                ))
                .child(setting_row(
                    s.settings_animations_title,
                    s.settings_animations_desc,
                    Switch::new("settings-animations-switch")
                        .checked(animations_enabled)
                        .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                            this.set_animations_enabled(*checked, cx);
                        })),
                ))
                .child(setting_row(
                    s.settings_sidebar_collapsed_title,
                    s.settings_sidebar_collapsed_desc,
                    Switch::new("settings-sidebar-collapsed-switch")
                        .checked(sidebar_collapsed)
                        .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                            this.set_sidebar_collapsed_pref(*checked, cx);
                        })),
                )),
            )
        })
        // 2. Startup & System Tray Card
        .when(section == SettingsSection::Startup, |page| {
            page.child(
                section_card(s.settings_startup_tray_title, s.settings_startup_tray_desc)
                    .child(setting_row(
                        s.settings_autostart_title,
                        s.settings_autostart_desc,
                        Switch::new("settings-autostart-switch")
                            .checked(autostart)
                            .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                this.set_autostart_enabled(*checked, cx);
                            })),
                    ))
                    .child(setting_row(
                        s.settings_lightweight_title,
                        s.settings_lightweight_desc,
                        Switch::new("settings-lightweight-switch")
                            .checked(lightweight)
                            .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                this.set_lightweight_mode(*checked, cx);
                            })),
                    ))
                    .child(setting_row(
                        s.settings_default_page_title,
                        s.settings_default_page_desc,
                        render_sliding_segmented_control(
                            "settings-default-tab-seg",
                            Some(default_tab_selected_ix),
                            86.0,
                            false,
                            SegmentedTone::Cyan,
                            default_tab_options,
                        ),
                    )),
            )
        })
        // 3. Audio & Auto Game Card
        .when(section == SettingsSection::Audio, |page| {
            page.child(
                section_card(s.settings_audio_game_title, s.settings_audio_game_desc)
                    .child(setting_row(
                        s.settings_auto_pre_gain_title,
                        s.settings_auto_pre_gain_desc,
                        Switch::new("settings-auto-pre-gain-switch")
                            .checked(auto_pre_gain)
                            .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                this.set_auto_pre_gain_enabled(*checked, cx);
                            })),
                    ))
                    .child(setting_row(
                        s.settings_game_interval_title,
                        s.settings_game_interval_desc,
                        render_sliding_segmented_control(
                            "settings-poll-seg",
                            Some(poll_selected_ix),
                            48.0,
                            false,
                            SegmentedTone::Cyan,
                            poll_interval_options,
                        ),
                    ))
                    .child(setting_row(
                        s.settings_game_toast_title,
                        s.settings_game_toast_desc,
                        Switch::new("settings-game-toast-switch")
                            .checked(game_toast)
                            .on_click(cx.listener(|this, checked: &bool, _window, cx| {
                                this.set_game_switch_toast_enabled(*checked, cx);
                            })),
                    )),
            )
        })
        // 4. Backup, Data & Maintenance Card
        .when(section == SettingsSection::Backup, |page| {
            page.child(
                section_card(s.settings_backup_title, s.settings_backup_card_desc)
                    .child(setting_row(
                        s.settings_backup_row_title,
                        active_lang.format_settings_backup_desc(
                            view.favorites.len(),
                            view.saved_presets.len(),
                            view.game_status.rules.len(),
                        ),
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
                    ))
                    .child(setting_row(
                        s.settings_config_folder_title,
                        config_dir_display.clone(),
                        Button::new("settings-open-config-folder")
                            .secondary()
                            .small()
                            .label(s.settings_open_config_folder)
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_config_folder(cx);
                            })),
                    ))
                    .child(setting_row(
                        s.settings_reset_prefs_title,
                        s.settings_reset_prefs_desc,
                        if confirm_reset {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Button::new("settings-reset-cancel")
                                        .ghost()
                                        .small()
                                        .label(s.settings_cancel_btn)
                                        .on_click(cx.listener(|this, _ev, _window, cx| {
                                            this.settings_confirm_reset = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("settings-reset-confirm")
                                        .danger()
                                        .small()
                                        .label(s.settings_confirm_reset_btn)
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.reset_preferences_to_defaults(window, cx);
                                        })),
                                )
                                .into_any_element()
                        } else {
                            Button::new("settings-reset-defaults")
                                .secondary()
                                .small()
                                .label(s.settings_reset_defaults_btn)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.settings_confirm_reset = true;
                                    cx.notify();
                                }))
                                .into_any_element()
                        },
                    )),
            )
        })
        // 5. Live Tray Icon Editor Card
        .when(section == SettingsSection::TrayIcon, |page| {
            page.child(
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
                                    .gap(px(2.5))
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
                                        // Shape sliding segmented control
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
                                            .child(render_sliding_segmented_control(
                                                "settings-icon-shape-seg",
                                                Some(shape_selected_ix),
                                                76.0,
                                                false,
                                                SegmentedTone::Cyan,
                                                shape_options,
                                            )),
                                    )
                                    .child(
                                        // Glyph sliding segmented control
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
                                            .child(render_sliding_segmented_control(
                                                "settings-icon-glyph-seg",
                                                Some(glyph_selected_ix),
                                                60.0,
                                                false,
                                                SegmentedTone::Cyan,
                                                glyph_options,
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
                                                            .text_color(rgb(
                                                                palette::TEXT_SECONDARY,
                                                            ))
                                                            .child(s.settings_badge_text),
                                                    )
                                                    .when(!is_text_glyph, |el| {
                                                        el.child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .text_color(rgb(
                                                                    palette::TEXT_MUTED,
                                                                ))
                                                                .child(s.settings_badge_text_hint),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div().w(px(160.0)).child(
                                                    Input::new(&view.icon_badge_input).small(),
                                                ),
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
                                                        ACCENT_SWATCHES
                                                            .into_iter()
                                                            .enumerate()
                                                            .map(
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
                                                            .when(selected, |el| el.p(px(2.0)))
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
        })
        // 6. Device & About Card
        .when(section == SettingsSection::About, |page| {
            page.child(render_updates_card(view, cx)).child(
                section_card(s.settings_about_title, s.settings_about_desc).child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(about_meta_row(
                            s.about_app_version,
                            format!("MOONDROP Hub Desktop v{}", env!("CARGO_PKG_VERSION")),
                        ))
                        .child(about_meta_row(s.about_engine, "Rust + GPUI Kit 1.0"))
                        .child(about_meta_row(s.about_device_firmware, device_fw_value))
                        .child(about_meta_row(s.about_usb_id, usb_id_value))
                        .child(about_meta_row(s.about_config_path, config_dir_display)),
                ),
            )
        })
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
