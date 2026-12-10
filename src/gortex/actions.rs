use crate::gortex::cli::{self, RunOptions};
use crate::gortex::models::{ActionResult, HttpAddr, Snapshot};
use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_DAEMON_HOST: &str = "127.0.0.1";
pub const DEFAULT_DAEMON_PORT: u16 = 4747;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonAction {
    Start,
    Stop,
    Restart,
}

impl DaemonAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoAction {
    Reindex,
    Untrack,
    /// Forget a checkout whose folder no longer exists (`gortex untrack` cannot resolve it).
    Remove,
}

impl RepoAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Reindex => "reindex",
            Self::Untrack => "untrack",
            Self::Remove => "remove",
        }
    }
}

pub fn parse_http_addr(raw: &str) -> Option<HttpAddr> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("HTTP://"))
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
        .unwrap_or(trimmed);
    let cleaned = without_scheme.split('/').next().unwrap_or("");
    let idx = cleaned.rfind(':')?;
    let host_part = cleaned[..idx]
        .trim_start_matches('[')
        .trim_end_matches(']');
    let port: u16 = cleaned[idx + 1..].parse().ok()?;
    if port == 0 {
        return None;
    }
    let connect_host = if host_part.is_empty() || host_part == "0.0.0.0" || host_part == "::" {
        DEFAULT_DAEMON_HOST
    } else {
        host_part
    };
    let bind_host = if host_part.is_empty() {
        DEFAULT_DAEMON_HOST
    } else {
        host_part
    };
    Some(HttpAddr {
        host: connect_host.to_string(),
        port,
        addr: format!("{bind_host}:{port}"),
    })
}

fn parse_yaml_daemon_http_addr(text: &str) -> Option<HttpAddr> {
    let mut in_daemon = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !line.starts_with(' ') && !line.starts_with('\t') {
            if let Some(rest) = trimmed.strip_prefix("daemon")
                && rest.trim_start().starts_with(':')
            {
                in_daemon = true;
                continue;
            }
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                in_daemon = false;
            }
            continue;
        }
        if !in_daemon {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("http_addr")
            && let Some(val_part) = rest.trim_start().strip_prefix(':')
        {
            let value = val_part
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            if let Some(parsed) = parse_http_addr(value) {
                return Some(parsed);
            }
        }
    }
    None
}

pub fn read_configured_http_addr() -> HttpAddr {
    if let Ok(env_val) = env::var("GORTEX_DAEMON_HTTP_ADDR")
        && let Some(parsed) = parse_http_addr(&env_val)
    {
        return parsed;
    }
    if let Some(home) = dirs::home_dir() {
        let cfg_path = home.join(".gortex").join("config.yaml");
        if let Ok(text) = std::fs::read_to_string(cfg_path)
            && let Some(parsed) = parse_yaml_daemon_http_addr(&text)
        {
            return parsed;
        }
    }
    HttpAddr {
        host: DEFAULT_DAEMON_HOST.to_string(),
        port: DEFAULT_DAEMON_PORT,
        addr: format!("{DEFAULT_DAEMON_HOST}:{DEFAULT_DAEMON_PORT}"),
    }
}

pub fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .find(|l| {
            !l.starts_with(['-', '\\', '|', '┌', '└', '├', '│', '─'])
        })
        .unwrap_or("")
        .to_string()
}

pub async fn poll_until_up(tries: usize, every_ms: u64) -> bool {
    for _ in 0..tries {
        let res = cli::run(
            &["daemon", "status", "--format", "json"],
            RunOptions {
                timeout_ms: 4_000,
                json: true,
                cwd: None,
            },
        )
        .await;
        if res.ok {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(every_ms)).await;
    }
    false
}

pub async fn daemon(action: DaemonAction) -> ActionResult {
    let http_addr = read_configured_http_addr().addr;

    match action {
        DaemonAction::Start => {
            let before = cli::run(
                &["daemon", "status", "--format", "json"],
                RunOptions {
                    timeout_ms: 4_000,
                    json: true,
                    cwd: None,
                },
            )
            .await;
            if before.ok {
                return ActionResult::ok("Daemon is already running.");
            }

            let res = cli::run(
                &["daemon", "start", "--detach", "--http-addr", &http_addr],
                RunOptions {
                    timeout_ms: 30_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Could not start the daemon.", detail);
            }

            if poll_until_up(40, 500).await {
                ActionResult::ok("Daemon started.")
            } else {
                ActionResult::fail(
                    "Daemon did not become ready in time.",
                    "Check gortex daemon logs.",
                )
            }
        }
        DaemonAction::Stop => {
            let res = cli::run(
                &["daemon", "stop"],
                RunOptions {
                    timeout_ms: 20_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Could not stop the daemon.", detail);
            }
            ActionResult::ok("Daemon stopped.")
        }
        DaemonAction::Restart => {
            let _ = cli::run(
                &["daemon", "stop"],
                RunOptions {
                    timeout_ms: 20_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;

            let res = cli::run(
                &["daemon", "start", "--detach", "--http-addr", &http_addr],
                RunOptions {
                    timeout_ms: 30_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Could not restart the daemon.", detail);
            }

            if poll_until_up(40, 500).await {
                ActionResult::ok("Daemon restarted.")
            } else {
                ActionResult::fail(
                    "Daemon did not come back up.",
                    "Check gortex daemon logs.",
                )
            }
        }
    }
}

pub async fn sync(cwd: Option<PathBuf>) -> ActionResult {
    let reconcile = cli::run(
        &["repos", "reconcile", "--format", "json"],
        RunOptions {
            timeout_ms: 30_000,
            json: true,
            cwd,
        },
    )
    .await;

    let reload = cli::run(
        &["daemon", "reload"],
        RunOptions {
            timeout_ms: 20_000,
            json: false,
            cwd: None,
        },
    )
    .await;

    if !reload.ok {
        let mut parts = Vec::new();
        if !reconcile.ok {
            let msg = reconcile.error.map(|e| e.message).unwrap_or_default();
            parts.push(format!("reconcile: {msg}"));
        }
        let reload_msg = reload.error.map(|e| e.message).unwrap_or_default();
        parts.push(format!("reload: {reload_msg}"));
        return ActionResult::fail("Sync could not reach the daemon.", parts.join(" · "));
    }

    if reconcile.ok {
        ActionResult::ok("Synced.")
    } else {
        let detail = reconcile.error.map(|e| e.message).unwrap_or_default();
        ActionResult::ok_with_detail("Synced · reconcile skipped.", detail)
    }
}

/// Sync must run from inside a tracked checkout; the CLI resolves scope from cwd.
pub fn tracked_cwd(snapshot: Option<&Snapshot>) -> Option<PathBuf> {
    snapshot?
        .repos
        .iter()
        .find(|r| !r.path.is_empty())
        .map(|r| PathBuf::from(&r.path))
}

pub async fn repo(
    action: RepoAction,
    target_path: &str,
    snapshot: Option<&Snapshot>,
) -> ActionResult {
    if target_path.is_empty() {
        return ActionResult::fail("No repository given.", "");
    }
    let tracked = snapshot
        .map(|s| s.repos.iter().any(|r| r.path == target_path))
        .unwrap_or(false);
    if !tracked {
        return ActionResult::fail("That repository is not tracked by gortex.", "");
    }

    match action {
        RepoAction::Reindex => {
            if !Path::new(target_path).exists() {
                return ActionResult::fail("That folder no longer exists.", target_path);
            }
            let res = cli::run(
                &["track", target_path, "--wait", "--wait-timeout", "120s"],
                RunOptions {
                    timeout_ms: 130_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Reindex failed.", detail);
            }
            ActionResult::ok("Repository reindexed.")
        }
        RepoAction::Untrack => {
            let res = cli::run(
                &["untrack", target_path, "--confirm"],
                RunOptions {
                    timeout_ms: 20_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Untrack failed.", detail);
            }
            ActionResult::ok("Repository untracked.")
        }
        RepoAction::Remove => {
            // `repos forget` asks the daemon through a tracked checkout (`--index`,
            // default cwd); the missing folder cannot be that checkout, so use another.
            let index = snapshot.and_then(|s| {
                s.repos
                    .iter()
                    .find(|r| r.path != target_path && !r.path.is_empty() && Path::new(&r.path).exists())
                    .map(|r| r.path.clone())
            });
            let Some(index) = index else {
                return ActionResult::fail(
                    "Remove needs another tracked repository.",
                    "Run `gortex repos forget <path> --confirm` from a tracked checkout.",
                );
            };
            let res = cli::run(
                &[
                    "repos",
                    "forget",
                    target_path,
                    "--index",
                    &index,
                    "--confirm",
                    "--format",
                    "json",
                ],
                RunOptions {
                    timeout_ms: 20_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !res.ok {
                let detail = res
                    .error
                    .map(|e| e.message)
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| first_line(&res.stderr));
                return ActionResult::fail("Remove failed.", detail);
            }
            ActionResult::ok("Repository removed.")
        }
    }
}

pub async fn set_daemon_login_item(enabled: bool) -> ActionResult {
    let subcmd = if enabled {
        "install-service"
    } else {
        "uninstall-service"
    };
    let res = cli::run(
        &["daemon", subcmd],
        RunOptions {
            timeout_ms: 30_000,
            json: false,
            cwd: None,
        },
    )
    .await;
    if !res.ok {
        let detail = res
            .error
            .map(|e| e.message)
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| first_line(&res.stderr));
        return ActionResult::fail(
            if enabled {
                "Could not install the login item."
            } else {
                "Could not remove the login item."
            },
            detail,
        );
    }
    ActionResult::ok(if enabled {
        "Daemon will start at login."
    } else {
        "Daemon login item removed."
    })
}

/// `gortex daemon service-status` prints a sentence; installed when it isn't the "not installed" one.
pub async fn service_status() -> bool {
    let res = cli::run(
        &["daemon", "service-status"],
        RunOptions {
            timeout_ms: 8_000,
            json: false,
            cwd: None,
        },
    )
    .await;
    if !res.ok {
        return false;
    }
    !res.stdout.to_lowercase().contains("not installed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_http_addr_variants() {
        assert_eq!(
            parse_http_addr("127.0.0.1:4747"),
            Some(HttpAddr {
                host: "127.0.0.1".into(),
                port: 4747,
                addr: "127.0.0.1:4747".into(),
            })
        );
        assert_eq!(
            parse_http_addr("http://0.0.0.0:9000/v1/health"),
            Some(HttpAddr {
                host: "127.0.0.1".into(),
                port: 9000,
                addr: "0.0.0.0:9000".into(),
            })
        );
        assert_eq!(
            parse_http_addr(":4747"),
            Some(HttpAddr {
                host: "127.0.0.1".into(),
                port: 4747,
                addr: "127.0.0.1:4747".into(),
            })
        );
        assert_eq!(parse_http_addr(""), None);
        assert_eq!(parse_http_addr("localhost:0"), None);
    }

    #[test]
    fn parse_yaml_config_http_addr() {
        let yaml = r#"
other:
  http_addr: 127.0.0.1:9999
daemon:
  http_addr: "127.0.0.1:4848" # custom port
"#;
        assert_eq!(
            parse_yaml_daemon_http_addr(yaml),
            Some(HttpAddr {
                host: "127.0.0.1".into(),
                port: 4848,
                addr: "127.0.0.1:4848".into(),
            })
        );
    }

    #[test]
    fn first_line_skips_box_drawing() {
        let text = "┌──────┐\n│ box  │\n  Real error message\nsecond line";
        assert_eq!(first_line(text), "Real error message");
    }
}
