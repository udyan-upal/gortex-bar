use crate::dashboard::DashboardServer;
use crate::gortex::actions::{self, DaemonAction, RepoAction};
use crate::gortex::cli;
use crate::gortex::models::{ActionResult, Snapshot};
use crate::platform;
use crate::scheduler::Scheduler;
use crate::settings::{self, Settings, SettingsPatch};
use crate::state;
use gpui::Context;
use std::time::Duration;
use tokio::runtime::Handle;

pub const DOCS_URL: &str = "https://gortex.dev/docs";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveView {
    Overview,
    Repo(String),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavingsRange {
    Today,
    Week,
    All,
}

impl SavingsRange {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 days",
            Self::All => "All time",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSelect {
    Interval,
    Model,
    DashboardIdle,
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub message: String,
    pub detail: String,
    pub is_error: bool,
    pub id: u64,
}

pub enum TraySyncEvent {
    Snapshot(Option<Snapshot>),
    DashboardRunning(bool),
}

/// Central GPUI state entity backing the popover UI and tray synchronization.
pub struct AppModel {
    pub snapshot: Option<Snapshot>,
    pub settings: Settings,
    pub view: ActiveView,
    pub range: SavingsRange,
    pub busy: bool,
    pub pending: bool,
    pub opening_dashboard: bool,
    pub dashboard_running: bool,
    pub confirm_untrack: Option<String>,
    pub service_installed: bool,
    pub binary_path: String,
    pub toast: Option<ToastMessage>,
    pub open_select: Option<SettingsSelect>,
    toast_seq: u64,
    pub scheduler: Scheduler,
    pub dashboard: DashboardServer,
    pub runtime: Handle,
    tray_sync_tx: async_channel::Sender<TraySyncEvent>,
}

impl AppModel {
    pub fn new(
        scheduler: Scheduler,
        dashboard: DashboardServer,
        runtime: Handle,
        tray_sync_tx: async_channel::Sender<TraySyncEvent>,
    ) -> Self {
        let initial_settings = settings::read();
        let initial_snapshot = state::get();
        let binary_path = cli::resolve_binary()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "gortex".to_string());

        Self {
            snapshot: initial_snapshot,
            settings: initial_settings,
            view: ActiveView::Overview,
            range: SavingsRange::Week,
            busy: false,
            pending: false,
            opening_dashboard: false,
            dashboard_running: dashboard.is_running_blocking(),
            confirm_untrack: None,
            service_installed: false,
            binary_path,
            toast: None,
            open_select: None,
            toast_seq: 0,
            scheduler,
            dashboard,
            runtime,
            tray_sync_tx,
        }
    }

    pub fn notify_tray_snapshot(&self) {
        let _ = self
            .tray_sync_tx
            .try_send(TraySyncEvent::Snapshot(self.snapshot.clone()));
    }

    pub fn notify_tray_dashboard(&self, running: bool) {
        let _ = self
            .tray_sync_tx
            .try_send(TraySyncEvent::DashboardRunning(running));
    }

    pub fn apply_snapshot(&mut self, mut snapshot: Snapshot, cx: &mut Context<Self>) {
        if std::env::var("GX_SHOT_OFFLINE").as_deref() == Ok("1") {
            snapshot.daemon = None;
            snapshot.errors.push(crate::gortex::models::SnapshotError {
                source: "daemon".into(),
                kind: "daemon-down".into(),
                message: "Daemon is not running.".into(),
            });
        }
        if !snapshot.model.is_empty() {
            self.settings.cost_model = snapshot.model.clone();
        }
        if let ActiveView::Repo(ref path) = self.view {
            let still_there = snapshot.repos.iter().any(|r| &r.path == path);
            if !still_there {
                self.view = ActiveView::Overview;
            }
        }
        self.snapshot = Some(snapshot);
        self.notify_tray_snapshot();
        cx.notify();
    }

    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    pub fn set_dashboard_running(&mut self, running: bool, cx: &mut Context<Self>) {
        self.dashboard_running = running;
        self.notify_tray_dashboard(running);
        cx.notify();
    }

    pub fn show_toast(
        &mut self,
        message: impl Into<String>,
        detail: impl Into<String>,
        is_error: bool,
        cx: &mut Context<Self>,
    ) {
        let msg = message.into();
        if msg.is_empty() {
            return;
        }
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let id = self.toast_seq;
        self.toast = Some(ToastMessage {
            message: msg,
            detail: detail.into(),
            is_error,
            id,
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(4200))
                .await;
            let _ = this.update(cx, |model, cx| {
                if model.toast.as_ref().is_some_and(|t| t.id == id) {
                    model.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn show_action_toast(&mut self, res: &ActionResult, cx: &mut Context<Self>) {
        if !res.message.is_empty() {
            self.show_toast(res.message.clone(), res.detail.clone(), !res.ok, cx);
        }
    }

    pub fn set_range(&mut self, range: SavingsRange, cx: &mut Context<Self>) {
        self.range = range;
        cx.notify();
    }

    pub fn open_repo(&mut self, path: String, cx: &mut Context<Self>) {
        self.view = ActiveView::Repo(path);
        self.confirm_untrack = None;
        self.open_select = None;
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        self.view = ActiveView::Overview;
        self.confirm_untrack = None;
        self.open_select = None;
        cx.notify();
    }

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.view = ActiveView::Settings;
        self.confirm_untrack = None;
        self.open_select = None;
        self.binary_path = cli::resolve_binary()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "gortex".to_string());
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let installed = cx
                .background_executor()
                .spawn(async move { runtime.block_on(actions::service_status()) })
                .await;
            let _ = this.update(cx, |model, cx| {
                model.service_installed = installed;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_select(&mut self, select: SettingsSelect, cx: &mut Context<Self>) {
        if self.open_select == Some(select) {
            self.open_select = None;
        } else {
            self.open_select = Some(select);
        }
        cx.notify();
    }

    pub fn close_select(&mut self, cx: &mut Context<Self>) {
        if self.open_select.is_some() {
            self.open_select = None;
            cx.notify();
        }
    }

    pub fn refresh_now(&mut self, reason: &'static str, cx: &mut Context<Self>) {
        self.busy = true;
        cx.notify();
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move { runtime.block_on(scheduler.refresh(true, reason)) })
                .await;
            let _ = this.update(cx, |model, cx| {
                model.busy = false;
                model.apply_snapshot(snap, cx);
            });
        })
        .detach();
    }

    pub fn open_dashboard(&mut self, cx: &mut Context<Self>) {
        if self.opening_dashboard {
            return;
        }
        self.opening_dashboard = true;
        cx.notify();

        let dashboard = self.dashboard.clone();
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();

        cx.spawn(async move |this, cx| {
            let (res, refreshed_snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(dashboard.open(platform::open_url));
                    let snap = if res.restarted {
                        Some(runtime.block_on(scheduler.refresh(true, "dashboard:http")))
                    } else {
                        None
                    };
                    (res, snap)
                })
                .await;

            let _ = this.update(cx, |model, cx| {
                model.opening_dashboard = false;
                if res.url.is_some() || res.running {
                    model.set_dashboard_running(true, cx);
                }
                if let Some(snap) = refreshed_snap {
                    model.apply_snapshot(snap, cx);
                }
                model.show_action_toast(&res, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_dashboard(&mut self, cx: &mut Context<Self>) {
        let dashboard = self.dashboard.clone();
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let stopped = cx
                .background_executor()
                .spawn(async move { runtime.block_on(dashboard.stop()) })
                .await;
            let _ = this.update(cx, |model, cx| {
                model.set_dashboard_running(false, cx);
                if stopped {
                    model.show_toast("Dashboard server stopped.", "", false, cx);
                }
            });
        })
        .detach();
    }

    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        let cwd = actions::tracked_cwd(self.snapshot.as_ref());
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(actions::sync(cwd));
                    let snap = runtime.block_on(scheduler.refresh(true, "sync"));
                    (res, snap)
                })
                .await;

            let _ = this.update(cx, |model, cx| {
                model.pending = false;
                model.confirm_untrack = None;
                model.apply_snapshot(snap, cx);
                model.show_action_toast(&res, cx);
            });
        })
        .detach();
    }

    pub fn run_daemon_action(&mut self, action: DaemonAction, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        if action == DaemonAction::Start {
            self.show_toast("Starting daemon…", "", false, cx);
        }
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(actions::daemon(action));
                    let reason = format!("daemon:{}", action.as_str());
                    let snap = runtime.block_on(scheduler.refresh(true, &reason));
                    (res, snap)
                })
                .await;

            let _ = this.update(cx, |model, cx| {
                model.pending = false;
                model.confirm_untrack = None;
                model.apply_snapshot(snap, cx);
                model.show_action_toast(&res, cx);
            });
        })
        .detach();
    }

    pub fn reveal_current_repo(&mut self) {
        if let ActiveView::Repo(ref path) = self.view {
            let tracked = self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.repos.iter().any(|r| &r.path == path));
            if tracked {
                platform::reveal_in_finder(path);
            }
        }
    }

    pub fn reindex_current_repo(&mut self, cx: &mut Context<Self>) {
        let ActiveView::Repo(path) = self.view.clone() else {
            return;
        };
        if self.pending {
            return;
        }
        self.pending = true;
        let snap_clone = self.snapshot.clone();
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(actions::repo(
                        RepoAction::Reindex,
                        &path,
                        snap_clone.as_ref(),
                    ));
                    let snap = runtime.block_on(scheduler.refresh(true, "repo:reindex"));
                    (res, snap)
                })
                .await;

            let _ = this.update(cx, |model, cx| {
                model.pending = false;
                model.confirm_untrack = None;
                model.apply_snapshot(snap, cx);
                model.show_action_toast(&res, cx);
            });
        })
        .detach();
    }

    pub fn untrack_current_repo(&mut self, cx: &mut Context<Self>) {
        let ActiveView::Repo(path) = self.view.clone() else {
            return;
        };
        let missing = self
            .snapshot
            .as_ref()
            .and_then(|s| s.repos.iter().find(|r| r.path == path))
            .is_some_and(|r| r.missing);
        let action = if missing {
            RepoAction::Remove
        } else {
            RepoAction::Untrack
        };
        if self.confirm_untrack.as_deref() != Some(path.as_str()) {
            self.confirm_untrack = Some(path);
            let prompt = if missing {
                "Click again to remove this repository from gortex."
            } else {
                "Click again to untrack this repository."
            };
            self.show_toast(prompt, "", false, cx);
            return;
        }
        if self.pending {
            return;
        }
        self.pending = true;
        self.confirm_untrack = None;
        self.view = ActiveView::Overview;
        let snap_clone = self.snapshot.clone();
        let scheduler = self.scheduler.clone();
        let runtime = self.runtime.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (res, snap) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(actions::repo(action, &path, snap_clone.as_ref()));
                    let snap = runtime.block_on(scheduler.refresh(true, "repo:untrack"));
                    (res, snap)
                })
                .await;

            let _ = this.update(cx, |model, cx| {
                model.pending = false;
                model.apply_snapshot(snap, cx);
                model.show_action_toast(&res, cx);
            });
        })
        .detach();
    }

    pub fn update_settings(&mut self, patch: SettingsPatch, cx: &mut Context<Self>) {
        let changed_model = patch.cost_model.is_some();
        let changed_idle = patch.dashboard_idle_ms.is_some();
        let next = settings::update(patch);
        self.settings = next.clone();
        self.open_select = None;

        if changed_idle {
            self.dashboard.set_idle_ms_bg(next.dashboard_idle_ms);
        }
        if changed_model {
            self.refresh_now("model", cx);
        }
        self.notify_tray_snapshot();
        cx.notify();
    }

    pub fn toggle_daemon_login_item(&mut self, cx: &mut Context<Self>) {
        let target = !self.service_installed;
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let (res, installed) = cx
                .background_executor()
                .spawn(async move {
                    let res = runtime.block_on(actions::set_daemon_login_item(target));
                    let installed = runtime.block_on(actions::service_status());
                    (res, installed)
                })
                .await;
            let _ = this.update(cx, |model, cx| {
                model.service_installed = installed;
                model.show_action_toast(&res, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens `prices.json` (per-model USD per million tokens) in a text editor,
    /// creating it first with every model seen so far at its current price.
    /// Edits apply on the next refresh.
    pub fn open_prices_file(&mut self, cx: &mut Context<Self>) {
        let mut current = std::collections::BTreeMap::new();
        if let Some(savings) = self.snapshot.as_ref().and_then(|s| s.savings.as_ref()) {
            for m in savings.buckets.all.models.iter().filter(|m| !m.fallback) {
                current.insert(m.model.clone(), m.per_million);
            }
        }
        match crate::pricing::ensure_overrides_file(&current) {
            Ok(path) => platform::open_in_text_editor(&path),
            Err(e) => self.show_toast("Could not create prices.json", e.to_string(), true, cx),
        }
    }

    pub fn open_docs(&self) {
        platform::open_url(DOCS_URL);
    }

    pub fn quit(&self, cx: &mut Context<Self>) {
        self.scheduler.stop();
        self.dashboard.stop_blocking();
        cx.quit();
    }
}
