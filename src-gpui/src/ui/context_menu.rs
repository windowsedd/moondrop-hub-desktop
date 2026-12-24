use gpui_kit::{
    canvas, div, point, prelude::FluentBuilder as _, px, rgb, rgba, AnimationExt as _, Bounds,
    Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    PathBuilder, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled, Window,
};

use crate::community::CommunityPresetItem;

use super::{motion, palette};

/// Default menu width (px) tuned for 1Terminal density across EN / 简 / 繁 / 日 labels.
pub const CONTEXT_MENU_WIDTH_PX: f32 = 228.0;
/// Outer container inner padding (px). Outer radius 10px - 4px padding = 6px concentric item radius.
pub const CONTEXT_MENU_PADDING_PX: f32 = 4.0;
/// Outer surface corner radius (px).
pub const CONTEXT_MENU_OUTER_RADIUS_PX: f32 = 10.0;
/// Concentric inner menu item corner radius (px).
pub const CONTEXT_MENU_ITEM_RADIUS_PX: f32 = 6.0;
/// Fixed row height per clickable menu item (px).
pub const CONTEXT_MENU_ITEM_HEIGHT_PX: f32 = 30.0;
/// Vertical height occupied by a subtle `1px` divider row including vertical margin (px).
pub const CONTEXT_MENU_DIVIDER_HEIGHT_PX: f32 = 9.0;
/// Viewport edge clearance margin (px) enforced by `clamp_context_menu_origin`.
pub const CONTEXT_MENU_MARGIN_PX: f32 = 8.0;

// 1Terminal floating context menu color tokens
const CTX_SURFACE_RGBA: u32 = 0x191b1ffa;
const CTX_BORDER_HEX: u32 = 0x2a2e38;
const CTX_ITEM_HOVER_HEX: u32 = 0x22262f;
const CTX_DIVIDER_HEX: u32 = 0x24272f;
const CTX_DANGER_TEXT_HEX: u32 = 0xf87171;
const CTX_DANGER_HOVER_RGBA: u32 = 0xef444422;

/// Crisp vector glyph kinds painted via GPUI `canvas` to match `ui/mod.rs` icon weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuIcon {
    Play,
    Pin,
    Unpin,
    Sliders,
    Copy,
    Save,
    Check,
    Power,
    Compare,
    Undo,
    Redo,
    Reset,
    Trash,
    ArrowUp,
    ArrowDown,
}

/// Real application actions wired across all 5 Option A right-click context menu surfaces.
#[derive(Debug, Clone)]
pub enum ContextMenuAction {
    // Surface 1 & 2: Presets & Sidebar Quick Access
    ApplyHardwarePreset {
        preset_index: u8,
    },
    ApplySavedPreset {
        id: String,
        title: String,
    },
    ToggleFavorite {
        key: String,
        label: String,
    },
    UnpinFavorite {
        key: String,
        label: String,
    },
    /// Moves a favourite to its neighbour's place.
    MoveFavorite {
        key: String,
        target: String,
    },
    OpenHardwareInPeq,
    OpenSavedInPeq {
        id: String,
    },
    CopySavedApo {
        id: String,
    },
    DeleteSavedPreset {
        id: String,
    },
    // Surface 3: Community Cards
    CommunityApply {
        uuid: String,
        title: String,
        file: String,
    },
    CommunitySave {
        item: CommunityPresetItem,
        source_label: &'static str,
    },
    CommunityLoadPeq {
        uuid: String,
        title: String,
        file: String,
    },
    CommunityCopyApo {
        uuid: String,
        title: String,
        file: String,
    },
    // Surface 4: Auto Game Mode Rule Rows
    GameRuleTestApply {
        preset_index: u8,
        saved_preset_id: Option<String>,
    },
    GameRuleToggleEnabled {
        exe_name: String,
        display_name: String,
        preset_index: u8,
        saved_preset_id: Option<String>,
        next_enabled: bool,
    },
    GameRuleCopyExe {
        exe_name: String,
    },
    GameRuleDelete {
        exe_name: String,
    },
    // Surface 5: Custom EQ (8-band faders & B&K 5128 chart)
    PeqResetBand {
        band_idx: usize,
    },
    PeqToggleAb,
    PeqUndo,
    PeqRedo,
    PeqResetAll,
    PeqCopyApo,
}

/// A single actionable row inside a 1Terminal floating context menu.
#[derive(Debug, Clone)]
pub struct ContextMenuItem<A> {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: ContextMenuIcon,
    pub shortcut: Option<SharedString>,
    pub badge: Option<SharedString>,
    pub danger: bool,
    pub disabled: bool,
    pub action: A,
}

impl<A> ContextMenuItem<A> {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: ContextMenuIcon,
        action: A,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            shortcut: None,
            badge: None,
            danger: false,
            disabled: false,
            action,
        }
    }

    pub fn shortcut(mut self, hint: impl Into<SharedString>) -> Self {
        self.shortcut = Some(hint.into());
        self
    }

    pub fn badge(mut self, text: impl Into<SharedString>) -> Self {
        self.badge = Some(text.into());
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// An entry in a floating context menu (either an actionable item or a subtle `1px` divider).
#[derive(Debug, Clone)]
pub enum ContextMenuEntry<A> {
    Item(ContextMenuItem<A>),
    Divider,
}

impl<A> ContextMenuEntry<A> {
    pub fn is_enabled_item(&self) -> bool {
        matches!(self, Self::Item(item) if !item.disabled)
    }
}

/// Runtime state for the currently open floating context menu.
#[derive(Debug, Clone)]
pub struct ContextMenuState<A> {
    pub anchor: (f32, f32),
    pub entries: Vec<ContextMenuEntry<A>>,
    pub selected_index: Option<usize>,
    pub open_gen: u64,
}

impl<A> ContextMenuState<A> {
    pub fn new(anchor: (f32, f32), entries: Vec<ContextMenuEntry<A>>, open_gen: u64) -> Self {
        Self {
            anchor,
            entries,
            selected_index: None,
            open_gen,
        }
    }

    /// Moves keyboard selection by `delta` (`+1` for Down, `-1` for Up), skipping dividers and
    /// disabled items and wrapping cleanly at the ends. Returns `true` if selection changed.
    pub fn move_selection(&mut self, delta: i32) -> bool {
        let next = if delta >= 0 {
            next_enabled_item_index(&self.entries, self.selected_index)
        } else {
            prev_enabled_item_index(&self.entries, self.selected_index)
        };
        if next != self.selected_index {
            self.selected_index = next;
            true
        } else {
            false
        }
    }

    /// Updates selection from pointer hover (only enabled items can become active).
    pub fn set_hover_index(&mut self, idx: Option<usize>) -> bool {
        let valid = idx.filter(|&i| {
            self.entries
                .get(i)
                .is_some_and(ContextMenuEntry::is_enabled_item)
        });
        if self.selected_index != valid {
            self.selected_index = valid;
            true
        } else {
            false
        }
    }

    /// Returns the currently highlighted enabled item's action, if any.
    pub fn selected_action(&self) -> Option<&A> {
        let idx = self.selected_index?;
        match self.entries.get(idx) {
            Some(ContextMenuEntry::Item(item)) if !item.disabled => Some(&item.action),
            _ => None,
        }
    }
}

/// Returns the next enabled item index after `current` (wrapping cleanly), or the first enabled
/// item when `current` is `None`. Returns `None` if no enabled items exist.
pub fn next_enabled_item_index<A>(
    entries: &[ContextMenuEntry<A>],
    current: Option<usize>,
) -> Option<usize> {
    let len = entries.len();
    if len == 0 {
        return None;
    }
    let start = match current {
        Some(idx) if idx < len => (idx + 1) % len,
        _ => 0,
    };
    for offset in 0..len {
        let idx = (start + offset) % len;
        if entries[idx].is_enabled_item() {
            return Some(idx);
        }
    }
    None
}

/// Returns the previous enabled item index before `current` (wrapping cleanly), or the last
/// enabled item when `current` is `None`. Returns `None` if no enabled items exist.
pub fn prev_enabled_item_index<A>(
    entries: &[ContextMenuEntry<A>],
    current: Option<usize>,
) -> Option<usize> {
    let len = entries.len();
    if len == 0 {
        return None;
    }
    let start = match current {
        Some(idx) if idx < len => (idx + len - 1) % len,
        _ => len - 1,
    };
    for offset in 0..len {
        let idx = (start + len - offset) % len;
        if entries[idx].is_enabled_item() {
            return Some(idx);
        }
    }
    None
}

/// Deterministically estimates the rendered `(width, height)` in pixels of a context menu from
/// its fixed-geometry rows, dividers, padding, and `1px` border.
pub fn estimate_context_menu_size<A>(entries: &[ContextMenuEntry<A>]) -> (f32, f32) {
    let inner_h: f32 = entries
        .iter()
        .map(|entry| match entry {
            ContextMenuEntry::Item(_) => CONTEXT_MENU_ITEM_HEIGHT_PX,
            ContextMenuEntry::Divider => CONTEXT_MENU_DIVIDER_HEIGHT_PX,
        })
        .sum();
    let total_h = inner_h + CONTEXT_MENU_PADDING_PX * 2.0 + 2.0;
    (CONTEXT_MENU_WIDTH_PX, total_h)
}

/// Computes the clamped `(origin_x, origin_y)` and `opens_upward` direction for a floating
/// context menu anchored at pointer position `anchor` inside a viewport of size `viewport`.
///
/// - Opens down-right from `anchor` by default.
/// - Flips left (`anchor.0 - menu_size.0`) when `anchor.0 + menu_size.0 + margin > viewport.0`.
/// - Flips upward (`anchor.1 - menu_size.1`, `opens_upward = true`) when
///   `anchor.1 + menu_size.1 + margin > viewport.1`.
/// - Clamps cleanly inside `[margin, viewport - menu_size - margin]` (and safely degrades to
///   `[0, (viewport - menu_size).max(0)]` on tiny viewports without NaN or negative inversion).
pub fn clamp_context_menu_origin(
    anchor: (f32, f32),
    menu_size: (f32, f32),
    viewport: (f32, f32),
    margin: f32,
) -> ((f32, f32), bool) {
    let safe_margin = if margin.is_finite() {
        margin.max(0.0)
    } else {
        0.0
    };
    let ax = if anchor.0.is_finite() { anchor.0 } else { 0.0 };
    let ay = if anchor.1.is_finite() { anchor.1 } else { 0.0 };
    let mw = if menu_size.0.is_finite() {
        menu_size.0.max(0.0)
    } else {
        0.0
    };
    let mh = if menu_size.1.is_finite() {
        menu_size.1.max(0.0)
    } else {
        0.0
    };
    let vw = if viewport.0.is_finite() {
        viewport.0.max(0.0)
    } else {
        0.0
    };
    let vh = if viewport.1.is_finite() {
        viewport.1.max(0.0)
    } else {
        0.0
    };

    let raw_x = if ax + mw + safe_margin > vw {
        ax - mw
    } else {
        ax
    };
    let x = if vw >= mw + safe_margin * 2.0 {
        raw_x.clamp(safe_margin, vw - mw - safe_margin)
    } else if vw > mw {
        raw_x.clamp(0.0, vw - mw)
    } else {
        0.0
    };

    let opens_upward = ay + mh + safe_margin > vh;
    let raw_y = if opens_upward { ay - mh } else { ay };
    let y = if vh >= mh + safe_margin * 2.0 {
        raw_y.clamp(safe_margin, vh - mh - safe_margin)
    } else if vh > mh {
        raw_y.clamp(0.0, vh - mh)
    } else {
        0.0
    };

    ((x, y), opens_upward)
}

/// Renders the full-window backdrop + 1Terminal floating context menu overlay.
///
/// Backdrop event semantics:
/// - Outside left-click / middle-click closes the menu AND stops propagation so underlying cards
///   never accidentally receive a click.
/// - Outside right-click closes the menu WITHOUT stopping propagation (and the backdrop is not
///   `.occlude()`), so right-clicking another menu target closes the old menu and opens the new
///   target's menu in a single right-click, while right-clicking blank background simply closes it.
/// - The menu surface itself uses `.occlude()` and absorbs mouse-down events so clicks on padding,
///   dividers, or disabled items never leak through.
#[allow(clippy::too_many_arguments)]
pub fn render_context_menu_overlay<V, A>(
    menu: &ContextMenuState<A>,
    viewport_size: (f32, f32),
    on_close: impl Fn(&mut V, &mut Window, &mut Context<V>) + Copy + 'static,
    on_hover: impl Fn(&mut V, Option<usize>, &mut Context<V>) + Copy + 'static,
    on_invoke: impl Fn(&mut V, A, &mut Window, &mut Context<V>) + Copy + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement
where
    V: Render + 'static,
    A: Clone + 'static,
{
    let menu_size = estimate_context_menu_size(&menu.entries);
    let ((origin_x, origin_y), opens_upward) = clamp_context_menu_origin(
        menu.anchor,
        menu_size,
        viewport_size,
        CONTEXT_MENU_MARGIN_PX,
    );
    let selected_idx = menu.selected_index;
    let open_gen = menu.open_gen;
    let reduce_motion = cx.reduce_motion();

    let rows = menu
        .entries
        .iter()
        .enumerate()
        .map(|(idx, entry)| match entry {
            ContextMenuEntry::Divider => div()
                .w_full()
                .h(px(CONTEXT_MENU_DIVIDER_HEIGHT_PX))
                .px(px(6.0))
                .flex()
                .items_center()
                .child(div().w_full().h(px(1.0)).bg(rgb(CTX_DIVIDER_HEX)))
                .into_any_element(),
            ContextMenuEntry::Item(item) => {
                let is_selected = selected_idx == Some(idx) && !item.disabled;
                let disabled = item.disabled;
                let danger = item.danger;
                let icon = item.icon;
                let label = item.label.clone();
                let shortcut = item.shortcut.clone();
                let badge = item.badge.clone();
                let action = item.action.clone();

                let icon_hex = if disabled {
                    palette::TEXT_MUTED
                } else if danger {
                    CTX_DANGER_TEXT_HEX
                } else if is_selected {
                    palette::ACCENT
                } else {
                    palette::TEXT_SECONDARY
                };

                let label_hex = if disabled {
                    palette::TEXT_MUTED
                } else if danger {
                    CTX_DANGER_TEXT_HEX
                } else if is_selected {
                    palette::ACCENT
                } else {
                    palette::TEXT_PRIMARY
                };

                div()
                    .id(item.id.clone())
                    .w_full()
                    .h(px(CONTEXT_MENU_ITEM_HEIGHT_PX))
                    .px(px(8.0))
                    .rounded(px(CONTEXT_MENU_ITEM_RADIUS_PX))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .when(is_selected && !danger, |el| el.bg(rgb(CTX_ITEM_HOVER_HEX)))
                    .when(is_selected && danger, |el| {
                        el.bg(rgba(CTX_DANGER_HOVER_RGBA))
                    })
                    .when(disabled, |el| el.opacity(0.45))
                    .when(!disabled, |el| {
                        el.cursor_pointer()
                            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                if *hovered {
                                    on_hover(this, Some(idx), cx);
                                } else {
                                    on_hover(this, None, cx);
                                }
                            }))
                            .on_click(cx.listener(move |this, _ev, window, cx| {
                                cx.stop_propagation();
                                on_invoke(this, action.clone(), window, cx);
                            }))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div().size(px(14.0)).flex_shrink_0().child(
                                    canvas(
                                        |_b, _w, _cx| (),
                                        move |bounds: Bounds<Pixels>, _s, window, _cx| {
                                            paint_context_menu_icon(bounds, icon, icon_hex, window);
                                        },
                                    )
                                    .size_full(),
                                ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(label_hex))
                                    .child(label),
                            ),
                    )
                    .when_some(badge, |row, badge_text| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(rgb(palette::BG_PANEL))
                                .border_1()
                                .border_color(rgb(palette::BORDER))
                                .text_size(px(9.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_selected && !danger {
                                    rgb(palette::ACCENT)
                                } else {
                                    rgb(palette::TEXT_MUTED)
                                })
                                .child(badge_text),
                        )
                    })
                    .when_some(shortcut, |row, hint| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette::TEXT_MUTED))
                                .child(hint),
                        )
                    })
                    .into_any_element()
            }
        });

    let panel_core = div()
        .id("context-menu-panel")
        .relative()
        .occlude()
        .w(px(CONTEXT_MENU_WIDTH_PX))
        .p(px(CONTEXT_MENU_PADDING_PX))
        .rounded(px(CONTEXT_MENU_OUTER_RADIUS_PX))
        .bg(rgba(CTX_SURFACE_RGBA))
        .border_1()
        .border_color(rgb(CTX_BORDER_HEX))
        .shadow_lg()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_ev, _window, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_ev, _window, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Middle, |_ev, _window, cx| {
            cx.stop_propagation();
        })
        .children(rows);

    let panel = if reduce_motion {
        panel_core.into_any_element()
    } else {
        panel_core
            .with_animation(
                ("context-menu-enter", open_gen),
                motion::enter_animation(motion::DURATION_MICRO),
                move |el, t| {
                    el.opacity(t)
                        .top(px(motion::context_menu_entrance_offset_px(t, opens_upward)))
                },
            )
            .into_any_element()
    };

    // Full-window transparent layer holding the click-away backdrop and positioned floating menu.
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .id("context-menu-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_close(this, window, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _ev, window, cx| {
                        cx.stop_propagation();
                        on_close(this, window, cx);
                    }),
                )
                // Intentionally do NOT call `stop_propagation()` on right-click so a single
                // right-click on another menu target closes this menu and opens the new one.
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _ev, window, cx| {
                        on_close(this, window, cx);
                    }),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px(origin_x))
                .top(px(origin_y))
                .child(panel),
        )
}

/// Paints crisp 14×14 vector icons matching the 1Terminal stroke language used in `ui/mod.rs`.
fn paint_context_menu_icon(
    bounds: Bounds<Pixels>,
    icon: ContextMenuIcon,
    color_hex: u32,
    window: &mut Window,
) {
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    let p = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let color = rgb(color_hex);

    let stroke = |pts: &[gpui_kit::Point<Pixels>], close: bool, window: &mut Window| {
        if pts.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::stroke(px(1.3));
        pb.move_to(pts[0]);
        for &pt in &pts[1..] {
            pb.line_to(pt);
        }
        if close {
            pb.close();
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    };

    let stroke_arc = |cx: f32,
                      cy: f32,
                      r: f32,
                      start_deg: f32,
                      sweep_deg: f32,
                      segs: usize,
                      w_ref: &mut Window| {
        let pts: Vec<_> = (0..=segs)
            .map(|i| {
                let deg = start_deg + sweep_deg * (i as f32 / segs as f32);
                let rad = deg.to_radians();
                p(cx + r * rad.cos(), cy + r * rad.sin())
            })
            .collect();
        stroke(&pts, false, w_ref);
    };

    match icon {
        ContextMenuIcon::Play => {
            // Optically centered play triangle (+2% toward point)
            stroke(&[p(0.28, 0.20), p(0.82, 0.50), p(0.28, 0.80)], true, window);
        }
        ContextMenuIcon::Pin => {
            // Crisp 5-point star / pin mark
            stroke(
                &[
                    p(0.50, 0.14),
                    p(0.61, 0.38),
                    p(0.86, 0.41),
                    p(0.67, 0.58),
                    p(0.72, 0.84),
                    p(0.50, 0.71),
                    p(0.28, 0.84),
                    p(0.33, 0.58),
                    p(0.14, 0.41),
                    p(0.39, 0.38),
                ],
                true,
                window,
            );
        }
        ContextMenuIcon::Unpin => {
            // Star outline with clean diagonal slash
            stroke(
                &[
                    p(0.50, 0.16),
                    p(0.60, 0.39),
                    p(0.84, 0.42),
                    p(0.66, 0.58),
                    p(0.71, 0.82),
                    p(0.50, 0.70),
                    p(0.29, 0.82),
                    p(0.34, 0.58),
                    p(0.16, 0.42),
                    p(0.40, 0.39),
                ],
                true,
                window,
            );
            stroke(&[p(0.18, 0.18), p(0.82, 0.82)], false, window);
        }
        ContextMenuIcon::Sliders => {
            // 3 vertical EQ slider rails with horizontal ticks
            stroke(&[p(0.24, 0.16), p(0.24, 0.84)], false, window);
            stroke(&[p(0.14, 0.36), p(0.34, 0.36)], false, window);
            stroke(&[p(0.50, 0.16), p(0.50, 0.84)], false, window);
            stroke(&[p(0.40, 0.64), p(0.60, 0.64)], false, window);
            stroke(&[p(0.76, 0.16), p(0.76, 0.84)], false, window);
            stroke(&[p(0.66, 0.44), p(0.86, 0.44)], false, window);
        }
        ContextMenuIcon::Copy => {
            // Overlapping document squares
            stroke(
                &[p(0.36, 0.34), p(0.82, 0.34), p(0.82, 0.84), p(0.36, 0.84)],
                true,
                window,
            );
            stroke(
                &[
                    p(0.36, 0.66),
                    p(0.18, 0.66),
                    p(0.18, 0.18),
                    p(0.66, 0.18),
                    p(0.66, 0.34),
                ],
                false,
                window,
            );
        }
        ContextMenuIcon::Save => {
            // Down-arrow into tray
            stroke(&[p(0.50, 0.16), p(0.50, 0.62)], false, window);
            stroke(
                &[p(0.30, 0.44), p(0.50, 0.64), p(0.70, 0.44)],
                false,
                window,
            );
            stroke(
                &[p(0.18, 0.66), p(0.18, 0.84), p(0.82, 0.84), p(0.82, 0.66)],
                false,
                window,
            );
        }
        ContextMenuIcon::Check => {
            stroke(
                &[p(0.20, 0.54), p(0.42, 0.76), p(0.82, 0.28)],
                false,
                window,
            );
        }
        ContextMenuIcon::Power => {
            stroke(&[p(0.50, 0.14), p(0.50, 0.48)], false, window);
            stroke_arc(0.50, 0.54, 0.32, -52.0, 284.0, 14, window);
        }
        ContextMenuIcon::Compare => {
            // Bidirectional horizontal A/B swap arrows
            stroke(&[p(0.18, 0.34), p(0.82, 0.34)], false, window);
            stroke(
                &[p(0.64, 0.18), p(0.82, 0.34), p(0.64, 0.50)],
                false,
                window,
            );
            stroke(&[p(0.82, 0.66), p(0.18, 0.66)], false, window);
            stroke(
                &[p(0.36, 0.50), p(0.18, 0.66), p(0.36, 0.82)],
                false,
                window,
            );
        }
        ContextMenuIcon::Undo => {
            stroke(
                &[p(0.36, 0.24), p(0.18, 0.42), p(0.36, 0.60)],
                false,
                window,
            );
            stroke(
                &[
                    p(0.20, 0.42),
                    p(0.64, 0.42),
                    p(0.78, 0.52),
                    p(0.78, 0.70),
                    p(0.64, 0.80),
                    p(0.36, 0.80),
                ],
                false,
                window,
            );
        }
        ContextMenuIcon::Redo => {
            stroke(
                &[p(0.64, 0.24), p(0.82, 0.42), p(0.64, 0.60)],
                false,
                window,
            );
            stroke(
                &[
                    p(0.80, 0.42),
                    p(0.36, 0.42),
                    p(0.22, 0.52),
                    p(0.22, 0.70),
                    p(0.36, 0.80),
                    p(0.64, 0.80),
                ],
                false,
                window,
            );
        }
        ContextMenuIcon::Reset => {
            // Counter-clockwise reset arc + arrowhead
            stroke_arc(0.50, 0.52, 0.32, -220.0, 265.0, 14, window);
            stroke(
                &[p(0.34, 0.18), p(0.20, 0.32), p(0.38, 0.36)],
                false,
                window,
            );
        }
        ContextMenuIcon::ArrowUp => {
            stroke(&[p(0.5, 0.84), p(0.5, 0.16)], false, window);
            stroke(&[p(0.24, 0.42), p(0.5, 0.16), p(0.76, 0.42)], false, window);
        }
        ContextMenuIcon::ArrowDown => {
            stroke(&[p(0.5, 0.16), p(0.5, 0.84)], false, window);
            stroke(&[p(0.24, 0.58), p(0.5, 0.84), p(0.76, 0.58)], false, window);
        }
        ContextMenuIcon::Trash => {
            // Minimalist trash bin
            stroke(&[p(0.18, 0.28), p(0.82, 0.28)], false, window);
            stroke(
                &[p(0.38, 0.28), p(0.38, 0.18), p(0.62, 0.18), p(0.62, 0.28)],
                false,
                window,
            );
            stroke(
                &[p(0.26, 0.28), p(0.30, 0.84), p(0.70, 0.84), p(0.74, 0.28)],
                false,
                window,
            );
            stroke(&[p(0.43, 0.42), p(0.43, 0.70)], false, window);
            stroke(&[p(0.57, 0.42), p(0.57, 0.70)], false, window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_context_menu_origin_opens_down_right_by_default() {
        let ((x, y), opens_upward) =
            clamp_context_menu_origin((200.0, 150.0), (220.0, 160.0), (1200.0, 800.0), 8.0);
        assert_eq!((x, y), (200.0, 150.0));
        assert!(!opens_upward);
    }

    #[test]
    fn clamp_context_menu_origin_flips_left_near_right_edge() {
        let ((x, y), opens_upward) =
            clamp_context_menu_origin((1080.0, 150.0), (220.0, 160.0), (1200.0, 800.0), 8.0);
        assert_eq!(x, 1080.0 - 220.0);
        assert_eq!(y, 150.0);
        assert!(!opens_upward);
    }

    #[test]
    fn clamp_context_menu_origin_flips_upward_near_bottom_edge() {
        let ((x, y), opens_upward) =
            clamp_context_menu_origin((200.0, 720.0), (220.0, 160.0), (1200.0, 800.0), 8.0);
        assert_eq!(x, 200.0);
        assert_eq!(y, 720.0 - 160.0);
        assert!(opens_upward);
    }

    #[test]
    fn clamp_context_menu_origin_flips_both_axes_at_bottom_right_corner() {
        let ((x, y), opens_upward) =
            clamp_context_menu_origin((1195.0, 795.0), (220.0, 160.0), (1200.0, 800.0), 8.0);
        assert_eq!(x, 1200.0 - 220.0 - 8.0);
        assert_eq!(y, 800.0 - 160.0 - 8.0);
        assert!(opens_upward);
    }

    #[test]
    fn clamp_context_menu_origin_handles_tiny_viewport_and_non_finite_inputs() {
        // Tiny viewport smaller than menu size clamps cleanly to (0, 0) without inversion or NaN
        let ((x, y), opens_upward) =
            clamp_context_menu_origin((90.0, 80.0), (220.0, 160.0), (120.0, 100.0), 8.0);
        assert_eq!((x, y), (0.0, 0.0));
        assert!(opens_upward);

        // Tight viewport where menu fits without full double-margin clamps inside [0, vw - mw]
        let ((x2, y2), _) =
            clamp_context_menu_origin((20.0, 20.0), (200.0, 100.0), (206.0, 104.0), 8.0);
        assert!((0.0..=6.0).contains(&x2));
        assert!((0.0..=4.0).contains(&y2));

        // Non-finite inputs never produce NaN or panic
        let ((x3, y3), _) = clamp_context_menu_origin(
            (f32::NAN, f32::INFINITY),
            (f32::NAN, 120.0),
            (800.0, f32::NEG_INFINITY),
            f32::NAN,
        );
        assert!(x3.is_finite() && y3.is_finite());
        assert!(x3 >= 0.0 && y3 >= 0.0);
    }

    #[test]
    fn keyboard_navigation_skips_dividers_and_disabled_items_and_wraps() {
        let entries = vec![
            ContextMenuEntry::Item(
                ContextMenuItem::new("a", "Apply", ContextMenuIcon::Play, 0u8).disabled(true),
            ),
            ContextMenuEntry::Item(ContextMenuItem::new("b", "Pin", ContextMenuIcon::Pin, 1u8)),
            ContextMenuEntry::Divider,
            ContextMenuEntry::Item(
                ContextMenuItem::new("c", "Copy", ContextMenuIcon::Copy, 2u8).disabled(true),
            ),
            ContextMenuEntry::Item(
                ContextMenuItem::new("d", "Delete", ContextMenuIcon::Trash, 3u8).danger(),
            ),
        ];

        let mut state = ContextMenuState::new((100.0, 100.0), entries, 1);
        assert_eq!(state.selected_index, None);
        assert_eq!(state.selected_action(), None);

        // ArrowDown from None -> first enabled item (index 1)
        assert!(state.move_selection(1));
        assert_eq!(state.selected_index, Some(1));
        assert_eq!(state.selected_action(), Some(&1u8));

        // ArrowDown skips Divider (2) and disabled item (3) -> lands on Delete (4)
        assert!(state.move_selection(1));
        assert_eq!(state.selected_index, Some(4));
        assert_eq!(state.selected_action(), Some(&3u8));

        // ArrowDown wraps past disabled (0) back to index 1
        assert!(state.move_selection(1));
        assert_eq!(state.selected_index, Some(1));

        // ArrowUp wraps backwards to index 4
        assert!(state.move_selection(-1));
        assert_eq!(state.selected_index, Some(4));

        // ArrowUp from None selects last enabled item
        state.selected_index = None;
        assert!(state.move_selection(-1));
        assert_eq!(state.selected_index, Some(4));

        // Hover on disabled item or divider clears selection safely
        state.set_hover_index(Some(0));
        assert_eq!(state.selected_index, None);
        state.set_hover_index(Some(2));
        assert_eq!(state.selected_index, None);
        state.set_hover_index(Some(1));
        assert_eq!(state.selected_index, Some(1));
    }

    #[test]
    fn keyboard_navigation_handles_empty_and_all_disabled_menus() {
        let empty: Vec<ContextMenuEntry<u8>> = Vec::new();
        assert_eq!(next_enabled_item_index(&empty, None), None);
        assert_eq!(prev_enabled_item_index(&empty, None), None);

        let all_disabled = vec![
            ContextMenuEntry::Divider,
            ContextMenuEntry::Item(
                ContextMenuItem::new("x", "Disabled", ContextMenuIcon::Play, 0u8).disabled(true),
            ),
        ];
        assert_eq!(next_enabled_item_index(&all_disabled, None), None);
        assert_eq!(prev_enabled_item_index(&all_disabled, None), None);
    }

    #[test]
    fn estimate_context_menu_size_matches_row_and_divider_geometry() {
        let entries = vec![
            ContextMenuEntry::Item(ContextMenuItem::new("a", "A", ContextMenuIcon::Play, 0u8)),
            ContextMenuEntry::Item(ContextMenuItem::new("b", "B", ContextMenuIcon::Pin, 1u8)),
            ContextMenuEntry::Divider,
            ContextMenuEntry::Item(ContextMenuItem::new("c", "C", ContextMenuIcon::Trash, 2u8)),
        ];
        let (w, h) = estimate_context_menu_size(&entries);
        assert_eq!(w, CONTEXT_MENU_WIDTH_PX);
        let expected_h = 3.0 * CONTEXT_MENU_ITEM_HEIGHT_PX
            + CONTEXT_MENU_DIVIDER_HEIGHT_PX
            + CONTEXT_MENU_PADDING_PX * 2.0
            + 2.0;
        assert!((h - expected_h).abs() < 1e-4);
    }
}
