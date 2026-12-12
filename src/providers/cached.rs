use super::{browser_data_file, Currency, Limit, Reading, Usage};
use crate::timefmt;
use serde_json::{json, Value};
use std::io::Read;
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
    } else if let Some(credits) = value["credits"].as_f64().filter(|n| (0.0..=1.0e12).contains(n)) {
        Reading::Credits(credits)
    } else {
        let currency = match value["currency"].as_str()? {
            "USD" => Currency::Usd,
            "CNY" => Currency::Cny,
            _ => return None,
        };
        let minor_units = |field| value[field].as_i64().filter(|n| n.unsigned_abs() <= 1_000_000_000_000_000);
        if let Some(cents) = minor_units("balance_minor") {
            Reading::Balance(currency, cents)
        } else {
            Reading::Spend(currency, minor_units("spend_minor")?)
        }
    };
    let max = if matches!(reading, Reading::CountLeft(_) | Reading::Credits(_)) {
        value["max"].as_f64().filter(|n| n.is_finite() && *n > 0.0)
    } else {
        None
    };
    let resets_at = value["resets_at"].as_i64().filter(|&n| (1..4_102_444_800).contains(&n));
    Some(Limit { label, reading, max, resets_at })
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
        let mut data = match limit.reading {
            Reading::PercentUsed(used) => json!({"label": limit.label, "used_percent": used, "resets_at": limit.resets_at}),
            Reading::CountLeft(left) => json!({"label": limit.label, "remaining": left, "resets_at": limit.resets_at}),
            Reading::Credits(credits) => json!({"label": limit.label, "credits": credits, "resets_at": limit.resets_at}),
            Reading::Balance(currency, cents) => json!({"label": limit.label, "balance_minor": cents,
                "currency": currency.code(), "resets_at": limit.resets_at}),
            Reading::Spend(currency, cents) => json!({"label": limit.label, "spend_minor": cents,
                "currency": currency.code(), "resets_at": limit.resets_at}),
        };
        if let Some(max) = limit.max { data["max"] = json!(max); }
        data
    }).collect();
    Some(json!({"updated_at": timefmt::now(), "plan": usage.plan, "limits": limits}))
}

pub fn save_file(id: &str, value: &Value) -> std::io::Result<()> {
    let mut clean = snapshot(value).ok_or_else(|| std::io::Error::new(
        std::io::ErrorKind::InvalidData, "No valid usage readings in this file",
    ))?;
    if let Some(sampled_at) = file_sample_time(value) {
        clean["updated_at"] = json!(sampled_at);
    }
    let path = file_path(id);
    if let Some(directory) = path.parent() { std::fs::create_dir_all(directory)?; }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let saved = std::fs::write(&temporary, clean.to_string()).and_then(|()| std::fs::rename(&temporary, path));
    if saved.is_err() { let _ = std::fs::remove_file(&temporary); }
    saved
}

fn file_sample_time(value: &Value) -> Option<i64> {
    value["updated_at"].as_i64().filter(|&at| (1..=timefmt::now()).contains(&at))
}

pub fn web(id: &str) -> Result<Usage, String> {
    let raw = std::fs::read_to_string(web_path(id)).map_err(|_| "Open a signed-in Chrome tab")?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "Bad data from extension")?;
    let mut usage = decode(&value).ok_or("No quota reported")?;
    usage.sampled_at = Some(value["updated_at"].as_i64().ok_or("Missing Chrome sync time")?);
    Ok(usage)
}

pub fn web_sample(value: &Value) -> Option<Usage> {
    let mut usage = decode(value)?;
    usage.sampled_at = Some(value["updated_at"].as_i64()?);
    Some(usage)
}

pub fn file(id: &str) -> Result<Usage, String> {
    let mut file = std::fs::File::open(file_path(id)).or_else(|error| {
        if id == "codex" && error.kind() == std::io::ErrorKind::NotFound {
            std::fs::File::open(file_path("chatgpt"))
        } else {
            Err(error)
        }
    }).map_err(|_| format!("Add usage/{id}.json"))?;
    let mut raw = String::new();
    file.read_to_string(&mut raw).map_err(|_| format!("Can't read usage/{id}.json"))?;
    let value: Value = serde_json::from_str(&raw).map_err(|_| "Invalid usage file")?;
    let mut usage = decode(&value).ok_or("No valid limits in usage file")?;
    let modified_at = || file.metadata().ok()?.modified().ok()?
        .duration_since(std::time::UNIX_EPOCH).ok().map(|elapsed| elapsed.as_secs() as i64);
    usage.sampled_at = file_sample_time(&value).or_else(modified_at);
    Ok(usage)
}
