use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub const REFRESH_OPTIONS: [u64; 3] = [5_000, 15_000, 60_000];
pub const DASHBOARD_IDLE_OPTIONS: [u64; 5] = [60_000, 300_000, 900_000, 1_800_000, 0];

pub const DEFAULT_REFRESH_MS: u64 = 5_000;
pub const DEFAULT_COST_MODEL: &str = "claude-opus-5";
pub const DEFAULT_DASHBOARD_IDLE_MS: u64 = 300_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_refresh_ms")]
    pub refresh_ms: u64,
    #[serde(default = "default_cost_model")]
    pub cost_model: String,
    #[serde(default = "default_true")]
    pub warn_stale: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default)]
    pub binary_path: String,
    #[serde(default = "default_dashboard_idle_ms")]
    pub dashboard_idle_ms: u64,
}

fn default_refresh_ms() -> u64 {
    DEFAULT_REFRESH_MS
}

fn default_cost_model() -> String {
    DEFAULT_COST_MODEL.to_string()
}

fn default_true() -> bool {
    true
}

fn default_dashboard_idle_ms() -> u64 {
    DEFAULT_DASHBOARD_IDLE_MS
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_ms: DEFAULT_REFRESH_MS,
            cost_model: DEFAULT_COST_MODEL.to_string(),
            warn_stale: true,
            launch_at_login: false,
            binary_path: String::new(),
            dashboard_idle_ms: DEFAULT_DASHBOARD_IDLE_MS,
        }
    }
}

impl Settings {
    pub fn normalize(mut self) -> Self {
        if !REFRESH_OPTIONS.contains(&self.refresh_ms) {
            self.refresh_ms = DEFAULT_REFRESH_MS;
        }
        if !DASHBOARD_IDLE_OPTIONS.contains(&self.dashboard_idle_ms) {
            self.dashboard_idle_ms = DEFAULT_DASHBOARD_IDLE_MS;
        }
        if !is_valid_model_id(&self.cost_model) {
            self.cost_model = DEFAULT_COST_MODEL.to_string();
        }
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct SettingsPatch {
    pub refresh_ms: Option<u64>,
    pub cost_model: Option<String>,
    pub warn_stale: Option<bool>,
    pub launch_at_login: Option<bool>,
    pub binary_path: Option<String>,
    pub dashboard_idle_ms: Option<u64>,
}

static SETTINGS_CACHE: LazyLock<Mutex<Option<Settings>>> = LazyLock::new(|| Mutex::new(None));

pub fn is_valid_model_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Uses the same macOS Application Support directory Electron used (`~/Library/Application Support/gortex-bar`).
pub fn app_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("gortex-bar")
}

pub fn settings_file() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn read_from(path: &Path) -> Settings {
    let parsed = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
        .unwrap_or_default();
    parsed.normalize()
}

pub fn write_to(path: &Path, settings: &Settings) {
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(settings)
        && fs::write(&tmp, json).is_ok()
    {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn read() -> Settings {
    let mut guard = SETTINGS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref cached) = *guard {
        return cached.clone();
    }
    let loaded = read_from(&settings_file());
    *guard = Some(loaded.clone());
    loaded
}

pub fn apply_patch(current: &Settings, patch: &SettingsPatch) -> Settings {
    let mut next = current.clone();
    if let Some(ms) = patch.refresh_ms
        && REFRESH_OPTIONS.contains(&ms)
    {
        next.refresh_ms = ms;
    }
    if let Some(ms) = patch.dashboard_idle_ms
        && DASHBOARD_IDLE_OPTIONS.contains(&ms)
    {
        next.dashboard_idle_ms = ms;
    }
    if let Some(ref model) = patch.cost_model
        && is_valid_model_id(model)
    {
        next.cost_model = model.clone();
    }
    if let Some(warn) = patch.warn_stale {
        next.warn_stale = warn;
    }
    if let Some(launch) = patch.launch_at_login {
        next.launch_at_login = launch;
    }
    if let Some(ref bin) = patch.binary_path {
        next.binary_path = bin.clone();
    }
    next.normalize()
}

pub fn update(patch: SettingsPatch) -> Settings {
    let next = {
        let mut guard = SETTINGS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let current = guard
            .clone()
            .unwrap_or_else(|| read_from(&settings_file()));
        let next = apply_patch(&current, &patch);
        *guard = Some(next.clone());
        next
    };

    if let Some(enabled) = patch.launch_at_login {
        apply_launch_at_login(enabled);
    }

    write_to(&settings_file(), &next);
    next
}

#[cfg(target_os = "macos")]
fn launch_agent_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join("Library")
            .join("LaunchAgents")
            .join("dev.gortex.bar.plist")
    })
}

/// Manages a standard macOS LaunchAgent (`~/Library/LaunchAgents/dev.gortex.bar.plist`)
/// so login-item startup works reliably for both unsigned `.app` bundles and local binaries.
pub fn apply_launch_at_login(enabled: bool) {
    #[cfg(target_os = "macos")]
    {
        let Some(plist_path) = launch_agent_path() else {
            return;
        };
        if !enabled {
            let _ = fs::remove_file(&plist_path);
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if let Some(parent) = plist_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let exe_str = exe.to_string_lossy();
        let escaped_exe = exe_str
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>dev.gortex.bar</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped_exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
</dict>
</plist>
"#
        );
        let _ = fs::write(&plist_path, plist);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = enabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_normalize_clamps_invalid_values() {
        let bad = Settings {
            refresh_ms: 999,
            cost_model: "bad model!".into(),
            warn_stale: false,
            launch_at_login: true,
            binary_path: String::new(),
            dashboard_idle_ms: 42,
        };
        let norm = bad.normalize();
        assert_eq!(norm.refresh_ms, DEFAULT_REFRESH_MS);
        assert_eq!(norm.cost_model, DEFAULT_COST_MODEL);
        assert_eq!(norm.dashboard_idle_ms, DEFAULT_DASHBOARD_IDLE_MS);
        assert!(!norm.warn_stale);
        assert!(norm.launch_at_login);
    }

    #[test]
    fn settings_roundtrip_on_disk() {
        let dir = std::env::temp_dir().join(format!("gortex-bar-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);

        let initial = Settings {
            refresh_ms: 15_000,
            cost_model: "gpt-4.1".into(),
            warn_stale: false,
            launch_at_login: false,
            binary_path: "/opt/homebrew/bin/gortex".into(),
            dashboard_idle_ms: 0,
        };
        write_to(&path, &initial);
        let loaded = read_from(&path);
        assert_eq!(loaded, initial);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn patch_validates_fields() {
        let base = Settings::default();
        let next = apply_patch(
            &base,
            &SettingsPatch {
                refresh_ms: Some(60_000),
                cost_model: Some("claude-sonnet-4".into()),
                warn_stale: Some(false),
                dashboard_idle_ms: Some(900_000),
                ..Default::default()
            },
        );
        assert_eq!(next.refresh_ms, 60_000);
        assert_eq!(next.cost_model, "claude-sonnet-4");
        assert!(!next.warn_stale);
        assert_eq!(next.dashboard_idle_ms, 900_000);

        let unchanged = apply_patch(
            &next,
            &SettingsPatch {
                refresh_ms: Some(1234),
                cost_model: Some("invalid/model".into()),
                dashboard_idle_ms: Some(1234),
                ..Default::default()
            },
        );
        assert_eq!(unchanged, next);
    }
}
