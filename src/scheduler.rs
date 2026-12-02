use crate::gortex::models::Snapshot;
use crate::gortex::queries::{self, now_millis};
use crate::{settings, state};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, Notify, broadcast};
use tokio::task::JoinHandle;

#[derive(Debug, Clone)]
pub enum SchedulerEvent {
    Busy { busy: bool, label: String },
    Snapshot(Snapshot),
}

struct InnerState {
    inflight: bool,
    trailing: Option<String>,
    consecutive_failures: u32,
    last_reason: String,
    poll_task: Option<JoinHandle<()>>,
}

/// Polling + click-to-refresh scheduler with single-flight execution and trailing refresh queuing.
#[derive(Clone)]
pub struct Scheduler {
    inner: Arc<Mutex<InnerState>>,
    visible: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    done_notify: Arc<Notify>,
    events_tx: broadcast::Sender<SchedulerEvent>,
    runtime: Handle,
}

impl Scheduler {
    pub fn new(runtime: Handle) -> Self {
        let (events_tx, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(Mutex::new(InnerState {
                inflight: false,
                trailing: None,
                consecutive_failures: 0,
                last_reason: "startup".to_string(),
                poll_task: None,
            })),
            visible: Arc::new(AtomicBool::new(false)),
            stopped: Arc::new(AtomicBool::new(false)),
            done_notify: Arc::new(Notify::new()),
            events_tx,
            runtime,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SchedulerEvent> {
        self.events_tx.subscribe()
    }

    fn emit(&self, event: SchedulerEvent) {
        let _ = self.events_tx.send(event);
    }

    pub fn start(&self) {
        self.stopped.store(false, Ordering::SeqCst);
        let sched = self.clone();
        let handle = self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                if sched.stopped.load(Ordering::SeqCst) {
                    break;
                }
                if !sched.visible.load(Ordering::SeqCst) {
                    continue;
                }
                let (inflight, failures) = {
                    let guard = sched.inner.lock().await;
                    (guard.inflight, guard.consecutive_failures)
                };
                if inflight {
                    continue;
                }
                let backoff = 1u64
                    .checked_shl(failures.min(4))
                    .unwrap_or(6)
                    .min(6);
                let wait_ms = settings::read().refresh_ms.saturating_mul(backoff);
                let fetched_at = state::get().map(|s| s.fetched_at).unwrap_or(0);
                let age = now_millis().saturating_sub(fetched_at);
                if age >= wait_ms {
                    let s = sched.clone();
                    sched.runtime.spawn(async move {
                        let _ = s.refresh(false, "poll").await;
                    });
                }
            }
        });

        let inner = self.inner.clone();
        self.runtime.spawn(async move {
            let mut guard = inner.lock().await;
            if let Some(prev) = guard.poll_task.take() {
                prev.abort();
            }
            guard.poll_task = Some(handle);
        });
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let inner = self.inner.clone();
        self.runtime.spawn(async move {
            let mut guard = inner.lock().await;
            if let Some(task) = guard.poll_task.take() {
                task.abort();
            }
        });
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::SeqCst);
        if visible {
            let sched = self.clone();
            self.runtime.spawn(async move {
                let _ = sched.refresh(true, "open").await;
            });
        }
    }

    pub fn trigger_refresh(&self, force: bool, reason: impl Into<String>) {
        let sched = self.clone();
        let reason = reason.into();
        self.runtime.spawn(async move {
            let _ = sched.refresh(force, &reason).await;
        });
    }

    pub async fn refresh(&self, force: bool, reason: &str) -> Snapshot {
        loop {
            let should_run = {
                let mut guard = self.inner.lock().await;
                if guard.inflight {
                    if force {
                        guard.trailing = Some(reason.to_string());
                    }
                    false
                } else {
                    guard.inflight = true;
                    true
                }
            };

            if !should_run {
                self.done_notify.notified().await;
                if let Some(snap) = state::get() {
                    return snap;
                }
                return Snapshot::default();
            }

            let mut current_reason = reason.to_string();
            let mut latest;

            loop {
                latest = self.run_once(&current_reason).await;

                let next_reason = {
                    let mut guard = self.inner.lock().await;
                    if let Some(queued) = guard.trailing.take() {
                        Some(queued)
                    } else {
                        guard.inflight = false;
                        None
                    }
                };

                match next_reason {
                    Some(queued) => {
                        current_reason = queued;
                    }
                    None => {
                        self.done_notify.notify_waiters();
                        return latest;
                    }
                }
            }
        }
    }

    async fn run_once(&self, reason: &str) -> Snapshot {
        let started = now_millis();
        let label = if reason == "open" {
            "Refreshing…"
        } else {
            "Updating…"
        };
        self.emit(SchedulerEvent::Busy {
            busy: true,
            label: label.to_string(),
        });

        let current_settings = settings::read();
        let mut snapshot = queries::fetch_snapshot(&current_settings.cost_model).await;
        let finished = now_millis();
        snapshot.fetched_at = finished;
        snapshot.latency_ms = finished.saturating_sub(started);
        snapshot.reason = reason.to_string();

        let hard_failure = snapshot.has_daemon_error();
        {
            let mut guard = self.inner.lock().await;
            guard.consecutive_failures = if hard_failure {
                guard.consecutive_failures.saturating_add(1)
            } else {
                0
            };
            guard.last_reason = reason.to_string();
        }

        let stored = state::set(snapshot);
        self.emit(SchedulerEvent::Busy {
            busy: false,
            label: String::new(),
        });
        self.emit(SchedulerEvent::Snapshot(stored.clone()));
        stored
    }
}
