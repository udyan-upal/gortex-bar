use crate::gortex::cli::{self, CliResult, RunOptions};
use crate::gortex::ledger::{self, RangeStarts, UsageRow};
use crate::gortex::models::{
    ClientSavings, DaemonInfo, LanguageSavings, ModelCost, ModelSavings, RepoRow, SavingsBucket,
    SavingsBuckets, SavingsInfo, Snapshot, SnapshotError, ToolSavings,
};
use crate::pricing::{self, PriceSource};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_MODEL: &str = "claude-opus-5";

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn num_f64(val: Option<&Value>) -> f64 {
    match val {
        Some(Value::Number(n)) => n.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0),
        _ => 0.0,
    }
}

fn num_u64(val: Option<&Value>) -> u64 {
    let v = num_f64(val);
    if v <= 0.0 { 0 } else { v.round() as u64 }
}

fn str_val(val: Option<&Value>) -> String {
    val.and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn price_table(bucket: Option<&Value>) -> BTreeMap<String, f64> {
    let mut table = BTreeMap::new();
    let Some(bucket) = bucket else {
        return table;
    };
    let tokens_saved = num_f64(bucket.get("tokens_saved"));
    if tokens_saved == 0.0 {
        return table;
    }
    let Some(costs) = bucket.get("cost_avoided_usd").and_then(Value::as_object) else {
        return table;
    };
    for (model, usd_val) in costs {
        let usd = num_f64(Some(usd_val));
        if usd == 0.0 {
            continue;
        }
        table.insert(model.clone(), (usd / tokens_saved) * 1e6);
    }
    table
}

/// Legacy-mirror names appear in per_model (e.g. `claude-opus-5-5`) but not in pricing.
pub fn price_for(price: &BTreeMap<String, f64>, model: &str) -> f64 {
    if let Some(&v) = price.get(model) {
        return v;
    }
    let mut base = model;
    while let Some(stripped) = base.strip_suffix("-5") {
        base = stripped;
    }
    if let Some(&v) = price.get(base) {
        return v;
    }
    0.0
}

fn to_bucket(raw: Option<&Value>) -> SavingsBucket {
    let Some(raw) = raw else {
        return SavingsBucket::default();
    };
    let saved = num_f64(raw.get("tokens_saved"));
    let returned = num_f64(raw.get("tokens_returned"));
    let total = saved + returned;

    let mut cost = BTreeMap::new();
    if let Some(map) = raw.get("cost_avoided_usd").and_then(Value::as_object) {
        for (k, v) in map {
            cost.insert(k.clone(), num_f64(Some(v)));
        }
    }

    let mut per_tool: Vec<ToolSavings> = raw
        .get("per_tool")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|t| ToolSavings {
                    name: str_val(t.get("tool")),
                    saved: num_f64(t.get("tokens_saved")),
                    calls: num_u64(t.get("calls_counted")),
                })
                .collect()
        })
        .unwrap_or_default();

    per_tool.sort_by(|a, b| b.saved.partial_cmp(&a.saved).unwrap_or(Ordering::Equal));

    SavingsBucket {
        label: raw.get("label").and_then(Value::as_str).map(String::from),
        saved,
        returned,
        calls: num_u64(raw.get("calls_counted")),
        pct: if total > 0.0 {
            (saved / total) * 100.0
        } else {
            0.0
        },
        cost,
        per_tool,
        usd: 0.0,
        models: Vec::new(),
    }
}

fn find_bucket<'a>(buckets: &'a [Value], pattern: &str, fallback_idx: usize) -> Option<&'a Value> {
    let found = buckets.iter().find(|b| {
        let label = b
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        match pattern {
            "today" => label.contains("today"),
            "week" => label.contains('7') || label.contains("week"),
            _ => false,
        }
    });
    found.or_else(|| buckets.get(fallback_idx))
}

/// Assemble a `Snapshot` from raw JSON responses of `daemon status`, `repos`, and `savings`.
pub fn build_snapshot(
    model: &str,
    status_res: &CliResult,
    repos_res: &CliResult,
    savings_res: &CliResult,
) -> Snapshot {
    let mut errors = Vec::new();
    let mut record_err = |source: &str, res: &CliResult| {
        if !res.ok {
            let (kind, message) = match &res.error {
                Some(e) => (e.kind.clone(), e.message.clone()),
                None => ("failed".to_string(), String::new()),
            };
            errors.push(SnapshotError {
                source: source.to_string(),
                kind,
                message,
            });
        }
    };
    record_err("daemon", status_res);
    record_err("repos", repos_res);
    record_err("savings", savings_res);

    let status = if status_res.ok {
        status_res.data.as_ref()
    } else {
        None
    };
    let repos = if repos_res.ok {
        repos_res
            .data
            .as_ref()
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    } else {
        &[]
    };
    let savings = if savings_res.ok {
        savings_res.data.as_ref()
    } else {
        None
    };

    let tracked_repos = status
        .and_then(|s| s.get("tracked_repos"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut index_by_path: HashMap<&str, &Value> = HashMap::new();
    let mut index_by_prefix: HashMap<&str, &Value> = HashMap::new();
    for repo in tracked_repos {
        if let Some(p) = repo.get("path").and_then(Value::as_str) {
            index_by_path.insert(p, repo);
        }
        if let Some(prefix) = repo.get("prefix").and_then(Value::as_str) {
            index_by_prefix.insert(prefix, repo);
        }
    }

    let per_repo = savings
        .and_then(|s| s.get("per_repo"))
        .and_then(Value::as_object);

    let buckets_raw = savings
        .and_then(|s| s.get("buckets"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let buckets = SavingsBuckets {
        today: to_bucket(find_bucket(buckets_raw, "today", 0)),
        week: to_bucket(find_bucket(buckets_raw, "week", 1)),
        all: to_bucket(buckets_raw.last()),
    };

    let price_source = buckets_raw
        .get(1)
        .filter(|b| num_f64(b.get("tokens_saved")) > 0.0)
        .or_else(|| buckets_raw.last());
    let price = price_table(price_source);

    let mut repo_rows = Vec::new();
    let mut roster_paths = HashSet::new();

    for entry in repos {
        let path = str_val(entry.get("path"));
        let name = str_val(entry.get("name"));
        roster_paths.insert(path.clone());

        let indexed = index_by_path
            .get(path.as_str())
            .copied()
            .or_else(|| index_by_prefix.get(name.as_str()).copied());

        let indexed_prefix = indexed.and_then(|i| i.get("prefix")).and_then(Value::as_str);
        let ledger = per_repo.and_then(|m| {
            m.get(name.as_str())
                .or_else(|| indexed_prefix.and_then(|p| m.get(p)))
        });

        let saved = num_f64(ledger.and_then(|l| l.get("tokens_saved")));
        let returned = num_f64(ledger.and_then(|l| l.get("tokens_returned")));
        let total = saved + returned;
        let workspace = indexed
            .and_then(|i| i.get("workspace"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| name.clone());

        let missing = !path.is_empty() && !std::path::Path::new(&path).exists();
        repo_rows.push(RepoRow {
            name,
            path,
            branch: str_val(entry.get("branch")),
            workspace,
            files: num_u64(indexed.and_then(|i| i.get("files"))),
            nodes: num_u64(indexed.and_then(|i| i.get("nodes"))),
            edges: num_u64(indexed.and_then(|i| i.get("edges"))),
            memory_bytes: num_u64(
                indexed
                    .and_then(|i| i.get("memory"))
                    .and_then(|m| m.get("total_bytes")),
            ),
            last_indexed_at: entry
                .get("last_indexed")
                .and_then(Value::as_str)
                .map(String::from),
            indexed: entry.get("indexed").and_then(Value::as_bool) != Some(false),
            stale: entry.get("stale").and_then(Value::as_bool).unwrap_or(false),
            missing,
            saved,
            returned,
            calls: num_u64(ledger.and_then(|l| l.get("calls_counted"))),
            pct_saved: if total > 0.0 {
                (saved / total) * 100.0
            } else {
                0.0
            },
            cost: (saved / 1e6) * price_for(&price, model),
            models: Vec::new(),
            has_ledger: ledger.is_some(),
            orphaned: false,
            share: 0.0,
        });
    }

    // A repo the daemon reports but the roster does not (config drift) still deserves a row.
    for tracked in tracked_repos {
        let path = str_val(tracked.get("path"));
        if roster_paths.contains(&path) {
            continue;
        }
        let prefix = str_val(tracked.get("prefix"));
        let ledger = per_repo.and_then(|m| m.get(prefix.as_str()));
        let saved = num_f64(ledger.and_then(|l| l.get("tokens_saved")));
        let returned = num_f64(ledger.and_then(|l| l.get("tokens_returned")));
        let total = saved + returned;
        let workspace = tracked
            .get("workspace")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| prefix.clone());

        let missing = !path.is_empty() && !std::path::Path::new(&path).exists();
        repo_rows.push(RepoRow {
            name: prefix,
            path,
            branch: String::new(),
            workspace,
            files: num_u64(tracked.get("files")),
            nodes: num_u64(tracked.get("nodes")),
            edges: num_u64(tracked.get("edges")),
            memory_bytes: num_u64(tracked.get("memory").and_then(|m| m.get("total_bytes"))),
            last_indexed_at: None,
            indexed: true,
            stale: false,
            missing,
            saved,
            returned,
            calls: num_u64(ledger.and_then(|l| l.get("calls_counted"))),
            pct_saved: if total > 0.0 {
                (saved / total) * 100.0
            } else {
                0.0
            },
            cost: (saved / 1e6) * price_for(&price, model),
            models: Vec::new(),
            has_ledger: ledger.is_some(),
            orphaned: true,
            share: 0.0,
        });
    }

    repo_rows.sort_by(|a, b| {
        b.saved
            .partial_cmp(&a.saved)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });

    let max_saved = repo_rows.iter().map(|r| r.saved).fold(0.0_f64, f64::max);
    for row in &mut repo_rows {
        row.share = if max_saved > 0.0 {
            row.saved / max_saved
        } else {
            0.0
        };
    }

    let mut language_rows: Vec<LanguageSavings> = savings
        .and_then(|s| s.get("per_language"))
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(lang, v)| {
                    let saved = num_f64(v.get("tokens_saved"));
                    if saved > 0.0 {
                        Some(LanguageSavings {
                            lang: lang.clone(),
                            saved,
                            calls: num_u64(v.get("calls_counted")),
                        })
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    language_rows.sort_by(|a, b| b.saved.partial_cmp(&a.saved).unwrap_or(Ordering::Equal));

    let daemon_info = status.map(|s| DaemonInfo {
        version: str_val(s.get("version")),
        pid: num_u64(s.get("pid")),
        uptime_sec: num_u64(s.get("uptime_seconds")),
        sessions: num_u64(s.get("sessions")),
        memory_bytes: num_u64(s.get("memory_bytes")),
        ready: s.get("ready").and_then(Value::as_bool) != Some(false),
        warmup_sec: num_f64(s.get("warmup_seconds")),
        search_docs: num_u64(s.get("search_backend").and_then(|sb| sb.get("doc_count"))),
    });

    let savings_info = savings.map(|s| {
        let mut per_client: Vec<ClientSavings> = s
            .get("per_client")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|c| ClientSavings {
                        name: str_val(c.get("client")),
                        saved: num_f64(c.get("tokens_saved")),
                        calls: num_u64(c.get("calls_counted")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        per_client.sort_by(|a, b| b.saved.partial_cmp(&a.saved).unwrap_or(Ordering::Equal));

        let mut per_model: Vec<ModelSavings> = s
            .get("per_model")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|m| ModelSavings {
                        name: str_val(m.get("model")),
                        saved: num_f64(m.get("tokens_saved")),
                        cost: num_f64(m.get("cost_avoided_usd")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        per_model.sort_by(|a, b| b.saved.partial_cmp(&a.saved).unwrap_or(Ordering::Equal));

        let per_tool = buckets.week.per_tool.clone();

        SavingsInfo {
            saved: num_f64(s.get("tokens_saved")),
            returned: num_f64(s.get("tokens_returned")),
            calls: num_u64(s.get("calls_counted")),
            since: s
                .get("first_seen")
                .and_then(Value::as_str)
                .map(String::from),
            ledger_path: str_val(s.get("path")),
            buckets,
            price,
            per_tool,
            per_language: language_rows,
            per_client,
            per_model,
        }
    });

    let stderr: Vec<String> = [&status_res.stderr, &repos_res.stderr, &savings_res.stderr]
        .into_iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect();

    Snapshot {
        fetched_at: now_millis(),
        latency_ms: 0,
        reason: String::new(),
        model: model.to_string(),
        daemon: daemon_info,
        savings: savings_info,
        repos: repo_rows,
        errors,
        stderr,
    }
}

pub async fn fetch_snapshot(model: &str) -> Snapshot {
    let model = if model.is_empty() {
        DEFAULT_MODEL
    } else {
        model
    };

    let (status_res, repos_res, savings_res) = tokio::join!(
        cli::run(
            &["daemon", "status", "--format", "json"],
            RunOptions {
                timeout_ms: 6_000,
                json: true,
                cwd: None,
            },
        ),
        cli::run(
            &["repos", "--json"],
            RunOptions {
                timeout_ms: 8_000,
                json: true,
                cwd: None,
            },
        ),
        cli::run(
            &["savings", "--json"],
            RunOptions {
                timeout_ms: 8_000,
                json: true,
                cwd: None,
            },
        ),
    );

    let mut snapshot = build_snapshot(model, &status_res, &repos_res, &savings_res);
    if snapshot.savings.is_some()
        && let Some(usage) = ledger::fetch_usage(RangeStarts::now()).await
    {
        apply_usage(&mut snapshot, &usage, model, &pricing::read_overrides());
    }
    snapshot
}

fn source_label(source: &PriceSource) -> &'static str {
    match source {
        PriceSource::Override => "override",
        PriceSource::Gortex(_) => "gortex",
        PriceSource::Free => "free",
        PriceSource::BuiltIn => "estimate",
        PriceSource::Unpriced => "unpriced",
    }
}

#[derive(Default)]
struct CostAcc {
    by_model: BTreeMap<(String, bool), (f64, f64)>,
}

impl CostAcc {
    fn add(&mut self, key: &(String, bool), saved: f64, usd: f64) {
        if saved <= 0.0 {
            return;
        }
        let entry = self.by_model.entry(key.clone()).or_insert((0.0, 0.0));
        entry.0 += saved;
        entry.1 += usd;
    }

    fn finish(self, prices: &HashMap<(String, bool), (f64, String)>) -> (f64, Vec<ModelCost>) {
        let mut models: Vec<ModelCost> = self
            .by_model
            .into_iter()
            .map(|((model, fallback), (saved, usd))| {
                let (per_million, source) = prices
                    .get(&(model.clone(), fallback))
                    .cloned()
                    .unwrap_or_default();
                ModelCost {
                    model,
                    saved,
                    usd,
                    per_million,
                    price_source: source,
                    fallback,
                }
            })
            .collect();
        models.sort_by(|a, b| {
            b.saved
                .partial_cmp(&a.saved)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.model.cmp(&b.model))
        });
        let usd = models.iter().map(|m| m.usd).sum();
        (usd, models)
    }
}

/// Prices every ledger group at its own model and fills in per-bucket and per-repo
/// costs. Calls with no known model are priced at `fallback_model`.
pub fn apply_usage(
    snapshot: &mut Snapshot,
    usage: &[UsageRow],
    fallback_model: &str,
    overrides: &BTreeMap<String, f64>,
) {
    let Some(savings) = snapshot.savings.as_mut() else {
        return;
    };

    let mut prices: HashMap<(String, bool), (f64, String)> = HashMap::new();
    let mut today = CostAcc::default();
    let mut week = CostAcc::default();
    let mut all = CostAcc::default();
    let mut per_repo: HashMap<&str, CostAcc> = HashMap::new();

    for row in usage {
        let fallback = row.model.trim().is_empty();
        let raw = if fallback { fallback_model } else { row.model.as_str() };
        let price = pricing::resolve(raw, &savings.price, overrides);
        let key = (pricing::normalize_model(raw), fallback);
        prices
            .entry(key.clone())
            .or_insert_with(|| (price.per_million, source_label(&price.source).to_string()));

        today.add(&key, row.saved_today, price.usd_for(row.saved_today));
        week.add(&key, row.saved_week, price.usd_for(row.saved_week));
        all.add(&key, row.saved_all, price.usd_for(row.saved_all));
        per_repo
            .entry(row.repo.as_str())
            .or_default()
            .add(&key, row.saved_all, price.usd_for(row.saved_all));
    }

    (savings.buckets.today.usd, savings.buckets.today.models) = today.finish(&prices);
    (savings.buckets.week.usd, savings.buckets.week.models) = week.finish(&prices);
    (savings.buckets.all.usd, savings.buckets.all.models) = all.finish(&prices);

    for repo in &mut snapshot.repos {
        let (usd, models) = per_repo
            .remove(repo.name.as_str())
            .map(|acc| acc.finish(&prices))
            .unwrap_or_default();
        repo.cost = usd;
        repo.models = models;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok_res(val: Value) -> CliResult {
        CliResult {
            ok: true,
            data: Some(val),
            stdout: String::new(),
            stderr: String::new(),
            error: None,
        }
    }

    #[test]
    fn apply_usage_prices_each_model_and_repo() {
        let mut snap = Snapshot {
            savings: Some(SavingsInfo {
                price: BTreeMap::from([("claude-opus-5".to_string(), 5.0)]),
                ..Default::default()
            }),
            repos: vec![
                RepoRow {
                    name: "readr".into(),
                    ..Default::default()
                },
                RepoRow {
                    name: "idle".into(),
                    cost: 9.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let usage = vec![
            ledger::UsageRow {
                repo: "readr".into(),
                client: "opencode".into(),
                model: "opencode-go/deepseek-v4.1-flash".into(),
                saved_all: 2_000_000.0,
                saved_week: 1_000_000.0,
                saved_today: 0.0,
            },
            ledger::UsageRow {
                repo: "readr".into(),
                client: "claude-code".into(),
                model: "claude-opus-5-5".into(),
                saved_all: 1_000_000.0,
                saved_week: 0.0,
                saved_today: 0.0,
            },
            ledger::UsageRow {
                repo: "readr".into(),
                client: "other".into(),
                model: String::new(),
                saved_all: 1_000_000.0,
                saved_week: 0.0,
                saved_today: 0.0,
            },
        ];
        apply_usage(&mut snap, &usage, "claude-opus-5", &BTreeMap::new());

        let s = snap.savings.as_ref().unwrap();
        // 2M × $0.28 (estimate) + 1M × $5 (gortex) + 1M × $5 (fallback).
        assert!((s.buckets.all.usd - 10.56).abs() < 1e-9);
        assert_eq!(s.buckets.all.models.len(), 3);
        assert_eq!(s.buckets.all.models[0].model, "deepseek-v4.1-flash");
        assert_eq!(s.buckets.all.models[0].price_source, "estimate");
        assert!(s.buckets.all.models.iter().any(|m| m.fallback));
        assert!((s.buckets.week.usd - 0.28).abs() < 1e-9);
        assert!(s.buckets.today.models.is_empty());

        assert!((snap.repos[0].cost - 10.56).abs() < 1e-9);
        assert_eq!(snap.repos[1].cost, 0.0);
        assert!(snap.repos[1].models.is_empty());
    }

    #[test]
    fn price_for_handles_legacy_suffix() {
        let mut price = BTreeMap::new();
        price.insert("claude-opus".to_string(), 15.0);
        price.insert("claude-opus-5".to_string(), 5.0);

        assert_eq!(price_for(&price, "claude-opus-5"), 5.0);
        assert_eq!(price_for(&price, "claude-opus-5-5"), 15.0);
        assert_eq!(price_for(&price, "unknown"), 0.0);
    }

    #[test]
    fn build_snapshot_joins_daemon_repos_and_savings() {
        let status = ok_res(json!({
            "version": "v0.64.12+abc",
            "pid": 1234,
            "uptime_seconds": 3600,
            "sessions": 2,
            "memory_bytes": 104857600,
            "ready": true,
            "tracked_repos": [
                {
                    "prefix": "atlas-web",
                    "path": "/work/atlas-web",
                    "workspace": "atlas",
                    "files": 120,
                    "nodes": 5000,
                    "edges": 15000,
                    "memory": { "total_bytes": 2097152 }
                },
                {
                    "prefix": "orphan-repo",
                    "path": "/work/orphan",
                    "files": 10,
                    "nodes": 50,
                    "edges": 100
                }
            ]
        }));

        let repos = ok_res(json!([
            {
                "name": "atlas-web",
                "path": "/work/atlas-web",
                "branch": "main",
                "last_indexed": "2026-12-01T10:00:00Z",
                "indexed": true,
                "stale": false
            }
        ]));

        let savings = ok_res(json!({
            "tokens_saved": 1_000_000,
            "tokens_returned": 250_000,
            "calls_counted": 50,
            "buckets": [
                { "label": "Today", "tokens_saved": 200_000, "tokens_returned": 50_000, "calls_counted": 10, "cost_avoided_usd": { "claude-opus-5": 1.0 } },
                { "label": "Last 7 days", "tokens_saved": 500_000, "tokens_returned": 100_000, "calls_counted": 25, "cost_avoided_usd": { "claude-opus-5": 2.5 } },
                { "label": "All time", "tokens_saved": 1_000_000, "tokens_returned": 250_000, "calls_counted": 50, "cost_avoided_usd": { "claude-opus-5": 5.0 } }
            ],
            "per_repo": {
                "atlas-web": { "tokens_saved": 800_000, "tokens_returned": 200_000, "calls_counted": 40 }
            }
        }));

        let snap = build_snapshot(DEFAULT_MODEL, &status, &repos, &savings);
        assert!(snap.errors.is_empty());
        assert_eq!(snap.daemon.as_ref().unwrap().pid, 1234);
        assert_eq!(snap.repos.len(), 2);
        assert_eq!(snap.repos[0].name, "atlas-web");
        assert_eq!(snap.repos[0].share, 1.0);
        assert!((snap.repos[0].pct_saved - 80.0).abs() < 0.001);
        assert!((snap.repos[0].cost - 4.0).abs() < 0.001);
        assert_eq!(snap.repos[1].name, "orphan-repo");
        assert!(snap.repos[1].orphaned);
        assert_eq!(snap.savings.as_ref().unwrap().buckets.today.saved, 200_000.0);
        assert_eq!(snap.savings.as_ref().unwrap().buckets.week.saved, 500_000.0);
        assert_eq!(snap.savings.as_ref().unwrap().buckets.all.saved, 1_000_000.0);
    }
}
