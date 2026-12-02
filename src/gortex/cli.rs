use serde_json::Value;
use std::env;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::process::Command;

pub const DEFAULT_TIMEOUT_MS: u64 = 15_000;

#[derive(Debug, Default)]
struct BinaryCache {
    resolved: Option<PathBuf>,
    override_path: Option<PathBuf>,
}

static BINARY_CACHE: LazyLock<Mutex<BinaryCache>> =
    LazyLock::new(|| Mutex::new(BinaryCache::default()));

#[derive(Debug, Clone)]
pub struct CliError {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct CliResult {
    pub ok: bool,
    pub data: Option<Value>,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<CliError>,
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub timeout_ms: u64,
    pub json: bool,
    pub cwd: Option<PathBuf>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            timeout_ms: DEFAULT_TIMEOUT_MS,
            json: true,
            cwd: None,
        }
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/opt/homebrew/bin/gortex"),
        PathBuf::from("/usr/local/bin/gortex"),
    ];
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".local/bin/gortex"));
        paths.push(home.join("go/bin/gortex"));
    }
    paths
}

pub fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    unsafe { libc::access(c_path.as_ptr(), libc::X_OK) == 0 }
}

/// GUI apps on macOS do not inherit the login shell's PATH — search PATH, then usual homes.
pub fn resolve_binary() -> Option<PathBuf> {
    let mut cache = BINARY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref resolved) = cache.resolved {
        return Some(resolved.clone());
    }
    if let Some(override_path) = cache.override_path.clone()
        && is_executable(&override_path)
    {
        cache.resolved = Some(override_path.clone());
        return Some(override_path);
    }

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join("gortex");
            if is_executable(&candidate) {
                cache.resolved = Some(candidate.clone());
                return Some(candidate);
            }
        }
    }

    for candidate in candidate_paths() {
        if is_executable(&candidate) {
            cache.resolved = Some(candidate.clone());
            return Some(candidate);
        }
    }

    None
}

pub fn set_binary_path(path: Option<&str>) {
    let mut cache = BINARY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.override_path = path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    cache.resolved = None;
}

/// Pull the first JSON value out of output that may be prefixed by log lines.
pub fn extract_json(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        return Some(val);
    }
    for (idx, ch) in trimmed.char_indices() {
        if ch != '{' && ch != '[' {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(&trimmed[idx..]) {
            return Some(val);
        }
    }
    None
}

pub fn classify_error(is_not_found: bool, stderr: &str, message: &str) -> &'static str {
    let text = format!("{stderr} {message}").to_lowercase();
    if text.contains("daemon")
        && (text.contains("not running")
            || text.contains("unavailable")
            || text.contains("connect"))
    {
        return "daemon-down";
    }
    if is_not_found || text.contains("no such file or directory") {
        return "missing-binary";
    }
    if text.contains("killed") || text.contains("timed out") {
        return "timeout";
    }
    "failed"
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

pub async fn run(args: &[&str], opts: RunOptions) -> CliResult {
    let Some(bin) = resolve_binary() else {
        return CliResult {
            ok: false,
            data: None,
            stdout: String::new(),
            stderr: String::new(),
            error: Some(CliError {
                kind: "missing-binary".to_string(),
                message: "gortex was not found on this machine.".to_string(),
            }),
        };
    };

    let cwd = opts
        .cwd
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"));

    let mut cmd = Command::new(&bin);
    cmd.args(args)
        .current_dir(&cwd)
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .env("CI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            let is_not_found = err.kind() == std::io::ErrorKind::NotFound;
            let msg = err.to_string();
            let kind = classify_error(is_not_found, "", &msg);
            return CliResult {
                ok: false,
                data: None,
                stdout: String::new(),
                stderr: String::new(),
                error: Some(CliError {
                    kind: kind.to_string(),
                    message: truncate_chars(msg.trim(), 400),
                }),
            };
        }
    };

    let output = match tokio::time::timeout(
        Duration::from_millis(opts.timeout_ms),
        child.wait_with_output(),
    )
    .await
    {
        Ok(Ok(out)) => out,
        Ok(Err(err)) => {
            let is_not_found = err.kind() == std::io::ErrorKind::NotFound;
            let msg = err.to_string();
            let kind = classify_error(is_not_found, "", &msg);
            return CliResult {
                ok: false,
                data: None,
                stdout: String::new(),
                stderr: String::new(),
                error: Some(CliError {
                    kind: kind.to_string(),
                    message: truncate_chars(msg.trim(), 400),
                }),
            };
        }
        Err(_) => {
            return CliResult {
                ok: false,
                data: None,
                stdout: String::new(),
                stderr: String::new(),
                error: Some(CliError {
                    kind: "timeout".to_string(),
                    message: format!("Command timed out after {}ms.", opts.timeout_ms),
                }),
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    if !output.status.success() {
        if opts.json
            && let Some(parsed) = extract_json(&stdout)
        {
            return CliResult {
                ok: true,
                data: Some(parsed),
                stdout,
                stderr,
                error: None,
            };
        }
        let status_msg = output
            .status
            .code()
            .map(|c| format!("Command exited with status {c}"))
            .unwrap_or_else(|| "Command terminated by signal".to_string());
        let kind = classify_error(false, &stderr, &status_msg);
        let raw_msg = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            &status_msg
        };
        return CliResult {
            ok: false,
            data: None,
            stdout,
            stderr: stderr.clone(),
            error: Some(CliError {
                kind: kind.to_string(),
                message: truncate_chars(raw_msg, 400),
            }),
        };
    }

    if !opts.json {
        return CliResult {
            ok: true,
            data: Some(Value::String(stdout.clone())),
            stdout,
            stderr,
            error: None,
        };
    }

    match extract_json(&stdout) {
        Some(parsed) => CliResult {
            ok: true,
            data: Some(parsed),
            stdout,
            stderr,
            error: None,
        },
        None => CliResult {
            ok: false,
            data: None,
            stdout,
            stderr,
            error: Some(CliError {
                kind: "parse".to_string(),
                message: "gortex returned output that was not JSON.".to_string(),
            }),
        },
    }
}

pub async fn version() -> Option<String> {
    let res = run(
        &["version", "--short"],
        RunOptions {
            json: false,
            ..Default::default()
        },
    )
    .await;
    if res.ok {
        Some(res.stdout.trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_handles_plain_and_prefixed_logs() {
        let plain = r#"{"version":"v0.64.12","pid":42}"#;
        let parsed = extract_json(plain).unwrap();
        assert_eq!(parsed["pid"], 42);

        let prefixed = "[gortex] warning: could not refresh agent files\n{\"ok\":true}";
        let parsed = extract_json(prefixed).unwrap();
        assert_eq!(parsed["ok"], true);

        let array = "log line\n[{\"name\":\"repo-a\"}]";
        let parsed = extract_json(array).unwrap();
        assert_eq!(parsed[0]["name"], "repo-a");

        assert!(extract_json("not json at all").is_none());
        assert!(extract_json("   ").is_none());
    }

    #[test]
    fn classify_error_matches_expected_kinds() {
        assert_eq!(
            classify_error(false, "error: daemon is not running", ""),
            "daemon-down"
        );
        assert_eq!(
            classify_error(false, "cannot connect to daemon", ""),
            "daemon-down"
        );
        assert_eq!(classify_error(true, "", "spawn failed"), "missing-binary");
        assert_eq!(classify_error(false, "timed out", ""), "timeout");
        assert_eq!(classify_error(false, "other error", ""), "failed");
    }
}
