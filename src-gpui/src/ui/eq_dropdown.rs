//! Dropdown for picking the EQ a game should use, shared by the main window and tray popover.
//!
//! Motion: the menu slides out of its button while fading in and leaves the same way, a little
//! faster. The caret turns with it, and a new choice slides into the button. Changing your mind
//! midway reverses from the current position. Anything done from the keyboard is instant.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::{Popup, Presence, Transition};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, IconName, Selectable as _, Side, Sizable as _};
use gpui_kit::{
    canvas, div, prelude::FluentBuilder as _, px, radians, rgb, Anchor, AnimationExt as _,
    AnyElement, App, DismissEvent, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString,
    Styled, Subscription, Window,
};

use crate::i18n::Language;
use crate::saved_presets::{compact_preset_title, SavedPreset};
use crate::state::PRESETS;

use super::game_icons::{game_icon_for_preset, render_game_icon};
use super::game_mode_view::GAME_MODE_PRESET_ORDER;
use super::presets_view::hw_preset_glyph;
use super::{motion, palette};

/// How far the menu travels out of its button.
const MENU_TRAVEL_PX: f32 = 8.0;
const ICON_PX: f32 = 18.0;

/// The EQ picked in an [`EqDropdown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EqChoice {
    Hardware(u8),
    /// Id of an official or saved preset.
    Saved(String),
}

impl EqChoice {
    /// The choice stored as a `(hardware preset, saved preset id)` pair; a saved preset wins.
    fn from_selection(hardware: Option<u8>, saved: Option<&str>) -> Option<Self> {
        saved
            .map(|id| Self::Saved(id.to_string()))
            .or(hardware.map(Self::Hardware))
    }

    /// Splits into the `(hardware preset, saved preset id)` pair the rule forms store.
    pub(crate) fn into_selection(self) -> (Option<u8>, Option<String>) {
        match self {
            Self::Hardware(index) => (Some(index), None),
            Self::Saved(id) => (None, Some(id)),
        }
    }
}

/// Small icon for an EQ: the hardware mode's symbol, the game's icon, or a star.
pub(crate) fn render_eq_icon(choice: &EqChoice, title: &str) -> AnyElement {
    let glyph = |text: &'static str, color: u32| {
        div()
            .size(px(ICON_PX))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .text_color(rgb(color))
            .child(text)
            .into_any_element()
    };
    match choice {
        EqChoice::Hardware(index) => glyph(
            hw_preset_glyph(*index),
            PRESETS
                .iter()
                .find(|p| p.index == *index)
                .map_or(palette::ACCENT, |p| p.accent_hex),
        ),
        EqChoice::Saved(id) => match game_icon_for_preset(id, title) {
            Some(icon) => render_game_icon(icon, ICON_PX, 5.0, 0xffffff22).into_any_element(),
            None => glyph("★", palette::ACCENT),
        },
    }
}

#[derive(Clone)]
struct EqOption {
    choice: EqChoice,
    label: SharedString,
    /// Title used to look up the game's icon; empty for hardware modes.
    icon_title: SharedString,
}

impl EqOption {
    fn row(&self) -> gpui_kit::Div {
        div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(render_eq_icon(&self.choice, &self.icon_title))
            .child(div().min_w_0().truncate().child(self.label.clone()))
    }
}

type SelectHandler = Rc<dyn Fn(EqChoice, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct EqDropdown {
    id: &'static str,
    lang: Language,
    selected: Option<EqChoice>,
    groups: Rc<Vec<(&'static str, Vec<EqOption>)>>,
    on_select: SelectHandler,
}

#[derive(Default)]
struct DropdownState {
    open: bool,
    /// The last open or close came from the keyboard, so it is not animated.
    instant: bool,
    /// Whether the menu was open when the current mouse press began. The press itself already
    /// closes the menu, so without this the click that follows would open it again.
    open_at_press: bool,
    /// Kept while the menu animates out.
    menu: Option<Entity<PopupMenu>>,
    trigger_width: Pixels,
    shown: Option<EqChoice>,
    shown_gen: u64,
    /// Where focus returns when the menu closes.
    previous_focus: Option<FocusHandle>,
    dismiss_subscription: Option<Subscription>,
}

impl EqDropdown {
    pub(crate) fn new(
        id: &'static str,
        lang: Language,
        selected_hw: Option<u8>,
        selected_saved: Option<&str>,
        official_presets: &[SavedPreset],
        saved_presets: &[SavedPreset],
        on_select: impl Fn(EqChoice, &mut App) + 'static,
    ) -> Self {
        let from_presets = |presets: &[SavedPreset]| {
            presets
                .iter()
                .map(|p| EqOption {
                    choice: EqChoice::Saved(p.id.clone()),
                    label: compact_preset_title(&p.title).into(),
                    icon_title: p.title.clone().into(),
                })
                .collect()
        };
        let hardware = GAME_MODE_PRESET_ORDER
            .into_iter()
            .map(|index| EqOption {
                choice: EqChoice::Hardware(index),
                label: lang.preset_short_name(index).into(),
                icon_title: SharedString::default(),
            })
            .collect();
        Self {
            id,
            lang,
            selected: EqChoice::from_selection(selected_hw, selected_saved),
            groups: Rc::new(vec![
                (lang.strings().hardware_modes, hardware),
                (
                    lang.presets_section_official(),
                    from_presets(official_presets),
                ),
                (lang.presets_section_saved(), from_presets(saved_presets)),
            ]),
            on_select: Rc::new(on_select),
        }
    }
}

fn close(state: &Entity<DropdownState>, window: &mut Window, cx: &mut App) {
    if !state.read(cx).open {
        return;
    }
    let instant = window.last_input_was_keyboard();
    let (menu, previous) = state.update(cx, |state, cx| {
        state.open = false;
        state.instant = instant;
        cx.notify();
        (state.menu.clone(), state.previous_focus.take())
    });
    // Leave focus alone if the choice already moved it somewhere else.
    let menu_focused = menu.is_some_and(|menu| menu.focus_handle(cx).contains_focused(window, cx));
    if menu_focused {
        match previous {
            Some(previous) => previous.focus(window, cx),
            None => window.blur(cx),
        }
    }
}

fn open(
    state: &Entity<DropdownState>,
    groups: &Rc<Vec<(&'static str, Vec<EqOption>)>>,
    selected: &Option<EqChoice>,
    on_select: &SelectHandler,
    window: &mut Window,
    cx: &mut App,
) {
    let width = state.read(cx).trigger_width;
    let menu = PopupMenu::build(window, cx, |mut menu, _window, _cx| {
        menu = menu
            .scrollable(true)
            .max_h(px(320.0))
            .min_w(width)
            .check_side(Side::Right);
        let shown = groups.iter().filter(|(_, options)| !options.is_empty());
        for (index, (title, options)) in shown.enumerate() {
            if index > 0 {
                menu = menu.separator();
            }
            menu = menu.label(*title);
            for option in options {
                let (row, choice) = (option.clone(), option.choice.clone());
                let (on_select, state) = (on_select.clone(), state.downgrade());
                menu = menu.item(
                    PopupMenuItem::element(move |_window, _cx| row.row())
                        .accessibility_label(option.label.clone())
                        .checked(selected.as_ref() == Some(&option.choice))
                        .on_click(move |_ev, _window, cx| {
                            // Ignore clicks on a menu that is already on its way out.
                            let is_open = state.upgrade().is_some_and(|s| s.read(cx).open);
                            if is_open {
                                on_select(choice.clone(), cx);
                            }
                        }),
                );
            }
        }
        menu
    });
    let weak = state.downgrade();
    let subscription = window.subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
        if let Some(state) = weak.upgrade() {
            close(&state, window, cx);
        }
    });
    let previous_focus = window.focused(cx);
    menu.focus_handle(cx).focus(window, cx);
    let instant = window.last_input_was_keyboard();
    state.update(cx, |state, cx| {
        state.open = true;
        state.instant = instant;
        state.menu = Some(menu);
        state.previous_focus = previous_focus;
        state.dismiss_subscription = Some(subscription);
        cx.notify();
    });
}

impl RenderOnce for EqDropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            lang,
            selected,
            groups,
            on_select,
        } = self;
        let state =
            window.use_keyed_state(SharedString::from(format!("{id}-state")), cx, |_, _| {
                DropdownState::default()
            });
        let is_open = state.read(cx).open;

        let duration = if state.read(cx).instant {
            Duration::ZERO
        } else if is_open {
            motion::DURATION_POPOVER
        } else {
            motion::DURATION_POPOVER_EXIT
        };
        let presence = Presence::new(SharedString::from(format!("{id}-presence")), is_open)
            .transition(Transition::new(duration).ease(motion::ease_out_enter))
            .sample(window, cx);
        let progress = presence.progress;

        state.update(cx, |state, _| {
            if !presence.should_render() {
                state.menu = None;
                state.dismiss_subscription = None;
            }
            if state.shown != selected {
                state.shown = selected.clone();
                state.shown_gen += 1;
            }
        });
        let (menu, shown_gen) = {
            let state = state.read(cx);
            (state.menu.clone(), state.shown_gen)
        };

        let current = selected.as_ref().and_then(|choice| {
            groups
                .iter()
                .flat_map(|(_, options)| options)
                .find(|option| option.choice == *choice)
        });
        let label: SharedString = match current {
            Some(option) => option.label.clone(),
            None => lang.game_choose_eq().into(),
        };
        let value = match current {
            Some(option) => option.row().text_color(rgb(palette::TEXT_PRIMARY)),
            None => div()
                .min_w_0()
                .truncate()
                .text_color(rgb(palette::TEXT_SECONDARY))
                .child(label.clone()),
        }
        .relative()
        .font_weight(FontWeight::MEDIUM);
        let value = if shown_gen == 0 {
            value.into_any_element()
        } else {
            value
                .with_animation(
                    (id, shown_gen),
                    motion::enter_animation(motion::DURATION_MICRO),
                    |el, t| el.opacity(t).top(px(4.0 * (1.0 - t))),
                )
                .into_any_element()
        };

        let trigger = div()
            .relative()
            .w_full()
            .capture_any_mouse_down({
                let state = state.clone();
                move |_, _, cx| state.update(cx, |state, _| state.open_at_press = state.open)
            })
            .child(
                Button::new(id)
                    .secondary()
                    .small()
                    .w_full()
                    .selected(is_open)
                    .accessibility_label(label)
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(value)
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .xsmall()
                                    .flex_shrink_0()
                                    .text_color(rgb(if is_open {
                                        palette::ACCENT
                                    } else {
                                        palette::TEXT_SECONDARY
                                    }))
                                    .rotate(radians(std::f32::consts::PI * progress)),
                            ),
                    )
                    .on_click({
                        let state = state.clone();
                        move |ev, window, cx| {
                            let open_at_press = state
                                .update(cx, |state, _| std::mem::take(&mut state.open_at_press))
                                && !ev.is_keyboard();
                            if open_at_press || state.read(cx).open {
                                close(&state, window, cx);
                            } else {
                                open(&state, &groups, &selected, &on_select, window, cx);
                            }
                        }
                    }),
            )
            .child(
                canvas(
                    move |bounds, _window, cx| {
                        state.update(cx, |state, _| state.trigger_width = bounds.size.width)
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );

        Popup::new(SharedString::from(format!("{id}-popup")), trigger)
            // Opens upward: the button sits at the bottom of its form.
            .anchor(Anchor::BottomLeft)
            .offset(px(4.0))
            .w_full()
            .when_some(menu.filter(|_| presence.should_render()), |popup, menu| {
                popup.content(
                    div()
                        .relative()
                        .top(px(MENU_TRAVEL_PX * (1.0 - progress)))
                        .opacity(progress)
                        .child(menu),
                )
            })
    }
}
