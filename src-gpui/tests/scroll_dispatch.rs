use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::{
    set_reduce_motion_preference, InteractiveElementExt as _, ReduceMotionPreference, ScrollBounce,
};
use gpui_kit::{
    div, point, px, size, App, AppContext as _, Bounds, Context, InteractiveElement as _,
    IntoElement, Modifiers, MouseMoveEvent, ParentElement as _, PlatformInput, QuitMode, Render,
    ScrollDelta, ScrollEvent, ScrollHandle, ScrollSource, StatefulInteractiveElement as _, Styled,
    TouchPhase, Window, WindowBounds, WindowOptions,
};

use moondrop_hub_gpui::ui::motion::SmoothScrollState;

struct ScrollDispatchTestView {
    main_handle: ScrollHandle,
    main_smooth: SmoothScrollState,
    nested_handle: ScrollHandle,
    nested_smooth: SmoothScrollState,
    use_scroll_wheel_false: bool,
    main_wheel_hits: usize,
    nested_wheel_hits: usize,
}

impl ScrollDispatchTestView {
    fn new() -> Self {
        Self {
            main_handle: ScrollHandle::new(),
            main_smooth: SmoothScrollState::default(),
            nested_handle: ScrollHandle::new(),
            nested_smooth: SmoothScrollState::default(),
            use_scroll_wheel_false: true,
            main_wheel_hits: 0,
            nested_wheel_hits: 0,
        }
    }

    fn reset_scroll(&mut self) {
        self.main_handle.set_offset(point(px(0.0), px(0.0)));
        self.main_smooth.reset();
        self.nested_handle.set_offset(point(px(0.0), px(0.0)));
        self.nested_smooth.reset();
    }

    fn handle_main_wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx.reduce_motion() || event.delta.precise() {
            return;
        }
        let delta_y: f32 = event.delta.pixel_delta(window.line_height()).y.into();
        let current_y: f32 = self.main_handle.offset().y.into();
        let max_y: f32 = self.main_handle.max_offset().y.into();
        if max_y <= 0.5 {
            return;
        }
        self.main_wheel_hits += 1;
        cx.stop_propagation();
        self.main_smooth
            .push_wheel_delta(current_y, max_y, delta_y * 1.15);
    }

    fn handle_nested_wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx.reduce_motion() || event.delta.precise() {
            return;
        }
        let delta_y: f32 = event.delta.pixel_delta(window.line_height()).y.into();
        let current_y: f32 = self.nested_handle.offset().y.into();
        let max_y: f32 = self.nested_handle.max_offset().y.into();
        if max_y <= 0.5 {
            return;
        }
        let can_scroll_in_dir =
            (delta_y < 0.0 && current_y > -max_y + 0.5) || (delta_y > 0.0 && current_y < -0.5);
        if !can_scroll_in_dir && !self.nested_smooth.animating {
            return;
        }
        self.nested_wheel_hits += 1;
        cx.stop_propagation();
        self.nested_smooth
            .push_wheel_delta(current_y, max_y, delta_y * 1.08);
    }

    fn step_main_frame(&mut self, dt_secs: f32) -> Option<f32> {
        let offset = self.main_handle.offset();
        let current_y: f32 = offset.y.into();
        let max_y: f32 = self.main_handle.max_offset().y.into();
        let next_y = self.main_smooth.step(current_y, max_y, dt_secs)?;
        self.main_handle.set_offset(point(offset.x, px(next_y)));
        Some(next_y)
    }
}

impl Render for ScrollDispatchTestView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nested_box = div()
            .id("test-nested-scroll")
            .w_full()
            .max_h(px(120.0))
            .overflow_y_scroll()
            .track_scroll(&self.nested_handle)
            .lock_scroll_axis()
            .child(div().w_full().h(px(480.0)).on_scroll(cx.listener(
                |this, event, window, cx| {
                    this.handle_nested_wheel(event, window, cx);
                },
            )));

        let scroll_inner = div()
            .id("test-main-scroll-area")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.main_handle)
            .lock_scroll_axis()
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .h_auto()
                    .min_h_full()
                    .flex()
                    .flex_col()
                    .on_scroll(cx.listener(|this, event, window, cx| {
                        this.handle_main_wheel(event, window, cx);
                    }))
                    .child(nested_box)
                    .child(div().w_full().h(px(1400.0))),
            );

        let mut bounce =
            ScrollBounce::new("test-main-scroll-bounce", &self.main_handle, scroll_inner)
                .enabled(!cx.reduce_motion());
        if self.use_scroll_wheel_false {
            bounce = bounce.scroll_wheel(false);
        }

        div()
            .w(px(420.0))
            .h(px(320.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(bounce)
    }
}

fn dispatch_line_wheel(window: &mut Window, cx: &mut App, x: f32, y: f32, lines_y: f32) {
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
fn scroll_bounce_dispatch_preserves_smooth_scroll_and_nested_bubbling() {
    let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let completed: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let failure_inner = failure.clone();
    let completed_inner = completed.clone();

    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            set_reduce_motion_preference(ReduceMotionPreference::Allow, cx);

            let opening = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(40.0), px(40.0)),
                        size(px(420.0), px(320.0)),
                    ))),
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| ScrollDispatchTestView::new()),
            );

            cx.spawn(async move |cx| {
                let run_result: Result<(), String> = async {
                    let (window_handle, view) = opening
                        .await
                        .map_err(|e| format!("open hidden GPUI test window failed: {e}"))?;

                    // Hidden Windows windows start with CW_USEDEFAULT client size until resized;
                    // resize and yield once so Win32 processes WM_SIZE before initial layout/paint.
                    window_handle
                        .update(cx, |_, window, _| {
                            window.resize(size(px(420.0), px(320.0)));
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

                    // 1. With `.scroll_wheel(false)`, a Windows WM_MOUSEWHEEL (`ScrollDelta::Lines`)
                    //    must reach inner `.on_scroll`, NOT snap `handle.offset().y` on frame 0,
                    //    and glide across strictly intermediate frames through real `window.draw(cx)`.
                    let target_y = window_handle
                        .update(cx, |_, window, cx| -> Result<f32, String> {
                            let max_y: f32 = view.read(cx).main_handle.max_offset().y.into();
                            check(
                                max_y > 800.0,
                                format!("main scroll container must overflow viewport, got max_y={max_y}"),
                            )?;
                            let nested_max_y: f32 =
                                view.read(cx).nested_handle.max_offset().y.into();
                            check(
                                nested_max_y > 200.0,
                                format!(
                                    "nested list must overflow its 120px viewport, got max_y={nested_max_y}"
                                ),
                            )?;

                            // Point at y=220 (below the 120px nested list, inside main scroll content).
                            dispatch_line_wheel(window, cx, 200.0, 220.0, -3.0);

                            let v = view.read(cx);
                            check(
                                v.main_wheel_hits == 1,
                                format!(
                                    "ScrollBounce::scroll_wheel(false) must deliver ScrollEvent to inner .on_scroll, hits={}",
                                    v.main_wheel_hits
                                ),
                            )?;
                            check(
                                v.main_smooth.animating,
                                "SmoothScrollState must begin animating on wheel tick",
                            )?;
                            check(
                                v.main_smooth.target_y < -40.0,
                                format!(
                                    "SmoothScrollState target_y should move downward, got {}",
                                    v.main_smooth.target_y
                                ),
                            )?;
                            let offset_after_dispatch: f32 = v.main_handle.offset().y.into();
                            check(
                                offset_after_dispatch.abs() < 0.01,
                                format!(
                                    "handle.offset().y must NOT snap to target on frame 0, got {offset_after_dispatch}"
                                ),
                            )?;
                            Ok(v.main_smooth.target_y)
                        })
                        .map_err(|e| format!("case 1 dispatch failed: {e}"))??;

                    let frame_offsets = window_handle
                        .update(cx, |_, window, cx| {
                            let mut ys = Vec::new();
                            for _ in 0..90 {
                                let stepped =
                                    view.update(cx, |v, _cx| v.step_main_frame(1.0 / 60.0));
                                let Some(y) = stepped else {
                                    break;
                                };
                                ys.push(y);
                                // Run real GPUI prepaint/paint every frame to verify div::prepaint
                                // never clobbers `next_y` or trips the >3.0px manual-drag bailout.
                                window.draw(cx).clear(cx);
                                if !view.read(cx).main_smooth.animating {
                                    break;
                                }
                            }
                            ys
                        })
                        .map_err(|e| format!("case 1 multi-frame glide failed: {e}"))?;

                    check(
                        frame_offsets.len() >= 15,
                        format!(
                            "smooth scroll must glide across many frames, got {} frames: {frame_offsets:?}",
                            frame_offsets.len()
                        ),
                    )?;
                    check(
                        frame_offsets[0] < -1.0 && frame_offsets[0] > target_y * 0.5,
                        format!(
                            "first frame {} must be strictly intermediate between 0.0 and target {}",
                            frame_offsets[0], target_y
                        ),
                    )?;
                    for pair in frame_offsets.windows(2) {
                        check(
                            pair[1] <= pair[0] && pair[1] >= target_y - 0.5,
                            format!(
                                "offsets must decrease monotonically without overshoot: {} -> {} (target {})",
                                pair[0], pair[1], target_y
                            ),
                        )?;
                    }
                    let final_y = *frame_offsets.last().unwrap();
                    check(
                        (final_y - target_y).abs() < 0.5,
                        format!("glide must settle cleanly at target {target_y}, settled at {final_y}"),
                    )?;
                    window_handle
                        .update(cx, |_, _w, cx| {
                            check(
                                !view.read(cx).main_smooth.animating,
                                "SmoothScrollState must stop animating once settled",
                            )
                        })
                        .map_err(|e| format!("case 1 settled check failed: {e}"))??;

                    // 2. Verify nested list ownership & boundary bubbling:
                    //    (a) Hovering inside nested list at y=0 and scrolling DOWN drives ONLY nested list.
                    //    (b) Hovering inside nested list at y=0 and scrolling UP bubbles to main page.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            view.update(cx, |v, cx| {
                                v.reset_scroll();
                                cx.notify();
                            });
                            window.draw(cx).clear(cx);

                            let hits_before = (
                                view.read(cx).main_wheel_hits,
                                view.read(cx).nested_wheel_hits,
                            );
                            dispatch_line_wheel(window, cx, 100.0, 60.0, -3.0);
                            let v = view.read(cx);
                            check(
                                v.nested_wheel_hits == hits_before.1 + 1,
                                "nested list must receive downward wheel when it can scroll",
                            )?;
                            check(
                                v.main_wheel_hits == hits_before.0,
                                "main list must NOT steal wheel when nested list consumes it",
                            )?;
                            check(v.nested_smooth.animating, "nested list must animate")?;
                            check(!v.main_smooth.animating, "main list must remain idle")?;

                            // Main scrolled slightly (-40px, so nested box [0..120] is visible at [0..80]),
                            // nested is at top boundary (y=0), scroll UP -> bubbles to main!
                            view.update(cx, |v, cx| {
                                v.reset_scroll();
                                v.main_handle.set_offset(point(px(0.0), px(-40.0)));
                                cx.notify();
                            });
                            window.draw(cx).clear(cx);

                            let hits_before = (
                                view.read(cx).main_wheel_hits,
                                view.read(cx).nested_wheel_hits,
                            );
                            dispatch_line_wheel(window, cx, 100.0, 40.0, 3.0);
                            let v = view.read(cx);
                            check(
                                v.nested_wheel_hits == hits_before.1,
                                "nested list at top boundary must let upward wheel bubble",
                            )?;
                            check(
                                v.main_wheel_hits == hits_before.0 + 1,
                                "main list must receive bubbled wheel when nested list is at boundary",
                            )?;
                            check(v.main_smooth.animating, "main list must start gliding up")?;
                            check(
                                v.main_smooth.target_y > -40.0,
                                format!(
                                    "main list target_y must move upward from -40.0, got {}",
                                    v.main_smooth.target_y
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 2 nested bubbling failed: {e}"))??;

                    // 3. Negative control: omitting `.scroll_wheel(false)` reproduces the exact Capture-phase hijack.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            view.update(cx, |v, cx| {
                                v.use_scroll_wheel_false = false;
                                v.reset_scroll();
                                cx.notify();
                            });
                            window.draw(cx).clear(cx);

                            let hits_before = view.read(cx).main_wheel_hits;
                            dispatch_line_wheel(window, cx, 200.0, 220.0, -3.0);
                            let v = view.read(cx);
                            check(
                                v.main_wheel_hits == hits_before,
                                "default ScrollBounce (scroll_wheel=true) hijacks wheel before inner .on_scroll",
                            )?;
                            check(
                                !v.main_smooth.animating,
                                "default ScrollBounce leaves SmoothScrollState completely dead",
                            )?;
                            let snapped_y: f32 = v.main_handle.offset().y.into();
                            check(
                                snapped_y < -40.0,
                                format!(
                                    "default ScrollBounce snaps offset in Capture phase, got {snapped_y}"
                                ),
                            )?;
                            Ok(())
                        })
                        .map_err(|e| format!("case 3 negative control failed: {e}"))??;

                    // 4. Reduced motion (`cx.reduce_motion() == true`) must bypass SmoothScrollState
                    //    and let native GPUI `.overflow_y_scroll()` jump immediately.
                    window_handle
                        .update(cx, |_, window, cx| -> Result<(), String> {
                            set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);
                            view.update(cx, |v, cx| {
                                v.use_scroll_wheel_false = true;
                                v.reset_scroll();
                                cx.notify();
                            });
                            window.draw(cx).clear(cx);

                            let hits_before = view.read(cx).main_wheel_hits;
                            dispatch_line_wheel(window, cx, 200.0, 220.0, -3.0);
                            let v = view.read(cx);
                            check(
                                v.main_wheel_hits == hits_before,
                                "reduce_motion must bypass smooth-scroll handler",
                            )?;
                            check(
                                !v.main_smooth.animating,
                                "reduce_motion must not start SmoothScrollState animation",
                            )?;
                            let jumped_y: f32 = v.main_handle.offset().y.into();
                            check(
                                jumped_y < -40.0,
                                format!(
                                    "reduce_motion must allow native GPUI immediate scroll jump, got {jumped_y}"
                                ),
                            )?;
                            window.remove_window();
                            Ok(())
                        })
                        .map_err(|e| format!("case 4 reduce_motion failed: {e}"))??;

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
        panic!("GPUI scroll dispatch regression test failed: {err}");
    }
    assert!(
        *completed.borrow(),
        "GPUI scroll dispatch test did not run to completion"
    );
}
