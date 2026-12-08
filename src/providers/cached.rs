use super::{browser_data_file, Currency, Limit, Reading, Usage};
use crate::timefmt;
use serde_json::{json, Value};
use std::path::PathBuf;

pub fn web_path(id: &str) -> PathBuf {
    browser_data_file(&format!("web-{id}.json"))
}

fn file_path(id: &str) -> PathBuf {
    browser_data_file("usage").join(format!("{id}.json"))
}

fn title(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| {
        !text.trim().is_empty() && text.chars().count() <= 48 && !text.chars().any(char::is_control)
    })
}

fn limit(value: &Value) -> Option<Limit> {
    let label = title(&value["label"])?.to_owned();
    let reading = if let Some(used) = value["used_percent"].as_f64().filter(|n| (0.0..=100.0).contains(n)) {
        Reading::PercentUsed(used)
    } else if let Some(remaining) = value["remaining"].as_u64() {
        Reading::CountLeft(remaining)
    } else {
        let currency = match value["currency"].as_str()? {
            "USD" => Currency::Usd,
            "CNY" => Currency::Cny,
            _ => return None,
        };
        let cents = value["balance_minor"].as_i64().filter(|n| n.unsigned_abs() <= 1_000_000_000_000_000)?;
        Reading::Balance(currency, cents)
    };
    let resets_at = value["resets_at"].as_i64().filter(|&n| (1..4_102_444_800).contains(&n));
    Some(Limit { label, reading, resets_at })
}

fn decode(value: &Value) -> Option<Usage> {
    let limits: Vec<_> = value["limits"].as_array()?.iter().filter_map(limit).take(8).collect();
    if limits.is_empty() {
        return None;
    }
    Some(Usage::new(title(&value["plan"]).map(str::to_owned), limits))
}

pub fn snapshot(value: &Value) -> Option<Value> {
    let usage = decode(value)?;
    let limits: Vec<_> = usage.limits.into_iter().map(|limit| {
        match limit.reading {
            Reading::PercentUsed(used) => json!({"label": limit.label, "used_percent": used, "resets_at": limit.resets_at}),
            Reading::CountLeft(left) => json!({"label": limit.label, "remaining": left, "resets_at": limit.resets_at}),
            Reading::Balance(currency, cents) => json!({"label": limit.label, "balance_minor": cents,
                "currency": currency.code(), "resets_at": limit.resets_at}),
        }
    }).collect();
    Some(json!({"updated_at": timefmt::now(), "plan": usage.plan, "limits": limits}))
}

pub fn web(id: &str) -> Result<Usage, String> {
    let raw = std::fs::read_to_string(web_path(id)).map_err(|_| "Open a signed-in Chrome tab")?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "Bad data from extension")?;
    let mut usage = decode(&value).ok_or("No quota reported")?;
    usage.sampled_at = Some(value["updated_at"].as_i64().ok_or("Missing Chrome sync time")?);
    Ok(usage)
}

pub fn file(id: &str) -> Result<Usage, String> {
    let raw = std::fs::read_to_string(file_path(id)).or_else(|error| {
        if id == "codex" && error.kind() == std::io::ErrorKind::NotFound {
            std::fs::read_to_string(file_path("chatgpt"))
        } else {
            Err(error)
        }
    }).map_err(|_| format!("Add usage/{id}.json"))?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "Invalid usage file")?;
    decode(&value).ok_or_else(|| "No valid limits in usage file".into())
}
