use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::{
    set_reduce_motion_preference, InteractiveElementExt as _, ReduceMotionPreference, ScrollBounce,
};
use gpui_kit::{
    div, point, prelude::FluentBuilder as _, px, size, App, AppContext as _, Bounds, Context,
    FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PlatformInput,
    QuitMode, Render, ScrollDelta, ScrollEvent, ScrollHandle, ScrollSource,
    StatefulInteractiveElement as _, Styled, TouchPhase, Window, WindowBounds, WindowOptions,
};

use moondrop_hub_gpui::ui::context_menu::{
    clamp_context_menu_origin, estimate_context_menu_size, render_context_menu_overlay,
    ContextMenuEntry, ContextMenuIcon, ContextMenuItem, ContextMenuState, CONTEXT_MENU_MARGIN_PX,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum TestAction {
    FirstDisabled,
    FirstPin,
    FirstDelete,
    SecondApply,
    SecondCopy,
}

struct ContextMenuTestView {
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    menu: Option<ContextMenuState<TestAction>>,
    menu_gen: u64,
    card_a_left_clicks: usize,
    card_b_left_clicks: usize,
    invoked_actions: Vec<TestAction>,
    escape_leaked_hits: usize,
    scroll_hits: usize,
}

impl ContextMenuTestView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            menu: None,
            menu_gen: 0,
            card_a_left_clicks: 0,
            card_b_left_clicks: 0,
            invoked_actions: Vec::new(),
            escape_leaked_hits: 0,
            scroll_hits: 0,
        }
    }

    fn open_card_a_menu(&mut self, pos: (f32, f32), cx: &mut Context<Self>) {
        self.menu_gen = self.menu_gen.wrapping_add(1);
        let entries = vec![
            ContextMenuEntry::Item(
                ContextMenuItem::new(
                    "test-a-disabled",
                    "Apply (Offline)",
                    ContextMenuIcon::Play,
                    TestAction::FirstDisabled,
                )
                .disabled(true),
            ),
            ContextMenuEntry::Item(ContextMenuItem::new(
                "test-a-pin",
                "Pin to Quick Access",
                ContextMenuIcon::Pin,
                TestAction::FirstPin,
            )),
            ContextMenuEntry::Divider,
            ContextMenuEntry::Item(
                ContextMenuItem::new(
                    "test-a-delete",
                    "Delete Preset",
                    ContextMenuIcon::Trash,
                    TestAction::FirstDelete,
                )
                .danger(),
            ),
        ];
        self.menu = Some(ContextMenuState::new(pos, entries, self.menu_gen));
        cx.notify();
    }

    fn open_card_b_menu(&mut self, pos: (f32, f32), cx: &mut Context<Self>) {
        self.menu_gen = self.menu_gen.wrapping_add(1);
        let entries = vec![
            ContextMenuEntry::Item(ContextMenuItem::new(
                "test-b-apply",
                "Apply to MOONDROP Rays",
                ContextMenuIcon::Play,
                TestAction::SecondApply,
            )),
            ContextMenuEntry::Item(ContextMenuItem::new(
                "test-b-copy",
                "Copy Equalizer APO Text",
                ContextMenuIcon::Copy,
                TestAction::SecondCopy,
            )),
        ];
        self.menu = Some(ContextMenuState::new(pos, entries, self.menu_gen));
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    fn set_hover(&mut self, idx: Option<usize>, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.as_mut() {
            if menu.set_hover_index(idx) {
                cx.notify();
            }
        }
    }

    fn invoke_action(&mut self, action: TestAction, cx: &mut Context<Self>) {
        self.menu = None;
        self.invoked_actions.push(action);
        cx.notify();
    }
}

impl Render for ContextMenuTestView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let viewport_size = (vp.width.as_f32(), vp.height.as_f32());

        let scroll_inner = div()
            .id("ctx-test-scroll-area")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .lock_scroll_axis()
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_none()
                    .h(px(1200.0))
                    .on_scroll(cx.listener(|this, _ev: &ScrollEvent, _w, cx| {
                        this.scroll_hits += 1;
                        this.close_menu(cx);
                    }))
                    // Card A near top-left (default down-right menu opening)
                    .child(
                        div()
                            .id("ctx-test-card-a")
                            .absolute()
                            .left(px(20.0))
                            .top(px(20.0))
                            .w(px(160.0))
                            .h(px(64.0))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, ev: &MouseDownEvent, _w, cx| {
                                    cx.stop_propagation();
                                    this.open_card_a_menu(
                                        (ev.position.x.as_f32(), ev.position.y.as_f32()),
                                        cx,
                                    );
                                }),
                            )
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.card_a_left_clicks += 1;
                                cx.notify();
                            })),
                    )
                    // Card B near bottom-right corner (forces left + upward edge flip)
                    .child(
                        div()
                            .id("ctx-test-card-b")
                            .absolute()
                            .left(px(360.0))
                            .top(px(300.0))
                            .w(px(140.0))
                            .h(px(64.0))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, ev: &MouseDownEvent, _w, cx| {
                                    cx.stop_propagation();
                                    this.open_card_b_menu(
                                        (ev.position.x.as_f32(), ev.position.y.as_f32()),
                                        cx,
                                    );
                                }),
                            )
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.card_b_left_clicks += 1;
                                cx.notify();
                            })),
                    ),
            );

        let bounce = ScrollBounce::new("ctx-test-bounce", &self.scroll_handle, scroll_inner)
            .scroll_wheel(false)
            .enabled(!cx.reduce_motion());

        div()
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| {
                if this.menu.is_some() {
                    match ev.keystroke.key.to_ascii_lowercase().as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_menu(cx);
                        }
                        "down" | "arrowdown" => {
                            cx.stop_propagation();
                            if let Some(m) = this.menu.as_mut() {
                                if m.move_selection(1) {
                                    cx.notify();
                                }
                            }
                        }
                        "up" | "arrowup" => {
                            cx.stop_propagation();
                            if let Some(m) = this.menu.as_mut() {
                                if m.move_selection(-1) {
                                    cx.notify();
                                }
                            }
                        }
                        "enter" | "return" => {
                            cx.stop_propagation();
                            let action = this
                                .menu
                                .as_ref()
                                .and_then(|m| m.selected_action().cloned());
                            if let Some(act) = action {
                                this.invoke_action(act, cx);
                            } else {
                                this.close_menu(cx);
                            }
                        }
                        _ => {}
                    }
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.escape_leaked_hits += 1;
                    cx.notify();
                }
            }))
            .child(bounce)
            .when_some(self.menu.as_ref(), |root, menu| {
                root.child(render_context_menu_overlay(
                    menu,
                    viewport_size,
                    |this, _w, cx| this.close_menu(cx),
                    |this, idx, cx| this.set_hover(idx, cx),
                    |this, action, _w, cx| this.invoke_action(action, cx),
                    cx,
                ))
            })
    }
}

fn dispatch_click(window: &mut Window, cx: &mut App, x: f32, y: f32, button: MouseButton) {
    let pos = point(px(x), px(y));
    let _ = window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: pos,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }),
        cx,
    );
    let _ = window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: pos,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    let _ = window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: pos,
            modifiers: Modifiers::default(),
            click_count: 1,
        }),
        cx,
    );
}

fn dispatch_key(window: &mut Window, cx: &mut App, key: &str) {
    let _ = window.dispatch_event(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: Keystroke {
                modifiers: Modifiers::default(),
                key: key.to_string(),
                key_char: None,
            },
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
}

fn dispatch_wheel(window: &mut Window, cx: &mut App, x: f32, y: f32, lines_y: f32) {
    let pos = point(px(x), px(y));
    let _ = window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: pos,
            pressed_button: None,
            modifiers: Modifiers::default(),
        }),
        cx,
    );
    let _ = window.dispatch_event(
        PlatformInput::Scroll(ScrollEvent {
            position: pos,
            delta: ScrollDelta::Lines(point(0.0, lines_y)),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        }),
        cx,
    );
}

fn check(cond: bool, msg: impl Into<String>) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

#[test]
fn context_menu_dispatch_handles_right_click_edge_flip_keyboard_and_dismissal() {
    let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let completed: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let failure_inner = failure.clone();
    let completed_inner = completed.clone();

    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);

            let opening = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(60.0), px(60.0)),
                        size(px(520.0), px(380.0)),
                    ))),
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| ContextMenuTestView::new(window, cx)),
            );

            cx.spawn(async move |cx| {
                let run_result: Result<(), String> = async {
                    let (window_handle, view) = opening
                        .await
                        .map_err(|e| format!("open hidden GPUI test window failed: {e}"))?;

                    window_handle
                        .update(cx, |_, window, _| {
                            window.resize(size(px(520.0), px(380.0)));
                        })
                        .map_err(|e| format!("resize GPUI test window failed: {e}"))?;
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    window_handle
                        .update(cx, |_, window, cx| {
                            for _ in 0..2 {
                                window.draw(cx).clear(cx);
                            }
                        })
                        .map_err(|e| format!("initial GPUI draw failed: {e}"))?;

                    // 1. Right-click Card A -> opens menu down-right, does NOT trigger Card A left-click.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 80.0, 50.0, MouseButton::Right);
                            window.draw(cx).clear(cx);

                            let v = view.read(cx);
                            check(
                                v.card_a_left_clicks == 0,
                                format!(
                                    "right-click must NOT trigger card left-click, got {}",
                                    v.card_a_left_clicks
                                ),
                            )?;
                            let menu = v
                                .menu
                                .as_ref()
                                .ok_or_else(|| "context menu must open on Card A right-click".to_string())?;
                            let vp = window.viewport_size();
                            let menu_size = estimate_context_menu_size(&menu.entries);
                            let ((ox, oy), opens_upward) = clamp_context_menu_origin(
                                menu.anchor,
                                menu_size,
                                (vp.width.as_f32(), vp.height.as_f32()),
                                CONTEXT_MENU_MARGIN_PX,
                            );
                            check(
                                !opens_upward && (ox - 80.0).abs() < 1.0 && (oy - 50.0).abs() < 1.0,
                                format!(
                                    "Card A menu should open down-right at (80, 50), got ({ox}, {oy}), upward={opens_upward}"
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 1 failed: {e}"))??;

                    // 2. While Card A's menu is open, right-clicking Card B near the bottom-right corner
                    //    cleanly replaces the menu in a single right-click AND flips/clamps within viewport.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 460.0, 340.0, MouseButton::Right);
                            window.draw(cx).clear(cx);

                            let v = view.read(cx);
                            check(
                                v.card_b_left_clicks == 0,
                                "right-click on Card B must NOT trigger Card B left-click",
                            )?;
                            let menu = v.menu.as_ref().ok_or_else(|| {
                                "single right-click on Card B must replace Card A menu".to_string()
                            })?;
                            let vp = window.viewport_size();
                            let vw = vp.width.as_f32();
                            let vh = vp.height.as_f32();
                            let menu_size = estimate_context_menu_size(&menu.entries);
                            let ((ox, oy), opens_upward) = clamp_context_menu_origin(
                                menu.anchor,
                                menu_size,
                                (vw, vh),
                                CONTEXT_MENU_MARGIN_PX,
                            );
                            check(
                                opens_upward,
                                format!(
                                    "bottom-right Card B menu must flip upward, anchor={:?}, vh={vh}, menu_h={}",
                                    menu.anchor, menu_size.1
                                ),
                            )?;
                            check(
                                ox >= CONTEXT_MENU_MARGIN_PX - 0.5
                                    && ox + menu_size.0 <= vw - CONTEXT_MENU_MARGIN_PX + 0.5,
                                format!("flipped menu X={ox} must stay inside viewport width {vw}"),
                            )?;
                            check(
                                oy >= CONTEXT_MENU_MARGIN_PX - 0.5
                                    && oy + menu_size.1 <= vh - CONTEXT_MENU_MARGIN_PX + 0.5,
                                format!("flipped menu Y={oy} must stay inside viewport height {vh}"),
                            )?;
                            check(
                                menu.entries.len() == 2,
                                format!("Card B menu should have 2 entries, got {}", menu.entries.len()),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 2 failed: {e}"))??;

                    // 3. Keyboard ArrowDown + Enter on Card A's menu skips disabled first item,
                    //    selects CardAPin, invokes it, and closes the menu.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 80.0, 50.0, MouseButton::Right);
                            window.draw(cx).clear(cx);

                            dispatch_key(window, cx, "down");
                            window.draw(cx).clear(cx);
                            let sel = view
                                .read(cx)
                                .menu
                                .as_ref()
                                .and_then(|m| m.selected_index);
                            check(
                                sel == Some(1),
                                format!(
                                    "ArrowDown must skip disabled item 0 and select item 1, got {sel:?}"
                                ),
                            )?;

                            dispatch_key(window, cx, "enter");
                            window.draw(cx).clear(cx);
                            let v = view.read(cx);
                            check(
                                v.menu.is_none(),
                                "Enter must close the context menu after invoking action",
                            )?;
                            check(
                                v.invoked_actions == vec![TestAction::FirstPin],
                                format!(
                                    "Enter must invoke FirstPin, got {:?}",
                                    v.invoked_actions
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 3 failed: {e}"))??;

                    // 4. Escape closes the context menu AND consumes the event (does NOT leak).
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 80.0, 50.0, MouseButton::Right);
                            window.draw(cx).clear(cx);
                            check(view.read(cx).menu.is_some(), "menu must be open before Escape")?;

                            dispatch_key(window, cx, "escape");
                            window.draw(cx).clear(cx);
                            let v = view.read(cx);
                            check(v.menu.is_none(), "Escape must close the context menu")?;
                            check(
                                v.escape_leaked_hits == 0,
                                format!(
                                    "Escape must stop propagation when closing menu, leaked={}",
                                    v.escape_leaked_hits
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 4 failed: {e}"))??;

                    // 5. Left-clicking outside on the backdrop (directly over Card A) closes the menu
                    //    AND does NOT trigger Card A's left-click handler.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 460.0, 340.0, MouseButton::Right);
                            window.draw(cx).clear(cx);
                            check(view.read(cx).menu.is_some(), "Card B menu must be open")?;

                            dispatch_click(window, cx, 80.0, 50.0, MouseButton::Left);
                            window.draw(cx).clear(cx);
                            let v = view.read(cx);
                            check(
                                v.menu.is_none(),
                                "outside left-click on backdrop must close the context menu",
                            )?;
                            check(
                                v.card_a_left_clicks == 0,
                                format!(
                                    "backdrop click must stop propagation and NOT trigger Card A left-click, got {}",
                                    v.card_a_left_clicks
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 5 failed: {e}"))??;

                    // 6. Scrolling the scrollable container closes the open context menu cleanly.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            dispatch_click(window, cx, 80.0, 50.0, MouseButton::Right);
                            window.draw(cx).clear(cx);
                            check(view.read(cx).menu.is_some(), "menu must be open before scroll")?;

                            dispatch_wheel(window, cx, 350.0, 200.0, -3.0);
                            window.draw(cx).clear(cx);
                            let v = view.read(cx);
                            check(
                                v.scroll_hits >= 1,
                                "scroll event must still reach scrollable content",
                            )?;
                            check(
                                v.menu.is_none(),
                                "scrolling must automatically close the open context menu",
                            )?;
                            window.remove_window();
                            Ok(())
                        })
                        .map_err(|e| format!("case 6 failed: {e}"))??;

                    Ok(())
                }
                .await;

                if let Err(err) = run_result {
                    *failure_inner.borrow_mut() = Some(err);
                } else {
                    *completed_inner.borrow_mut() = true;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

    if let Some(err) = failure.borrow().as_ref() {
        panic!("GPUI context menu dispatch regression test failed: {err}");
    }
    assert!(
        *completed.borrow(),
        "GPUI context menu dispatch test did not run to completion"
    );
}
