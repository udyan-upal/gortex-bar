//! Per-repository, per-model token savings read straight from gortex's ledger.
//!
//! `gortex savings --json` reports totals per repo and per model, but never the
//! two together, and it only knows the model for clients that report one (Claude
//! Code does; the opencode bridge does not). This module reads the ledger's raw
//! events (`savings_events` in `~/.gortex/sidecar.sqlite`) and, for opencode
//! calls with no recorded model, looks the model up in opencode's own session
//! history (`~/.local/share/opencode/opencode.db`): the model of the latest
//! assistant reply in a session under that repo, at most ten minutes before the
//! call.
//!
//! Both databases are opened read-only through the system `sqlite3` binary. Any
//! failure (binary missing, schema changed, database locked) yields `None` or
//! drops the opencode attribution, so callers fall back to gortex's own totals.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

const SQLITE_BIN: &str = "/usr/bin/sqlite3";
const QUERY_TIMEOUT: Duration = Duration::from_secs(8);
/// How far back from a gortex call an opencode reply may be and still own it.
const ATTRIBUTION_WINDOW_MS: i64 = 10 * 60 * 1000;

/// Savings for one (repo, client, model) group. `model` is empty when no model
/// could be found for the calls.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct UsageRow {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub saved_all: f64,
    #[serde(default)]
    pub saved_week: f64,
    #[serde(default)]
    pub saved_today: f64,
}

/// Millisecond boundaries of the Today and Last-7-days buckets, matching gortex:
/// Today starts at local midnight, the week is a rolling seven days.
#[derive(Debug, Clone, Copy)]
pub struct RangeStarts {
    pub today_ms: i64,
    pub week_ms: i64,
}

impl RangeStarts {
    pub fn now() -> Self {
        let now = chrono::Local::now();
        let today_ms = now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|midnight| midnight.and_local_timezone(chrono::Local).earliest())
            .map(|t| t.timestamp_millis())
            .unwrap_or_else(|| now.timestamp_millis());
        Self {
            today_ms,
            week_ms: now.timestamp_millis() - 7 * 24 * 60 * 60 * 1000,
        }
    }
}

pub fn sidecar_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gortex").join("sidecar.sqlite"))
}

pub fn opencode_db_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join(".local")
            .join("share")
            .join("opencode")
            .join("opencode.db")
    })
}

fn sql_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "''"))
}

/// The SELECT that groups ledger events. `model_expr` resolves each event's model.
fn grouped_select(model_expr: &str, ranges: RangeStarts) -> String {
    format!(
        "SELECT repo, client, model, \
           SUM(saved) AS saved_all, \
           SUM(CASE WHEN ms >= {week} THEN saved ELSE 0 END) AS saved_week, \
           SUM(CASE WHEN ms >= {today} THEN saved ELSE 0 END) AS saved_today \
         FROM (SELECT e.repo AS repo, e.client AS client, e.saved AS saved, \
                      e.ts / 1000000 AS ms, {model_expr} AS model \
               FROM savings_events e WHERE e.saved > 0) \
         GROUP BY repo, client, model;",
        week = ranges.week_ms,
        today = ranges.today_ms,
    )
}

/// Ledger events only; the model is whatever gortex recorded.
pub fn plain_sql(ranges: RangeStarts) -> String {
    grouped_select("e.model", ranges)
}

/// Ledger events, with opencode's missing models filled in from its session history.
pub fn attributed_sql(opencode_db: &Path, ranges: RangeStarts) -> String {
    let model_expr = format!(
        "CASE WHEN e.model <> '' THEN e.model \
              WHEN e.client = 'opencode' THEN COALESCE(( \
                SELECT am.model FROM am \
                WHERE am.t <= e.ts / 1000000 AND am.t > e.ts / 1000000 - {window} \
                  AND (substr(am.dir, -length(e.repo) - 1) = '/' || e.repo \
                       OR instr(am.dir, '/' || e.repo || '/') > 0) \
                ORDER BY am.t DESC LIMIT 1), '') \
              ELSE '' END",
        window = ATTRIBUTION_WINDOW_MS,
    );
    format!(
        "ATTACH {db} AS oc; \
         CREATE TEMP TABLE am AS \
           SELECT s.directory AS dir, m.time_created AS t, \
                  json_extract(m.data, '$.model.id') AS model \
           FROM oc.session_message m JOIN oc.session_v2 s ON s.id = m.session_id \
           WHERE m.type = 'assistant' \
             AND json_extract(m.data, '$.model.id') IS NOT NULL \
             AND m.time_created >= ( \
               SELECT COALESCE(MIN(ts) / 1000000, 0) - {window} FROM savings_events \
               WHERE client = 'opencode' AND model = ''); \
         CREATE INDEX temp.am_t ON am (t); \
         {select}",
        db = sql_quote(opencode_db),
        window = ATTRIBUTION_WINDOW_MS,
        select = grouped_select(&model_expr, ranges),
    )
}

pub fn parse_rows(stdout: &str) -> Option<Vec<UsageRow>> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        // sqlite3 -json prints nothing for an empty result set.
        return Some(Vec::new());
    }
    serde_json::from_str(trimmed).ok()
}

async fn run_sqlite(db: &Path, sql: &str) -> Option<Vec<UsageRow>> {
    let mut cmd = Command::new(SQLITE_BIN);
    cmd.arg("-readonly")
        .arg("-json")
        .arg(db)
        .arg(sql)
        .kill_on_drop(true);
    let output = tokio::time::timeout(QUERY_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_rows(&String::from_utf8_lossy(&output.stdout))
}

/// Reads per-(repo, client, model) savings. `None` when the ledger cannot be read.
pub async fn fetch_usage(ranges: RangeStarts) -> Option<Vec<UsageRow>> {
    let sidecar = sidecar_path().filter(|p| p.is_file())?;
    if let Some(oc) = opencode_db_path().filter(|p| p.is_file())
        && let Some(rows) = run_sqlite(&sidecar, &attributed_sql(&oc, ranges)).await
    {
        return Some(rows);
    }
    run_sqlite(&sidecar, &plain_sql(ranges)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rows_reads_sqlite_json() {
        let rows = parse_rows(
            r#"[{"repo":"readr-desktop","client":"opencode","model":"deepseek-v4.1-flash","saved_all":2475212,"saved_week":100,"saved_today":0}]"#,
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].model, "deepseek-v4.1-flash");
        assert_eq!(rows[0].saved_all, 2_475_212.0);
    }

    #[test]
    fn parse_rows_treats_empty_output_as_no_rows() {
        assert_eq!(parse_rows("  \n"), Some(Vec::new()));
        assert_eq!(parse_rows("not json"), None);
    }

    #[test]
    fn sql_quote_escapes_single_quotes() {
        assert_eq!(sql_quote(Path::new("/a/b'c.db")), "'/a/b''c.db'");
    }
}
