use gortex_bar::dashboard::DashboardServer;
use gortex_bar::gortex::actions::DaemonAction;
use gortex_bar::gortex::cli;
use gortex_bar::platform::{self, SingleInstanceLock};
use gortex_bar::scheduler::{Scheduler, SchedulerEvent};
use gortex_bar::settings;
use gortex_bar::tray::{TrayCommand, TrayController};
use gortex_bar::ui::app_model::{ActiveView, AppModel, TraySyncEvent};
use gortex_bar::ui::assets::EmbeddedAssets;
use gortex_bar::ui::popover::PopoverView;
use gpui::{
    App, AppContext, Application, Entity, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct PopoverManager {
    window: Option<WindowHandle<PopoverView>>,
    last_blur_at: Option<Instant>,
    last_shown_at: Option<Instant>,
}

impl PopoverManager {
    fn new() -> Self {
        Self {
            window: None,
            last_blur_at: None,
            last_shown_at: None,
        }
    }

    fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

fn close_popover(mgr: &Rc<RefCell<PopoverManager>>, scheduler: &Scheduler, cx: &mut App) {
    let handle = mgr.borrow_mut().window.take();
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_view, window, _cx| {
            window.remove_window();
        });
    }
    scheduler.set_visible(false);
}

fn open_popover(
    mgr: &Rc<RefCell<PopoverManager>>,
    model: &Entity<AppModel>,
    tray: &Rc<TrayController>,
    scheduler: &Scheduler,
    cx: &mut App,
) {
    if let Some(existing) = mgr.borrow().window {
        platform::activate_app();
        let _ = existing.update(cx, |_view, window, _cx| {
            window.activate_window();
        });
        mgr.borrow_mut().last_shown_at = Some(Instant::now());
        scheduler.set_visible(true);
        return;
    }

    let placement = platform::popover_placement(tray.raw(), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(placement.bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: placement.display_id,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("dev.gortex.bar".to_string()),
        window_min_size: None,
        window_decorations: None,
        tabbing_identifier: None,
    };

    let model_for_win = model.clone();
    let mgr_for_blur = mgr.clone();
    let sched_for_blur = scheduler.clone();
    let mgr_for_dismiss = mgr.clone();
    let sched_for_dismiss = scheduler.clone();

    let on_blur: Rc<dyn Fn(&mut gpui::Window, &mut App)> = Rc::new(move |window, _cx| {
        let should_ignore = mgr_for_blur
            .borrow()
            .last_shown_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250));
        if should_ignore {
            return;
        }
        {
            let mut state = mgr_for_blur.borrow_mut();
            state.last_blur_at = Some(Instant::now());
            state.window = None;
        }
        sched_for_blur.set_visible(false);
        window.remove_window();
    });

    let on_dismiss: Rc<dyn Fn(&mut gpui::Window, &mut App)> = Rc::new(move |window, _cx| {
        {
            let mut state = mgr_for_dismiss.borrow_mut();
            state.last_blur_at = Some(Instant::now());
            state.window = None;
        }
        sched_for_dismiss.set_visible(false);
        window.remove_window();
    });

    // Mark shown and activate before opening so transient activation events during
    // window creation or tray NSMenu dismissal cannot immediately blur-close it.
    mgr.borrow_mut().last_shown_at = Some(Instant::now());
    platform::activate_app();

    match cx.open_window(options, |window, cx| {
        cx.new(|cx| PopoverView::new(model_for_win, window, cx, on_blur, on_dismiss))
    }) {
        Ok(handle) => {
            {
                let mut state = mgr.borrow_mut();
                state.window = Some(handle);
                state.last_shown_at = Some(Instant::now());
            }
            platform::activate_app();
            let _ = handle.update(cx, |_view, window, _cx| {
                window.activate_window();
            });
            scheduler.set_visible(true);
        }
        Err(err) => {
            eprintln!("gortex-bar: failed to open popover window: {err:#}");
        }
    }
}

fn toggle_popover(
    mgr: &Rc<RefCell<PopoverManager>>,
    model: &Entity<AppModel>,
    tray: &Rc<TrayController>,
    scheduler: &Scheduler,
    cx: &mut App,
) {
    if mgr.borrow().is_open() {
        close_popover(mgr, scheduler, cx);
        return;
    }
    let recently_blurred = mgr
        .borrow()
        .last_blur_at
        .is_some_and(|t| t.elapsed() < Duration::from_millis(150));
    if recently_blurred {
        return;
    }
    open_popover(mgr, model, tray, scheduler, cx);
}

fn main() {
    let _single_instance = match SingleInstanceLock::acquire() {
        Some(lock) => lock,
        None => {
            eprintln!("gortex-bar is already running. Look for the gortex icon in the menu bar.");
            return;
        }
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("gortex-bar-tokio")
        .build()
        .expect("failed to start Tokio runtime");
    let rt_handle = runtime.handle().clone();

    let prefs = settings::read();
    if !prefs.binary_path.is_empty() {
        cli::set_binary_path(Some(&prefs.binary_path));
    }

    let scheduler = Scheduler::new(rt_handle.clone());
    let dashboard = DashboardServer::new(rt_handle.clone());
    dashboard.set_idle_ms_bg(prefs.dashboard_idle_ms);

    Application::new()
        .with_assets(EmbeddedAssets)
        .run(move |cx: &mut App| {
            platform::hide_dock_icon();

            let (tray_cmd_tx, tray_cmd_rx) = async_channel::unbounded::<TrayCommand>();
            let (tray_sync_tx, tray_sync_rx) = async_channel::unbounded::<TraySyncEvent>();

            let tray = Rc::new(
                TrayController::create(tray_cmd_tx).expect("failed to create macOS menu bar icon"),
            );

            let model = cx.new(|_cx| {
                AppModel::new(
                    scheduler.clone(),
                    dashboard.clone(),
                    rt_handle.clone(),
                    tray_sync_tx,
                )
            });

            // Apply initial cached snapshot tooltip to tray.
            tray.update_tooltip(model.read(cx).snapshot.as_ref());

            // Start polling scheduler and prime the cache.
            scheduler.start();
            scheduler.trigger_refresh(false, "startup");

            // Ensure clean shutdown on Cmd+Q or system quit.
            let sched_for_quit = scheduler.clone();
            let dash_for_quit = dashboard.clone();
            cx.on_app_quit(move |_cx| {
                let s = sched_for_quit.clone();
                let d = dash_for_quit.clone();
                async move {
                    s.stop();
                    d.stop_blocking();
                }
            })
            .detach();

            let popover_mgr = Rc::new(RefCell::new(PopoverManager::new()));

            // Bridge Tokio scheduler events into GPUI foreground.
            let mut sched_rx = scheduler.subscribe();
            let (sched_tx_async, sched_rx_async) = async_channel::unbounded::<SchedulerEvent>();
            rt_handle.spawn(async move {
                while let Ok(ev) = sched_rx.recv().await {
                    if sched_tx_async.send(ev).await.is_err() {
                        break;
                    }
                }
            });

            let model_for_sched = model.clone();
            cx.spawn(async move |cx| {
                while let Ok(ev) = sched_rx_async.recv().await {
                    let _ = cx.update(|cx| {
                        model_for_sched.update(cx, |m, cx| match ev {
                            SchedulerEvent::Busy { busy, .. } => m.set_busy(busy, cx),
                            SchedulerEvent::Snapshot(snap) => m.apply_snapshot(snap, cx),
                        });
                    });
                }
            })
            .detach();

            // Bridge Dashboard status updates into GPUI foreground.
            let mut dash_rx = dashboard.subscribe();
            let (dash_tx_async, dash_rx_async) = async_channel::unbounded();
            rt_handle.spawn(async move {
                while let Ok(status) = dash_rx.recv().await {
                    if dash_tx_async.send(status).await.is_err() {
                        break;
                    }
                }
            });

            let model_for_dash = model.clone();
            cx.spawn(async move |cx| {
                while let Ok(status) = dash_rx_async.recv().await {
                    let _ = cx.update(|cx| {
                        model_for_dash.update(cx, |m, cx| {
                            m.set_dashboard_running(status.running, cx);
                        });
                    });
                }
            })
            .detach();

            // Keep native tray tooltip and "Stop Dashboard" menu item synced on main thread.
            let tray_for_sync = tray.clone();
            cx.spawn(async move |_cx| {
                while let Ok(ev) = tray_sync_rx.recv().await {
                    match ev {
                        TraySyncEvent::Snapshot(snap) => {
                            tray_for_sync.update_tooltip(snap.as_ref());
                        }
                        TraySyncEvent::DashboardRunning(running) => {
                            tray_for_sync.set_dashboard_running(running);
                        }
                    }
                }
            })
            .detach();

            // Handle left-click and right-click context menu events from the macOS tray icon.
            let mgr_for_tray = popover_mgr.clone();
            let model_for_tray = model.clone();
            let tray_for_cmd = tray.clone();
            let sched_for_tray = scheduler.clone();
            cx.spawn(async move |cx| {
                while let Ok(cmd) = tray_cmd_rx.recv().await {
                    let _ = cx.update(|cx| match cmd {
                        TrayCommand::TogglePopover => {
                            toggle_popover(
                                &mgr_for_tray,
                                &model_for_tray,
                                &tray_for_cmd,
                                &sched_for_tray,
                                cx,
                            );
                        }
                        TrayCommand::ShowPopover => {
                            open_popover(
                                &mgr_for_tray,
                                &model_for_tray,
                                &tray_for_cmd,
                                &sched_for_tray,
                                cx,
                            );
                        }
                        TrayCommand::OpenDashboard => {
                            model_for_tray.update(cx, |m, cx| m.open_dashboard(cx));
                        }
                        TrayCommand::StopDashboard => {
                            model_for_tray.update(cx, |m, cx| m.stop_dashboard(cx));
                        }
                        TrayCommand::Refresh => {
                            model_for_tray.update(cx, |m, cx| m.refresh_now("tray", cx));
                        }
                        TrayCommand::Sync => {
                            model_for_tray.update(cx, |m, cx| m.sync_now(cx));
                        }
                        TrayCommand::DaemonStart => {
                            model_for_tray.update(cx, |m, cx| {
                                m.run_daemon_action(DaemonAction::Start, cx);
                            });
                        }
                        TrayCommand::DaemonStop => {
                            model_for_tray.update(cx, |m, cx| {
                                m.run_daemon_action(DaemonAction::Stop, cx);
                            });
                        }
                        TrayCommand::OpenSettings => {
                            model_for_tray.update(cx, |m, cx| m.open_settings(cx));
                            open_popover(
                                &mgr_for_tray,
                                &model_for_tray,
                                &tray_for_cmd,
                                &sched_for_tray,
                                cx,
                            );
                        }
                        TrayCommand::OpenDocs => {
                            model_for_tray.read(cx).open_docs();
                        }
                        TrayCommand::Quit => {
                            model_for_tray.update(cx, |m, cx| m.quit(cx));
                        }
                    });
                }
            })
            .detach();

            // If gortex is not installed, open the popover on launch so the
            // "gortex is not installed" banner is visible without a click.
            // Wait briefly so the status item has a frame to anchor to.
            if cli::resolve_binary().is_none() && std::env::var("GX_SHOT_VIEW").is_err() {
                let mgr_for_launch = popover_mgr.clone();
                let model_for_launch = model.clone();
                let tray_for_launch = tray.clone();
                let sched_for_launch = scheduler.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(600))
                        .await;
                    let _ = cx.update(|cx| {
                        open_popover(
                            &mgr_for_launch,
                            &model_for_launch,
                            &tray_for_launch,
                            &sched_for_launch,
                            cx,
                        );
                    });
                })
                .detach();
            }

            // Support dev preview flags (GX_SHOT_VIEW=settings|repo) to open popover immediately.
            if let Ok(view_name) = std::env::var("GX_SHOT_VIEW") {
                model.update(cx, |m, cx| {
                    if view_name == "settings" {
                        m.open_settings(cx);
                    } else if view_name == "repo"
                        && let Ok(repo_path) = std::env::var("GX_SHOT_REPO")
                    {
                        m.view = ActiveView::Repo(repo_path);
                        cx.notify();
                    }
                });
                open_popover(&popover_mgr, &model, &tray, &scheduler, cx);
            }
        });
}
