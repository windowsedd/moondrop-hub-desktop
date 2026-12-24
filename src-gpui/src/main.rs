#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{
    point, px, size, AnyWindowHandle, App, AppContext as _, Bounds, Entity, TitlebarOptions,
    WindowBounds, WindowKind, WindowOptions,
};

use moondrop_hub_gpui::autostart;
use moondrop_hub_gpui::icon::RgbaImage;
use moondrop_hub_gpui::state::AppBackend;
use moondrop_hub_gpui::tray::{TrayController, TrayEvent};
use moondrop_hub_gpui::ui;
use moondrop_hub_gpui::ui::hub_webview::HubWebView;
use moondrop_hub_gpui::ui::tray_popover::{
    collect_popover_actions, compute_popover_placement, PopoverAction, TrayPopoverView,
    POPOVER_HEIGHT, POPOVER_WIDTH,
};
use moondrop_hub_gpui::ui::MoondropAppView;
use moondrop_hub_gpui::{paths, single_instance};

const MAIN_WINDOW_TITLE: &str = "MOONDROP Hub Desktop";
const MAIN_WINDOW_WIDTH: f32 = 1080.0;
const MAIN_WINDOW_HEIGHT: f32 = 740.0;
const MAIN_WINDOW_MIN_WIDTH: f32 = 880.0;
const MAIN_WINDOW_MIN_HEIGHT: f32 = 600.0;

const BACKUP_WEB_TITLE: &str = "MOONDROP Hub — Classic Web UI (Backup)";
const BACKUP_WEB_WIDTH: f32 = 1280.0;
const BACKUP_WEB_HEIGHT: f32 = 820.0;
const BACKUP_WEB_MIN_WIDTH: f32 = 1024.0;
const BACKUP_WEB_MIN_HEIGHT: f32 = 680.0;

#[derive(Default)]
struct WindowCoordinator {
    main_window: Option<(AnyWindowHandle, Entity<MoondropAppView>)>,
    backup_webview_window: Option<(AnyWindowHandle, Entity<HubWebView>)>,
    popover_window: Option<(AnyWindowHandle, Entity<TrayPopoverView>)>,
    last_popover_closed_at: Option<Instant>,
    opening_main: bool,
    opening_backup_web: bool,
    opening_popover: bool,
    quitting: bool,
}

const POPOVER_REOPEN_DEBOUNCE: Duration = Duration::from_millis(250);

fn primary_display_scale_factor(logical_width: f32) -> f32 {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
        if logical_width > 1.0 {
            let physical_w = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32;
            if physical_w > 1.0 {
                let scale = physical_w / logical_width;
                if scale.is_finite() {
                    return scale.clamp(1.0, 4.0);
                }
            }
        }
    }
    let _ = logical_width;
    1.0
}

fn open_or_focus_main_window(
    coordinator: Rc<RefCell<WindowCoordinator>>,
    backend: Arc<AppBackend>,
    tray_icon_tx: Sender<RgbaImage>,
    open_backup_webview_tx: Sender<()>,
    cx: &mut App,
) {
    let existing = coordinator.borrow().main_window.clone();
    if let Some((handle, _)) = existing {
        if handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
        {
            return;
        }
        coordinator.borrow_mut().main_window = None;
    }

    {
        let mut state = coordinator.borrow_mut();
        if state.opening_main || state.quitting {
            return;
        }
        state.opening_main = true;
    }

    let bounds = Bounds::centered(
        None,
        size(px(MAIN_WINDOW_WIDTH), px(MAIN_WINDOW_HEIGHT)),
        cx,
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(MAIN_WINDOW_TITLE.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: true,
        is_minimizable: true,
        window_min_size: Some(size(px(MAIN_WINDOW_MIN_WIDTH), px(MAIN_WINDOW_MIN_HEIGHT))),
        ..Default::default()
    };

    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            let mut view = MoondropAppView::new(
                backend,
                Some(tray_icon_tx),
                Some(open_backup_webview_tx),
                window,
                cx,
            );
            view.start_auto_update_check(window, cx);
            view
        })
    });

    cx.spawn(async move |_cx| {
        let opened = task.await;
        let mut state = coordinator.borrow_mut();
        state.opening_main = false;
        if let Ok((handle, view)) = opened {
            state.main_window = Some((handle, view));
        }
    })
    .detach();
}

/// Opens (or focuses) the backup embedded MOONDROP Hub WebView window on demand.
fn open_or_focus_backup_webview(
    coordinator: Rc<RefCell<WindowCoordinator>>,
    backend: Arc<AppBackend>,
    cx: &mut App,
) {
    let existing = coordinator.borrow().backup_webview_window.clone();
    if let Some((handle, _)) = existing {
        if handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
        {
            return;
        }
        coordinator.borrow_mut().backup_webview_window = None;
    }

    {
        let mut state = coordinator.borrow_mut();
        if state.opening_backup_web || state.quitting {
            return;
        }
        state.opening_backup_web = true;
    }

    let bounds = Bounds::centered(None, size(px(BACKUP_WEB_WIDTH), px(BACKUP_WEB_HEIGHT)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(BACKUP_WEB_TITLE.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: true,
        is_minimizable: true,
        window_min_size: Some(size(px(BACKUP_WEB_MIN_WIDTH), px(BACKUP_WEB_MIN_HEIGHT))),
        ..Default::default()
    };

    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| HubWebView::new(backend, window, cx))
    });

    cx.spawn(async move |_cx| {
        let opened = task.await;
        let mut state = coordinator.borrow_mut();
        state.opening_backup_web = false;
        if let Ok((handle, view)) = opened {
            state.backup_webview_window = Some((handle, view));
        }
    })
    .detach();
}

fn close_popover_window(coordinator: &Rc<RefCell<WindowCoordinator>>, cx: &mut App) {
    let handle = {
        let mut state = coordinator.borrow_mut();
        let h = state.popover_window.take().map(|(h, _)| h);
        if h.is_some() {
            state.last_popover_closed_at = Some(Instant::now());
        }
        h
    };
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
}

fn toggle_popover_window(
    cursor_x_phys: f64,
    cursor_y_phys: f64,
    coordinator: Rc<RefCell<WindowCoordinator>>,
    backend: Arc<AppBackend>,
    action_tx: Sender<PopoverAction>,
    tray_icon_tx: Sender<RgbaImage>,
    cx: &mut App,
) {
    if coordinator.borrow().popover_window.is_some() {
        close_popover_window(&coordinator, cx);
        return;
    }

    {
        let mut state = coordinator.borrow_mut();
        if state.opening_popover || state.quitting {
            return;
        }
        if state
            .last_popover_closed_at
            .is_some_and(|closed_at| closed_at.elapsed() < POPOVER_REOPEN_DEBOUNCE)
        {
            return;
        }
        state.opening_popover = true;
    }

    let (work_bounds, display_id, scale_factor) = if let Some(display) = cx.primary_display() {
        let full_w = f32::from(display.bounds().size.width);
        let scale = primary_display_scale_factor(full_w);
        (display.visible_bounds(), Some(display.id()), scale)
    } else {
        (
            Bounds {
                origin: point(px(0.0), px(0.0)),
                size: size(px(1920.0), px(1040.0)),
            },
            None,
            1.0,
        )
    };

    let cursor_x_logical = (cursor_x_phys as f32) / scale_factor;
    let cursor_y_logical = (cursor_y_phys as f32) / scale_factor;
    let (origin_x, origin_y, opens_upward) = compute_popover_placement(
        cursor_x_logical,
        cursor_y_logical,
        POPOVER_WIDTH,
        POPOVER_HEIGHT,
        f32::from(work_bounds.origin.x),
        f32::from(work_bounds.origin.y),
        f32::from(work_bounds.size.width),
        f32::from(work_bounds.size.height),
    );

    let popover_bounds = Bounds {
        origin: point(px(origin_x), px(origin_y)),
        size: size(px(POPOVER_WIDTH), px(POPOVER_HEIGHT)),
    };

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(popover_bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id,
        ..Default::default()
    };

    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            TrayPopoverView::new(
                backend,
                action_tx,
                Some(tray_icon_tx),
                opens_upward,
                window,
                cx,
            )
        })
    });

    cx.spawn(async move |_cx| {
        let opened = task.await;
        let mut state = coordinator.borrow_mut();
        state.opening_popover = false;
        if let Ok((handle, view)) = opened {
            state.popover_window = Some((handle, view));
        }
    })
    .detach();
}

fn quit_application(
    coordinator: &Rc<RefCell<WindowCoordinator>>,
    tray_slot: &Rc<RefCell<Option<TrayController>>>,
    watcher_running: &Arc<AtomicBool>,
    cx: &mut App,
) {
    {
        let mut state = coordinator.borrow_mut();
        if state.quitting {
            return;
        }
        state.quitting = true;
    }

    watcher_running.store(false, Ordering::Relaxed);
    close_popover_window(coordinator, cx);
    if let Some((handle, _)) = coordinator.borrow_mut().backup_webview_window.take() {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
    if let Some((handle, _)) = coordinator.borrow_mut().main_window.take() {
        let _ = handle.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
    tray_slot.borrow_mut().take();
    cx.quit();
}

fn main() {
    let start_minimized = autostart::has_minimized_arg(std::env::args());

    let data_dir = paths::app_data_dir().unwrap_or_default();
    let Some(instance) = single_instance::acquire(&data_dir, !start_minimized) else {
        return;
    };

    let backend = match AppBackend::new(start_minimized) {
        Ok(b) => Arc::new(b),
        Err(err) => {
            eprintln!("Failed to initialize MOONDROP Hub backend: {err}");
            return;
        }
    };

    // Background 2-second Auto Game Mode watcher thread.
    let watcher_running = Arc::new(AtomicBool::new(true));
    let game_ui_dirty = Arc::new(AtomicBool::new(false));
    {
        let watcher_backend = backend.clone();
        let running = watcher_running.clone();
        let dirty = game_ui_dirty.clone();
        std::thread::Builder::new()
            .name("moondrop-game-detector".to_string())
            .spawn(move || {
                while running.load(Ordering::Relaxed) {
                    if let Some((applied, changed)) = watcher_backend.poll_game_detector() {
                        if applied.is_some() || changed {
                            dirty.store(true, Ordering::Release);
                        }
                    }
                    // Sleep `game_poll_interval_secs` in 500ms increments so shutdown and live interval changes stay responsive.
                    let interval_secs = watcher_backend.game_poll_interval_secs();
                    let ticks = (interval_secs * 2).max(2);
                    for _ in 0..ticks {
                        if !running.load(Ordering::Relaxed) {
                            break;
                        }
                        if watcher_backend.game_poll_interval_secs() < interval_secs {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            })
            .ok();
    }

    let app_watcher_running = watcher_running.clone();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::apply_dark_theme(cx);
            ui::load_fonts(cx);
            ui::apply_font(backend.preferences().font, backend.language(), cx);
            ui::apply_animations_preference(backend.is_animations_enabled(), cx);

            let initial_icon = backend.load_tray_icon();
            let tray_slot = Rc::new(RefCell::new(match TrayController::new(&initial_icon) {
                Ok(controller) => Some(controller),
                Err(err) => {
                    eprintln!("Warning: system tray unavailable: {err}");
                    None
                }
            }));

            let (tray_icon_tx, tray_icon_rx) = mpsc::channel::<RgbaImage>();
            let (popover_action_tx, popover_action_rx) = mpsc::channel::<PopoverAction>();
            let (backup_web_tx, backup_web_rx) = mpsc::channel::<()>();
            let coordinator = Rc::new(RefCell::new(WindowCoordinator::default()));

            // Track window closures and enforce Lightweight Mode vs Exit semantics.
            {
                let close_coord = coordinator.clone();
                let close_backend = backend.clone();
                let close_tray = tray_slot.clone();
                let close_running = app_watcher_running.clone();
                cx.on_window_closed(move |cx, closed_id| {
                    let (was_main, has_backup_open, already_quitting) = {
                        let mut state = close_coord.borrow_mut();
                        let quitting = state.quitting;
                        let mut main_closed = false;
                        if state
                            .main_window
                            .as_ref()
                            .is_some_and(|(h, _)| h.window_id() == closed_id)
                        {
                            state.main_window = None;
                            main_closed = true;
                        }
                        if state
                            .backup_webview_window
                            .as_ref()
                            .is_some_and(|(h, _)| h.window_id() == closed_id)
                        {
                            state.backup_webview_window = None;
                        }
                        if state
                            .popover_window
                            .as_ref()
                            .is_some_and(|(h, _)| h.window_id() == closed_id)
                        {
                            state.popover_window = None;
                            state.last_popover_closed_at = Some(Instant::now());
                        }
                        (main_closed, state.backup_webview_window.is_some(), quitting)
                    };

                    let has_tray = close_tray.borrow().is_some();
                    if was_main
                        && !has_backup_open
                        && !already_quitting
                        && (!close_backend.is_lightweight_mode() || !has_tray)
                    {
                        quit_application(&close_coord, &close_tray, &close_running, cx);
                    }
                })
                .detach();
            }

            // Open native GPUI main window on launch unless started with `--minimized` / `-m`.
            if !start_minimized || tray_slot.borrow().is_none() {
                open_or_focus_main_window(
                    coordinator.clone(),
                    backend.clone(),
                    tray_icon_tx.clone(),
                    backup_web_tx.clone(),
                    cx,
                );
            }

            // Lightweight 50ms foreground poll loop bridging tray events, live icon updates,
            // popover actions, backup WebView launch requests, and game detector UI refreshes.
            let poll_coord = coordinator.clone();
            let poll_tray = tray_slot.clone();
            let poll_backend = backend.clone();
            let poll_running = app_watcher_running.clone();
            let poll_dirty = game_ui_dirty.clone();
            let poll_icon_tx = tray_icon_tx.clone();
            let poll_action_tx = popover_action_tx.clone();
            let poll_backup_tx = backup_web_tx.clone();

            cx.spawn(async move |cx| loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;

                let keep_going = cx.update(|cx| {
                    if poll_coord.borrow().quitting {
                        return false;
                    }

                    // 0. An update is waiting for the app to close.
                    if poll_backend.is_quit_requested() {
                        quit_application(&poll_coord, &poll_tray, &poll_running, cx);
                        return false;
                    }

                    // The app was started again: show the window of this copy instead.
                    if instance.take_show_request() {
                        close_popover_window(&poll_coord, cx);
                        open_or_focus_main_window(
                            poll_coord.clone(),
                            poll_backend.clone(),
                            poll_icon_tx.clone(),
                            poll_backup_tx.clone(),
                            cx,
                        );
                    }

                    // 1. Drain live tray icon updates sent by Settings view or Tray Icon tab.
                    let mut latest_icon = None;
                    while let Ok(img) = tray_icon_rx.try_recv() {
                        latest_icon = Some(img);
                    }
                    if let Some(img) = latest_icon {
                        if let Some(tray) = poll_tray.borrow().as_ref() {
                            let _ = tray.set_icon(&img);
                        }
                    }

                    // 2. Drain backup WebView open requests from the native GPUI sidebar.
                    let mut open_backup_web = false;
                    while backup_web_rx.try_recv().is_ok() {
                        open_backup_web = true;
                    }

                    // 3. Drain native tray click & context-menu events.
                    let events = poll_tray
                        .borrow()
                        .as_ref()
                        .map(|t| t.poll_events())
                        .unwrap_or_default();
                    for ev in events {
                        match ev {
                            TrayEvent::TogglePopover { x, y } => {
                                toggle_popover_window(
                                    x,
                                    y,
                                    poll_coord.clone(),
                                    poll_backend.clone(),
                                    poll_action_tx.clone(),
                                    poll_icon_tx.clone(),
                                    cx,
                                );
                            }
                            TrayEvent::OpenMainWindow => {
                                close_popover_window(&poll_coord, cx);
                                open_or_focus_main_window(
                                    poll_coord.clone(),
                                    poll_backend.clone(),
                                    poll_icon_tx.clone(),
                                    poll_backup_tx.clone(),
                                    cx,
                                );
                            }
                            TrayEvent::OpenBackupWebView => {
                                open_backup_web = true;
                            }
                            TrayEvent::Quit => {
                                quit_application(&poll_coord, &poll_tray, &poll_running, cx);
                                return false;
                            }
                        }
                    }

                    if open_backup_web {
                        close_popover_window(&poll_coord, cx);
                        open_or_focus_backup_webview(poll_coord.clone(), poll_backend.clone(), cx);
                    }

                    // 4. Drain actions emitted by the GPUI tray popover (footer + state mutations).
                    let popover_batch = collect_popover_actions(popover_action_rx.try_iter());
                    if popover_batch.quit {
                        quit_application(&poll_coord, &poll_tray, &poll_running, cx);
                        return false;
                    }
                    if popover_batch.open_main_window {
                        close_popover_window(&poll_coord, cx);
                        open_or_focus_main_window(
                            poll_coord.clone(),
                            poll_backend.clone(),
                            poll_icon_tx.clone(),
                            poll_backup_tx.clone(),
                            cx,
                        );
                    }

                    // 5. Refresh open windows when the background game detector or tray popover mutated state.
                    let game_dirty = poll_dirty.swap(false, Ordering::AcqRel);
                    if game_dirty || popover_batch.state_changed {
                        let main_win = poll_coord.borrow().main_window.clone();
                        if let Some((handle, view)) = main_win {
                            let _ = handle.update(cx, |_, window, cx| {
                                view.update(cx, |v, cx| {
                                    if game_dirty {
                                        v.on_game_detector_update(window, cx);
                                    } else {
                                        v.refresh_all(window, cx);
                                    }
                                });
                            });
                        }
                        let backup_win = poll_coord.borrow().backup_webview_window.clone();
                        if let Some((handle, view)) = backup_win {
                            let _ = handle.update(cx, |_, _window, cx| {
                                view.update(cx, |v, cx| v.notify_external_state_change(cx));
                            });
                        }
                    }
                    if game_dirty {
                        let pop_win = poll_coord.borrow().popover_window.clone();
                        if let Some((handle, view)) = pop_win {
                            let _ = handle.update(cx, |_, window, cx| {
                                view.update(cx, |v, cx| v.refresh(window, cx));
                            });
                        }
                    }

                    true
                });

                if !keep_going {
                    break;
                }
            })
            .detach();
        });

    watcher_running.store(false, Ordering::Relaxed);
}
