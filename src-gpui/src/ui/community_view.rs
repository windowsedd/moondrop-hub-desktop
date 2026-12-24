use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, rgb, rgba, AnimationExt as _, Context, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled, Window,
};

use crate::community::{CommunityPresetItem, CommunitySort, CommunitySource};

use super::game_icons::{game_icon_for_preset, render_game_icon};
use super::{
    motion, page_slot, palette, render_list_box, render_sliding_segmented_control, MoondropAppView,
    ScrollTarget, SegmentedOption, SegmentedTone,
};

pub const COMMUNITY_PAGE_SIZE: u32 = 12;

/// Truncates a preset description cleanly by character count without splitting UTF-8 code points.
pub fn truncate_desc(desc: &str, max_chars: usize) -> String {
    let clean = desc.trim();
    if clean.chars().count() <= max_chars {
        return clean.to_string();
    }
    let mut out: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Computes total page count (at least 1) from total items and page size.
pub fn total_pages(total: u64, page_size: u32) -> u32 {
    let size = page_size.max(1) as u64;
    total.div_ceil(size).max(1) as u32
}

pub fn render_community_view(
    view: &MoondropAppView,
    _window: &mut Window,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = view.strings();
    let connected = view.device_status.connected;
    let busy = view.busy;
    let loading = view.community_loading;
    let source = view.community_source;
    let sort = view.community_sort;
    let page = &view.community_page;
    let current_page = page.page_index.max(1);
    let max_pages = total_pages(page.total, COMMUNITY_PAGE_SIZE);

    page_slot()
        .px(px(24.0))
        .py(px(16.0))
        .gap(px(12.0))
        // Header & Search / Filter toolbar
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(12.0))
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
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(18.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette::TEXT_PRIMARY))
                                                .child(s.community_title),
                                        )
                                        .when(page.total > 0, |row| {
                                            row.child(
                                                div()
                                                    .px(px(8.0))
                                                    .py(px(2.0))
                                                    .rounded(px(99.0))
                                                    .bg(rgba(palette::ACCENT_SOFT))
                                                    .border_1()
                                                    .border_color(rgba(palette::ACCENT_BORDER))
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(palette::ACCENT))
                                                    .child(format!(
                                                        "{} {}",
                                                        page.total, s.count_presets_suffix
                                                    )),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(s.community_subtitle),
                                ),
                        )
                        .child(
                            Button::new("community-refresh")
                                .secondary()
                                .small()
                                .loading(loading)
                                .disabled(loading)
                                .label(s.community_refresh)
                                .on_click(cx.listener(|this, _ev, window, cx| {
                                    this.fetch_community_page(1, window, cx);
                                })),
                        ),
                )
                .child(
                    // Controls row: Source + Sort + Search
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child({
                            let src_selected_ix = CommunitySource::ALL
                                .iter()
                                .position(|&s_opt| s_opt == source)
                                .unwrap_or(0);
                            let src_options: Vec<SegmentedOption> = CommunitySource::ALL
                                .into_iter()
                                .map(|src| {
                                    let src_label = match src {
                                        CommunitySource::UserShared => s.community_src_shared,
                                        CommunitySource::Official => s.community_src_official,
                                    };
                                    SegmentedOption {
                                        id: SharedString::from(format!("community-src-{:?}", src)),
                                        label: SharedString::from(src_label),
                                        disabled: loading,
                                        on_click: Box::new(cx.listener(
                                            move |this, _ev, window, cx| {
                                                this.set_community_source(src, window, cx);
                                            },
                                        )),
                                    }
                                })
                                .collect();

                            let sort_selected_ix = CommunitySort::ALL
                                .iter()
                                .position(|&s_opt| s_opt == sort)
                                .unwrap_or(0);
                            let sort_options: Vec<SegmentedOption> = CommunitySort::ALL
                                .into_iter()
                                .map(|sort_opt| {
                                    let sort_label = match sort_opt {
                                        CommunitySort::Download => s.community_sort_downloads,
                                        CommunitySort::Like => s.community_sort_likes,
                                        CommunitySort::Favorite => s.community_sort_favorites,
                                    };
                                    SegmentedOption {
                                        id: SharedString::from(format!(
                                            "community-sort-{:?}",
                                            sort_opt
                                        )),
                                        label: SharedString::from(sort_label),
                                        disabled: loading,
                                        on_click: Box::new(cx.listener(
                                            move |this, _ev, window, cx| {
                                                this.set_community_sort(sort_opt, window, cx);
                                            },
                                        )),
                                    }
                                })
                                .collect();

                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.0))
                                .child(render_sliding_segmented_control(
                                    "community-src-seg",
                                    Some(src_selected_ix),
                                    100.0,
                                    false,
                                    SegmentedTone::Cyan,
                                    src_options,
                                ))
                                .when(matches!(source, CommunitySource::UserShared), |row| {
                                    row.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(rgb(palette::TEXT_MUTED))
                                                    .child(s.community_sort_label),
                                            )
                                            .child(render_sliding_segmented_control(
                                                "community-sort-seg",
                                                Some(sort_selected_ix),
                                                78.0,
                                                true,
                                                SegmentedTone::Cyan,
                                                sort_options,
                                            )),
                                    )
                                })
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .w(px(180.0))
                                        .child(Input::new(&view.community_search_input).small()),
                                )
                                .child(
                                    Button::new("community-search-btn")
                                        .secondary()
                                        .small()
                                        .disabled(loading)
                                        .label(s.community_search_btn)
                                        .on_click(cx.listener(|this, _ev, window, cx| {
                                            this.fetch_community_page(1, window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        // Error banner if offline or API failed
        .when_some(view.community_error.clone(), |col, err| {
            col.child(
                div()
                    .w_full()
                    .p(px(14.0))
                    .rounded(px(10.0))
                    .bg(rgba(0xf8717118))
                    .border_1()
                    .border_color(rgba(0xf8717166))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(rgb(palette::DANGER))
                            .child(view.language.msg_community_fetch_failed(&err)),
                    )
                    .child(
                        Button::new("community-retry")
                            .secondary()
                            .xsmall()
                            .label(s.community_retry)
                            .on_click(cx.listener(|this, _ev, window, cx| {
                                let p = this.community_page.page_index.max(1);
                                this.fetch_community_page(p, window, cx);
                            })),
                    ),
            )
        })
        // Results list: the only part of the page that scrolls
        .child(render_list_box(
            "community-list",
            ScrollTarget::PageList,
            &view.page_list_scroll_handle,
            palette::BG_PANEL,
            palette::BG_APP,
            render_preset_cards(
                &page.items,
                source,
                &view.saved_presets,
                &view.favorites,
                loading,
                busy,
                connected,
                view.community_page_gen,
                view.community_applying_uuid.as_deref(),
                view.community_saving_uuid.as_deref(),
                view.language,
                cx,
            ),
            cx,
        ))
        // Pagination bar
        .when(
            matches!(source, CommunitySource::UserShared) && max_pages > 1,
            |col| {
                col.child(
                    div()
                        .w_full()
                        .pt(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Button::new("community-prev-page")
                                .secondary()
                                .small()
                                .disabled(loading || current_page <= 1)
                                .label(s.community_prev)
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    if current_page > 1 {
                                        this.fetch_community_page(current_page - 1, window, cx);
                                    }
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(format!("{current_page} / {max_pages}")),
                        )
                        .child(
                            Button::new("community-next-page")
                                .secondary()
                                .small()
                                .disabled(loading || current_page >= max_pages)
                                .label(s.community_next)
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    if current_page < max_pages {
                                        this.fetch_community_page(current_page + 1, window, cx);
                                    }
                                })),
                        ),
                )
            },
        )
}

#[allow(clippy::too_many_arguments)]
fn render_preset_cards(
    items: &[CommunityPresetItem],
    source: CommunitySource,
    saved_presets: &[crate::saved_presets::SavedPreset],
    favorites: &[String],
    loading: bool,
    busy: bool,
    connected: bool,
    page_gen: u64,
    applying_uuid: Option<&str>,
    saving_uuid: Option<&str>,
    lang: crate::i18n::Language,
    cx: &mut Context<MoondropAppView>,
) -> impl IntoElement {
    let s = lang.strings();
    if loading {
        return render_community_skeleton_cards().into_any_element();
    }

    if items.is_empty() {
        return div()
            .w_full()
            .p(px(28.0))
            .rounded(px(10.0))
            .bg(rgb(palette::BG_TILE))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(rgb(palette::TEXT_SECONDARY))
            .child(s.community_empty)
            .into_any_element();
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .children(items.iter().enumerate().map(|(idx, item)| {
            let is_this_applying = applying_uuid == Some(item.uuid.as_str());
            let is_this_saving = saving_uuid == Some(item.uuid.as_str());
            let is_saved = saved_presets.iter().any(|p| p.id == item.uuid);
            let is_fav = favorites.iter().any(|k| k == &item.uuid);
            let file_load = item.file.clone();
            let title_load = item.title.clone();
            let uuid_load = item.uuid.clone();
            let file_apply = item.file.clone();
            let title_apply = item.title.clone();
            let uuid_apply = item.uuid.clone();
            let item_save = item.clone();
            let item_fav = item.clone();
            let item_ctx = item.clone();
            let uuid_remove = item.uuid.clone();
            let source_label = source.label();
            let desc = if item.desc.is_empty() {
                s.community_no_desc.to_string()
            } else {
                truncate_desc(&item.desc, 150)
            };
            let game_icon = game_icon_for_preset(&item.uuid, &item.title);

            let card = div()
                .id(SharedString::from(format!("comm-card-{}", item.uuid)))
                .relative()
                .w_full()
                .p(px(14.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_community_preset_context_menu(
                            item_ctx.clone(),
                            source_label,
                            ev.position,
                            window,
                            cx,
                        );
                    }),
                )
                .hover(|st| {
                    st.bg(rgb(palette::BG_HOVER))
                        .border_color(rgba(palette::ACCENT_BORDER))
                })
                .active(|st| st.bg(rgb(palette::BG_PANEL)))
                .overflow_hidden()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(14.0))
                .when_some(game_icon, |card, icon| {
                    card.child(render_game_icon(icon, 40.0, 9.0, 0xffffff22))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette::TEXT_PRIMARY))
                                        .child(item.title.clone()),
                                )
                                .when(item.is_featured, |row| {
                                    row.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded(px(99.0))
                                            .bg(rgba(0xf59e0b24))
                                            .border_1()
                                            .border_color(rgba(0xf59e0b66))
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(palette::WARNING))
                                            .child(lang.community_featured()),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child(lang.community_by_author(&item.author)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(palette::TEXT_SECONDARY))
                                .child(desc),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .pt(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(palette::TEXT_MUTED))
                                        .child(format!(
                                            "↓ {}  •  ♥ {}  •  ★ {}",
                                            item.downloads, item.likes, item.favorites
                                        )),
                                )
                                .children(item.tags.iter().take(4).map(|tag| {
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.5))
                                        .rounded(px(4.0))
                                        .bg(rgb(palette::BG_PANEL))
                                        .text_size(px(10.0))
                                        .text_color(rgb(palette::TEXT_SECONDARY))
                                        .child(tag.clone())
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child({
                                    let btn = Button::new(SharedString::from(format!(
                                        "community-fav-{idx}"
                                    )))
                                    .small()
                                    .disabled(saving_uuid.is_some())
                                    .label(if is_fav { "★" } else { "☆" })
                                    .on_click(cx.listener(move |this, _ev, window, cx| {
                                        this.favorite_community_preset(
                                            item_fav.clone(),
                                            source_label,
                                            window,
                                            cx,
                                        );
                                    }));
                                    if is_fav {
                                        btn.primary()
                                    } else {
                                        btn.secondary()
                                    }
                                })
                                .child(if is_saved {
                                    Button::new(SharedString::from(format!(
                                        "community-saved-{idx}"
                                    )))
                                    .secondary()
                                    .small()
                                    .label(s.community_saved)
                                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                                        this.remove_saved_preset(&uuid_remove, cx);
                                    }))
                                } else {
                                    Button::new(SharedString::from(format!("community-save-{idx}")))
                                        .primary()
                                        .small()
                                        .loading(is_this_saving)
                                        .disabled(saving_uuid.is_some())
                                        .label(s.community_save)
                                        .on_click(cx.listener(move |this, _ev, window, cx| {
                                            this.save_community_preset(
                                                item_save.clone(),
                                                source_label,
                                                window,
                                                cx,
                                            );
                                        }))
                                }),
                        )
                        .child(
                            Button::new(SharedString::from(format!("community-apply-{idx}")))
                                .secondary()
                                .small()
                                .loading(is_this_applying)
                                .disabled(!connected || busy || applying_uuid.is_some())
                                .label(s.community_apply_flash)
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    this.apply_community_preset(
                                        uuid_apply.clone(),
                                        title_apply.clone(),
                                        file_apply.clone(),
                                        true,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("community-load-{idx}")))
                                .ghost()
                                .small()
                                .disabled(applying_uuid.is_some())
                                .label(s.community_load_peq)
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    this.apply_community_preset(
                                        uuid_load.clone(),
                                        title_load.clone(),
                                        file_load.clone(),
                                        false,
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                );

            if page_gen > 0 {
                card.with_animation(
                    (
                        "comm-card-enter",
                        page_gen.wrapping_mul(64).wrapping_add(idx as u64),
                    ),
                    motion::staggered_enter_animation(motion::DURATION_PANEL, idx, 22, 6),
                    |el, t| el.opacity(t).top(px(motion::SLIDE_PANEL_PX * (1.0 - t))),
                )
                .into_any_element()
            } else {
                card.into_any_element()
            }
        }))
        .into_any_element()
}

fn skeleton_bar(id: &'static str, idx: usize, width_px: f32, height_px: f32) -> impl IntoElement {
    div()
        .w(px(width_px))
        .h(px(height_px))
        .rounded(px((height_px / 2.0).min(6.0)))
        .with_animation(
            (id, idx),
            motion::skeleton_animation(),
            move |bar, phase| bar.bg(motion::skeleton_shimmer_bg(phase, idx)),
        )
}

fn render_community_skeleton_cards() -> impl IntoElement {
    const TITLE_WIDTHS: [f32; 5] = [220.0, 185.0, 250.0, 195.0, 230.0];
    const DESC1_WIDTHS: [f32; 5] = [420.0, 380.0, 440.0, 360.0, 405.0];
    const DESC2_WIDTHS: [f32; 5] = [280.0, 310.0, 240.0, 295.0, 260.0];

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .children((0..5).map(|idx| {
            div()
                .w_full()
                .p(px(14.0))
                .rounded(px(10.0))
                .bg(rgb(palette::BG_TILE))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .flex()
                .items_start()
                .justify_between()
                .gap(px(14.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(9.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(skeleton_bar(
                                    "comm-skel-title",
                                    idx,
                                    TITLE_WIDTHS[idx],
                                    15.0,
                                ))
                                .child(skeleton_bar("comm-skel-author", idx, 74.0, 11.0)),
                        )
                        .child(skeleton_bar(
                            "comm-skel-desc1",
                            idx,
                            DESC1_WIDTHS[idx],
                            11.0,
                        ))
                        .child(skeleton_bar(
                            "comm-skel-desc2",
                            idx,
                            DESC2_WIDTHS[idx],
                            11.0,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .pt(px(2.0))
                                .child(skeleton_bar("comm-skel-stat", idx, 110.0, 10.0))
                                .child(skeleton_bar("comm-skel-tag1", idx, 48.0, 16.0))
                                .child(skeleton_bar("comm-skel-tag2", idx, 56.0, 16.0))
                                .child(skeleton_bar("comm-skel-tag3", idx, 42.0, 16.0)),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(skeleton_bar("comm-skel-btn1", idx, 108.0, 26.0))
                        .child(skeleton_bar("comm-skel-btn2", idx, 108.0, 26.0))
                        .child(skeleton_bar("comm-skel-btn3", idx, 108.0, 26.0)),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_desc_handles_unicode_safely() {
        assert_eq!(truncate_desc("short", 10), "short");
        assert_eq!(truncate_desc("这套方案重点放在低频弹性", 5), "这套方案…");
    }

    #[test]
    fn total_pages_computes_ceil_with_floor_of_one() {
        assert_eq!(total_pages(0, 12), 1);
        assert_eq!(total_pages(12, 12), 1);
        assert_eq!(total_pages(13, 12), 2);
        assert_eq!(total_pages(701, 12), 59);
    }
}
