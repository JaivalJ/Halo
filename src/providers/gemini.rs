//! Gemini usage synced by the Chrome extension from the signed-in usage page.

use super::{Icon, Limit, OpenTarget, Provider, Usage};
use crate::timefmt;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Gemini;

const WINDOWS: [(&str, &str); 2] = [("five_hour", "5-hour"), ("weekly", "Weekly")];

pub fn data_file() -> PathBuf {
    super::browser_data_file("gemini.json")
}

fn window(data: &Value) -> Option<(f64, Option<i64>)> {
    let used = data["used_percent"].as_f64().filter(|n| (0.0..=100.0).contains(n))?;
    let resets_at = data["resets_at"].as_i64().filter(|t| *t > 0);
    Some((used, resets_at))
}

/// Keep only the two usage readings and stamp the time we received them.
pub fn snapshot(incoming: &Value) -> Option<Value> {
    let mut stored = json!({});
    for (key, _) in WINDOWS {
        if let Some((used, resets_at)) = window(&incoming[key]) {
            stored[key] = json!({ "used_percent": used, "resets_at": resets_at });
        }
    }
    if stored.as_object()?.is_empty() {
        return None;
    }
    stored["updated_at"] = json!(timefmt::now());
    Some(stored)
}

impl Provider for Gemini {
    fn id(&self) -> &'static str { "gemini" }

    fn name(&self) -> &'static str {
        "Gemini"
    }

    fn color(&self) -> u32 {
        0xFF66_95FF
    }

    fn icon(&self) -> Icon {
        Icon::Letter('✦')
    }

    fn open(&self) -> OpenTarget {
        OpenTarget { app_id: None, url: Some("https://gemini.google.com/usage") }
    }

    fn fetch(&self) -> Result<Usage, String> {
        let raw = std::fs::read_to_string(data_file()).map_err(|_| "Open Gemini in Chrome to sync")?;
        let data: Value = serde_json::from_str(&raw).map_err(|_| "Bad data from extension")?;
        decode(&data)
    }
}

fn decode(data: &Value) -> Result<Usage, String> {
    let sampled_at = data["updated_at"].as_i64().ok_or("Bad data from extension")?;
    let limits: Vec<_> = WINDOWS.iter().filter_map(|&(key, label)| {
        let (used_percent, resets_at) = window(&data[key])?;
        Some(Limit::percent(label, used_percent, resets_at))
    }).collect();
    if limits.is_empty() {
        return Err("No Gemini limits available".into());
    }
    Ok(Usage { plan: None, limits, sampled_at: Some(sampled_at) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_cache_keeps_both_last_readings_with_the_original_timestamp() {
        let usage = decode(&json!({
            "updated_at": 10_000,
            "five_hour": { "used_percent": 22.0, "resets_at": 12_000 },
            "weekly": { "used_percent": 9.78, "resets_at": 50_000 }
        })).unwrap();
        assert_eq!(usage.sampled_at, Some(10_000));
        assert_eq!(usage.limits.len(), 2);
        assert_eq!(usage.limits[0].resets_at, Some(12_000));
        assert!(usage.browser_notice(14_000).is_some());
        assert!(usage.browser_notice(10_005).is_none());
    }
}
