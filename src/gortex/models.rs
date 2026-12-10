use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Parsed host/port pair for the gortex daemon HTTP listener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpAddr {
    pub host: String,
    pub port: u16,
    pub addr: String,
}

/// Unified result returned by user-initiated actions so the UI shows a single toast.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub restarted: bool,
    #[serde(default)]
    pub running: bool,
}

impl ActionResult {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            ..Default::default()
        }
    }

    pub fn ok_with_detail(message: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            detail: detail.into(),
            ..Default::default()
        }
    }

    pub fn fail(message: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
            detail: detail.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotError {
    pub source: String,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonInfo {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub pid: u64,
    #[serde(default)]
    pub uptime_sec: u64,
    #[serde(default)]
    pub sessions: u64,
    #[serde(default)]
    pub memory_bytes: u64,
    #[serde(default = "default_true")]
    pub ready: bool,
    #[serde(default)]
    pub warmup_sec: f64,
    #[serde(default)]
    pub search_docs: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSavings {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub calls: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageSavings {
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub calls: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientSavings {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub calls: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSavings {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub cost: f64,
}

/// Tokens saved under one model and their value at that model's price.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCost {
    /// Normalized model id (provider prefix dropped).
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub usd: f64,
    #[serde(default)]
    pub per_million: f64,
    /// Where the price came from: `override`, `gortex`, `free`, `estimate` or `unpriced`.
    #[serde(default)]
    pub price_source: String,
    /// No model was recorded for these calls; they are priced at the fallback model.
    #[serde(default)]
    pub fallback: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavingsBucket {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub returned: f64,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub pct: f64,
    #[serde(default)]
    pub cost: BTreeMap<String, f64>,
    #[serde(default)]
    pub per_tool: Vec<ToolSavings>,
    /// Value of the saved tokens summed over each call's own model. Only set when
    /// `models` is non-empty (the ledger could be read).
    #[serde(default)]
    pub usd: f64,
    /// Per-model split of this bucket, largest first.
    #[serde(default)]
    pub models: Vec<ModelCost>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavingsBuckets {
    #[serde(default)]
    pub today: SavingsBucket,
    #[serde(default)]
    pub week: SavingsBucket,
    #[serde(default)]
    pub all: SavingsBucket,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavingsInfo {
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub returned: f64,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub ledger_path: String,
    #[serde(default)]
    pub buckets: SavingsBuckets,
    #[serde(default)]
    pub price: BTreeMap<String, f64>,
    #[serde(default)]
    pub per_tool: Vec<ToolSavings>,
    #[serde(default)]
    pub per_language: Vec<LanguageSavings>,
    #[serde(default)]
    pub per_client: Vec<ClientSavings>,
    #[serde(default)]
    pub per_model: Vec<ModelSavings>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRow {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub nodes: u64,
    #[serde(default)]
    pub edges: u64,
    #[serde(default)]
    pub memory_bytes: u64,
    #[serde(default)]
    pub last_indexed_at: Option<String>,
    #[serde(default = "default_true")]
    pub indexed: bool,
    #[serde(default)]
    pub stale: bool,
    /// The checkout folder no longer exists (moved, renamed or deleted).
    #[serde(default)]
    pub missing: bool,
    #[serde(default)]
    pub saved: f64,
    #[serde(default)]
    pub returned: f64,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub pct_saved: f64,
    #[serde(default)]
    pub cost: f64,
    /// All-time per-model split for this repo, largest first. Empty when the
    /// ledger could not be read; `cost` is then priced at the fallback model.
    #[serde(default)]
    pub models: Vec<ModelCost>,
    #[serde(default)]
    pub has_ledger: bool,
    #[serde(default)]
    pub orphaned: bool,
    #[serde(default)]
    pub share: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(default)]
    pub fetched_at: u64,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub daemon: Option<DaemonInfo>,
    #[serde(default)]
    pub savings: Option<SavingsInfo>,
    #[serde(default)]
    pub repos: Vec<RepoRow>,
    #[serde(default)]
    pub errors: Vec<SnapshotError>,
    #[serde(default)]
    pub stderr: Vec<String>,
}

impl Snapshot {
    pub fn has_missing_binary_error(&self) -> bool {
        self.errors.iter().any(|e| e.kind == "missing-binary")
    }

    pub fn has_daemon_error(&self) -> bool {
        self.errors.iter().any(|e| e.source == "daemon")
    }
}
