use crate::gortex::models::Snapshot;
use crate::settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// Holds the last good snapshot so the popover can paint instantly and keep
/// showing something sensible while the daemon is down.
#[derive(Default)]
struct CacheState {
    current: Option<Snapshot>,
    loaded: bool,
}

static SNAPSHOT_CACHE: LazyLock<Mutex<CacheState>> =
    LazyLock::new(|| Mutex::new(CacheState::default()));

pub fn snapshot_file() -> PathBuf {
    settings::app_data_dir().join("snapshot.json")
}

pub fn load_from(path: &Path) -> Option<Snapshot> {
    let raw = fs::read_to_string(path).ok()?;
    let parsed: Snapshot = serde_json::from_str(&raw).ok()?;
    if parsed.fetched_at > 0 {
        Some(parsed)
    } else {
        None
    }
}

pub fn save_to(path: &Path, snapshot: &Snapshot) {
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string(snapshot)
        && fs::write(&tmp, json).is_ok()
    {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn get() -> Option<Snapshot> {
    let mut guard = SNAPSHOT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.loaded {
        guard.loaded = true;
        guard.current = load_from(&snapshot_file());
    }
    guard.current.clone()
}

pub fn set(snapshot: Snapshot) -> Snapshot {
    {
        let mut guard = SNAPSHOT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        guard.loaded = true;
        guard.current = Some(snapshot.clone());
    }
    save_to(&snapshot_file(), &snapshot);
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!("gortex-bar-state-{}", std::process::id()));
        let path = dir.join("snapshot.json");
        let _ = fs::remove_dir_all(&dir);

        let snap = Snapshot {
            fetched_at: 1_700_000_000_000,
            model: "claude-opus-5".into(),
            reason: "startup".into(),
            ..Default::default()
        };
        save_to(&path, &snap);
        let loaded = load_from(&path).expect("should load snapshot");
        assert_eq!(loaded.fetched_at, snap.fetched_at);
        assert_eq!(loaded.model, "claude-opus-5");

        let _ = fs::remove_dir_all(&dir);
    }
}
