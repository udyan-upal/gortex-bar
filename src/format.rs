use chrono::{DateTime, Local, TimeZone, Utc};

pub fn compact(n: f64) -> String {
    let v = if n.is_finite() { n } else { 0.0 };
    if v == 0.0 {
        return "0".to_string();
    }
    if v < 1_000.0 {
        return format!("{}", v.round() as i64);
    }
    if v < 1_000_000.0 {
        return format!("{}k", (v / 1_000.0).round() as i64);
    }
    if v < 10_000_000.0 {
        let formatted = format!("{:.2}", v / 1_000_000.0);
        let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
        return format!("{trimmed}M");
    }
    format!("{}M", (v / 1_000_000.0).round() as i64)
}

pub fn num(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn bytes(n: u64) -> String {
    if n == 0 {
        return "—".to_string();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut idx = 0usize;
    let mut x = n as f64;
    while x >= 1024.0 && idx < units.len() - 1 {
        x /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{} {}", x.round() as u64, units[idx])
    } else if x < 10.0 {
        format!("{x:.1} {}", units[idx])
    } else {
        format!("{x:.0} {}", units[idx])
    }
}

pub fn duration(sec: u64) -> String {
    if sec < 60 {
        return format!("{sec}s");
    }
    let m = sec / 60;
    if m < 60 {
        return format!("{m}m");
    }
    let h = m / 60;
    if h < 24 {
        return format!("{h}h {}m", m % 60);
    }
    let d = h / 24;
    format!("{d}d {}h", h % 24)
}

pub fn rel_from(iso: Option<&str>, now: DateTime<Utc>) -> String {
    let Some(iso) = iso else {
        return "—".to_string();
    };
    let Ok(then) = DateTime::parse_from_rfc3339(iso) else {
        return "—".to_string();
    };
    let then_utc = then.with_timezone(&Utc);
    let diff_secs = (now - then_utc).num_seconds().max(0);
    let mins = diff_secs / 60;
    if mins < 1 {
        return "just now".to_string();
    }
    if mins < 60 {
        return format!("{mins}m ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    if days < 30 {
        return format!("{days}d ago");
    }
    then_utc
        .with_timezone(&Local)
        .format("%b %-d")
        .to_string()
}

pub fn rel(iso: Option<&str>) -> String {
    rel_from(iso, Utc::now())
}

pub fn clock(ts_ms: u64) -> String {
    let secs = (ts_ms / 1000) as i64;
    let nanos = ((ts_ms % 1000) * 1_000_000) as u32;
    match Local.timestamp_opt(secs, nanos).single() {
        Some(dt) => dt.format("%-I:%M %p").to_string(),
        None => "—".to_string(),
    }
}

pub fn pct(v: f64) -> String {
    let n = if v.is_finite() { v } else { 0.0 };
    if n >= 10.0 {
        format!("{n:.1}%")
    } else {
        format!("{n:.2}%")
    }
}

pub fn usd(v: f64) -> String {
    let n = if v.is_finite() { v } else { 0.0 };
    if n == 0.0 {
        return "$0.00".to_string();
    }
    if n < 1_000.0 {
        return format!("${n:.2}");
    }
    format!("${:.1}k", n / 1_000.0)
}

fn model_word(part: &str) -> Option<&'static str> {
    match part {
        "claude" => Some("Claude"),
        "gpt" => Some("GPT"),
        "gemini" => Some("Gemini"),
        "deepseek" => Some("DeepSeek"),
        "glm" => Some("GLM"),
        "llama" => Some("Llama"),
        "mistral" => Some("Mistral"),
        "qwen" => Some("Qwen"),
        "minimax" => Some("MiniMax"),
        "o1" => Some("O1"),
        "o3" => Some("O3"),
        "o4" => Some("O4"),
        _ => None,
    }
}

pub fn model_name(id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    let mut words: Vec<String> = Vec::new();
    let mut prev_numeric = false;
    for part in id.split('-').filter(|part| !part.is_empty()) {
        let numeric = part.bytes().all(|b| b.is_ascii_digit());
        // `claude-sonnet-5-5` is version 5.5, not "5 5".
        if numeric
            && prev_numeric
            && let Some(last) = words.last_mut()
        {
            last.push('.');
            last.push_str(part);
            continue;
        }
        prev_numeric = numeric;
        let word = if let Some(word) = model_word(part) {
            word.to_string()
        } else {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) if c.is_ascii_lowercase() => {
                    format!("{}{}", c.to_ascii_uppercase(), chars.as_str())
                }
                _ => part.to_string(),
            }
        };
        words.push(word);
    }
    words.join(" ")
}

/// Label for a set of priced models: the model's name when there is one,
/// "mixed models" when there are several, `None` when there are none.
pub fn models_label(models: &[crate::gortex::models::ModelCost]) -> Option<String> {
    let mut with_savings = models.iter().filter(|m| m.saved > 0.0);
    let first = with_savings.next()?;
    if with_savings.next().is_some() {
        Some("mixed models".to_string())
    } else {
        Some(model_name(&first.model))
    }
}

pub fn price_label(per_million: f64) -> String {
    if !per_million.is_finite() || per_million == 0.0 {
        return String::new();
    }
    if (per_million - per_million.trunc()).abs() < 1e-9 {
        format!("${}/M", per_million as i64)
    } else {
        format!("${per_million:.2}/M")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_matches_js_formatting() {
        assert_eq!(compact(0.0), "0");
        assert_eq!(compact(42.0), "42");
        assert_eq!(compact(999.0), "999");
        assert_eq!(compact(1_200.0), "1k");
        assert_eq!(compact(183_666.0), "184k");
        assert_eq!(compact(1_000_000.0), "1M");
        assert_eq!(compact(1_250_000.0), "1.25M");
        assert_eq!(compact(2_500_000.0), "2.5M");
        assert_eq!(compact(12_400_000.0), "12M");
    }

    #[test]
    fn num_adds_thousands_commas() {
        assert_eq!(num(0), "0");
        assert_eq!(num(999), "999");
        assert_eq!(num(1_000), "1,000");
        assert_eq!(num(1_234_567), "1,234,567");
    }

    #[test]
    fn bytes_formats_units() {
        assert_eq!(bytes(0), "—");
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1_536), "1.5 KB");
        assert_eq!(bytes(12 * 1024 * 1024), "12 MB");
        assert_eq!(bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn duration_formats_human_units() {
        assert_eq!(duration(45), "45s");
        assert_eq!(duration(125), "2m");
        assert_eq!(duration(3_725), "1h 2m");
        assert_eq!(duration(90_000), "1d 1h");
    }

    #[test]
    fn rel_formats_relative_times() {
        let now = DateTime::parse_from_rfc3339("2026-12-02T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(rel_from(None, now), "—");
        assert_eq!(rel_from(Some("2026-12-02T11:59:30Z"), now), "just now");
        assert_eq!(rel_from(Some("2026-12-02T11:45:00Z"), now), "15m ago");
        assert_eq!(rel_from(Some("2026-12-02T09:00:00Z"), now), "3h ago");
        assert_eq!(rel_from(Some("2026-11-28T12:00:00Z"), now), "4d ago");
    }

    #[test]
    fn pct_usd_model_and_price_label() {
        assert_eq!(pct(79.0), "79.0%");
        assert_eq!(pct(4.256), "4.26%");
        assert_eq!(usd(0.0), "$0.00");
        assert_eq!(usd(0.918), "$0.92");
        assert_eq!(usd(1250.0), "$1.2k");
        assert_eq!(model_name("claude-opus-5"), "Claude Opus 5");
        assert_eq!(model_name("gpt-4o-mini"), "GPT 4o Mini");
        assert_eq!(model_name("deepseek-r1"), "DeepSeek R1");
        assert_eq!(model_name("claude-sonnet-5-5"), "Claude Sonnet 5.5");
        assert_eq!(model_name("deepseek-v4.1-flash"), "DeepSeek V4.1 Flash");
        assert_eq!(price_label(0.0), "");
        assert_eq!(price_label(15.0), "$15/M");
        assert_eq!(price_label(2.5), "$2.50/M");
    }
}
