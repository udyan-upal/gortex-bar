//! Per-model input-token prices (USD per million tokens) used to value saved tokens.
//!
//! A model's price comes from the first source that knows it:
//! 1. the user's overrides in `prices.json` (app data dir),
//! 2. gortex's own price list (derived from `gortex savings --json`),
//! 3. a `-free` model id, which costs nothing,
//! 4. the built-in table below, whose values are estimates for models gortex
//!    does not list yet.
//!
//! A model none of them knows is "unpriced" and valued at $0 until the user adds it
//! to `prices.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Estimated list prices for models gortex does not price, matched by id prefix
/// (longest prefix wins). Override any of them in `prices.json`.
const BUILT_IN: &[(&str, f64)] = &[
    ("deepseek-v4", 0.28),
    ("grok-4", 3.00),
    ("grok-code", 0.20),
    ("kimi-k", 0.60),
    ("minimax-m", 0.30),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceSource {
    Override,
    /// Priced by gortex under this model id.
    Gortex(String),
    Free,
    BuiltIn,
    Unpriced,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Price {
    pub per_million: f64,
    pub source: PriceSource,
}

impl Price {
    pub fn usd_for(&self, tokens: f64) -> f64 {
        tokens / 1e6 * self.per_million
    }
}

/// Lowercases and drops any provider prefix: `opencode-go/deepseek-v4.1-flash`,
/// `nvidia`'s `deepseek-ai/deepseek-v4.1-flash` and `@cf/zai-org/glm-5.2` all
/// become the bare model id.
pub fn normalize_model(raw: &str) -> String {
    raw.trim()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// gortex lists `claude-sonnet-5` but per-model events say `claude-sonnet-5-5`:
/// try the id, then drop trailing numeric segments one at a time.
fn gortex_lookup(table: &BTreeMap<String, f64>, model: &str) -> Option<(String, f64)> {
    let mut candidate = model;
    loop {
        if let Some(&v) = table.get(candidate)
            && v > 0.0
        {
            return Some((candidate.to_string(), v));
        }
        let (head, tail) = candidate.rsplit_once('-')?;
        if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        candidate = head;
    }
}

fn built_in_lookup(model: &str) -> Option<f64> {
    BUILT_IN
        .iter()
        .filter(|(prefix, _)| model.starts_with(prefix))
        .max_by_key(|(prefix, _)| prefix.len())
        .map(|&(_, v)| v)
}

pub fn resolve(
    raw_model: &str,
    gortex: &BTreeMap<String, f64>,
    overrides: &BTreeMap<String, f64>,
) -> Price {
    let model = normalize_model(raw_model);
    if let Some(&v) = overrides.get(&model).or_else(|| overrides.get(raw_model)) {
        return Price {
            per_million: v.max(0.0),
            source: PriceSource::Override,
        };
    }
    if let Some((id, v)) = gortex_lookup(gortex, &model) {
        return Price {
            per_million: v,
            source: PriceSource::Gortex(id),
        };
    }
    if model.ends_with("-free") {
        return Price {
            per_million: 0.0,
            source: PriceSource::Free,
        };
    }
    if let Some(v) = built_in_lookup(&model) {
        return Price {
            per_million: v,
            source: PriceSource::BuiltIn,
        };
    }
    Price {
        per_million: 0.0,
        source: PriceSource::Unpriced,
    }
}

pub fn overrides_file() -> PathBuf {
    crate::settings::app_data_dir().join("prices.json")
}

/// Reads `prices.json`: `{ "model-id": usd_per_million, ... }`. Missing or invalid
/// files mean no overrides; non-numeric and negative entries are skipped.
pub fn read_overrides() -> BTreeMap<String, f64> {
    let Ok(raw) = fs::read_to_string(overrides_file()) else {
        return BTreeMap::new();
    };
    parse_overrides(&raw)
}

/// Creates `prices.json` if it does not exist, pre-filled with the given models at
/// their current prices so the user only has to change numbers. Returns its path.
pub fn ensure_overrides_file(current: &BTreeMap<String, f64>) -> std::io::Result<PathBuf> {
    let path = overrides_file();
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(current).unwrap_or_else(|_| "{}".to_string());
        fs::write(&path, json + "\n")?;
    }
    Ok(path)
}

pub fn parse_overrides(raw: &str) -> BTreeMap<String, f64> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(k, v)| {
            let price = v.as_f64().filter(|p| p.is_finite() && *p >= 0.0)?;
            Some((normalize_model(&k), price))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gortex_table() -> BTreeMap<String, f64> {
        BTreeMap::from([
            ("claude-sonnet-5".to_string(), 2.0),
            ("claude-opus-5".to_string(), 5.0),
            ("deepseek-chat".to_string(), 0.27),
        ])
    }

    #[test]
    fn normalize_strips_provider_prefix_and_case() {
        assert_eq!(normalize_model("opencode-go/deepseek-v4.1-flash"), "deepseek-v4.1-flash");
        assert_eq!(normalize_model("deepseek-ai/deepseek-v4.1-flash"), "deepseek-v4.1-flash");
        assert_eq!(normalize_model("@cf/zai-org/glm-5.2"), "glm-5.2");
        assert_eq!(normalize_model("MiniMax-M3"), "minimax-m3");
    }

    #[test]
    fn gortex_price_matches_versioned_claude_ids() {
        let p = resolve("claude-sonnet-5-5", &gortex_table(), &BTreeMap::new());
        assert_eq!(p.per_million, 2.0);
        assert_eq!(p.source, PriceSource::Gortex("claude-sonnet-5".into()));
    }

    #[test]
    fn built_in_covers_models_gortex_does_not_list() {
        let p = resolve("opencode-go/deepseek-v4.1-flash", &gortex_table(), &BTreeMap::new());
        assert_eq!(p.source, PriceSource::BuiltIn);
        assert_eq!(p.per_million, 0.28);
    }

    #[test]
    fn override_beats_every_other_source() {
        let overrides = BTreeMap::from([("claude-sonnet-5-5".to_string(), 3.0)]);
        let p = resolve("claude-sonnet-5-5", &gortex_table(), &overrides);
        assert_eq!(p.per_million, 3.0);
        assert_eq!(p.source, PriceSource::Override);
    }

    #[test]
    fn free_and_unknown_models_cost_nothing() {
        let free = resolve("deepseek-v4-flash-free", &gortex_table(), &BTreeMap::new());
        assert_eq!(free.source, PriceSource::Free);
        let unknown = resolve("hy4", &gortex_table(), &BTreeMap::new());
        assert_eq!(unknown.source, PriceSource::Unpriced);
        assert_eq!(unknown.usd_for(1e6), 0.0);
    }

    #[test]
    fn parse_overrides_skips_bad_entries() {
        let parsed = parse_overrides(r#"{"Grok-4.7": 2.5, "bad": "x", "neg": -1}"#);
        assert_eq!(parsed, BTreeMap::from([("grok-4.7".to_string(), 2.5)]));
    }
}
