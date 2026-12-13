//! Opt-in daily checks for Halo releases.

use crate::{http, launch, preferences::Preferences, providers, snapshot, timefmt};
use serde_json::{json, Value};
use std::path::PathBuf;

const DAY: i64 = 24 * 60 * 60;
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn path() -> PathBuf {
    providers::browser_data_file("update-check.json")
}

fn version(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut number = || {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) || (part.starts_with('0') && part.len() > 1) {
            return None;
        }
        part.parse::<u64>().ok()
    };
    let result = (number()?, number()?, number()?);
    parts.next().is_none().then_some(result)
}

fn newer(tag: &str, current: &str) -> bool {
    version(tag).zip(version(current)).is_some_and(|(release, installed)| release > installed)
}

fn due(state: &Value, now: i64) -> bool {
    state["checked_at"].as_i64().is_none_or(|at| at > now || now.saturating_sub(at) >= DAY)
}

pub fn available() -> Option<(String, String)> {
    let state = snapshot::read(&path());
    let tag = state["tag"].as_str().filter(|tag| newer(tag, VERSION))?;
    let label = format!("Update available: v{}", tag.trim_start_matches('v'));
    let url = format!("https://github.com/JaivalJ/Halo/releases/tag/{tag}");
    Some((label, url))
}

pub fn check_if_due(enabled: bool) {
    if enabled && due(&snapshot::read(&path()), timefmt::now()) {
        if let Ok(mut worker) = launch::worker("--check-updates") { let _ = worker.spawn(); }
    }
}

pub fn run_worker() {
    if !Preferences::load().check_for_updates { return; }
    let path = path();
    let Ok(lock) = snapshot::lock_file(&path) else { return };
    if lock.try_lock().is_err() { return; }
    let now = timefmt::now();
    let mut state = snapshot::read(&path);
    if !due(&state, now) || !Preferences::load().check_for_updates { return; }
    if !state.is_object() { state = json!({}); }
    state["checked_at"] = json!(now);
    // Persist the attempt before making any request, including attempts that fail.
    if snapshot::write(&path, &state).is_err() { return; }
    let Ok(body) = http::latest_release() else { return };
    let Ok(release) = serde_json::from_str::<Value>(&body) else { return };
    let Some(tag) = release["tag_name"].as_str().filter(|tag| version(tag).is_some()) else { return };
    state["tag"] = if newer(tag, VERSION) { json!(tag) } else { Value::Null };
    let _ = snapshot::write(&path, &state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_check_time_is_due() {
        assert!(due(&json!({"checked_at": 2000}), 1000));
        assert!(!due(&json!({"checked_at": 1000}), 1000 + DAY - 1));
        assert!(due(&json!({"checked_at": 1000}), 1000 + DAY));
    }

    #[test]
    fn release_versions_compare_as_numbers() {
        assert!(newer("v0.10.0", "0.8.9"));
        assert!(newer("1.0.0", "0.8.9"));
        assert!(newer("v0.8.10", "0.8.9"));
        assert!(!newer("v0.8.0", "0.8.0"));
        assert!(!newer("v0.7.9", "0.8.0"));
        assert!(!newer("v0.10.0-rc.1", "0.8.0"));
        assert!(!newer("v0.9.0/other", "0.8.0"));
        assert!(!newer("v0.09.0", "0.8.0"));
    }

    #[test]
    fn failed_attempts_still_count_towards_the_daily_interval() {
        let state = json!({"checked_at": 100_000});
        assert!(!due(&state, 100_000 + DAY - 1));
        assert!(due(&state, 100_000 + DAY));
        assert!(due(&Value::Null, 100_000));
    }
}
