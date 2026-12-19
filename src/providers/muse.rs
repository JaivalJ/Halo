//! Muse usage collected by the Chrome extension or the Windows app connection.

use super::{Limit, OpenTarget, Provider, Usage};
use crate::{preferences::Source, snapshot, sync_status, timefmt};
use serde_json::{json, Value};
use std::{io, path::PathBuf};

pub struct Muse;

pub fn data_file() -> PathBuf {
    super::browser_data_file("muse.json")
}

pub fn snapshot(v: &Value) -> Option<Value> {
    let percent = |k: &str| v[k].as_f64().filter(|x| x.is_finite() && (0.0..=100.0).contains(x));
    let label = |k: &str| {
        v[k].as_str().filter(|s| s.len() <= 40
            && s.chars().all(|c| c.is_ascii_alphanumeric() || " .,".contains(c)))
    };
    if percent("weekly_used_percent").is_none() && percent("extra_used_percent").is_none() {
        return None;
    }
    Some(json!({
        "updated_at": timefmt::now(),
        "plan": label("plan"),
        "weekly_used_percent": percent("weekly_used_percent"),
        "weekly_resets_at": v["weekly_resets_at"].as_i64()
            .map(|n| if n > 4_102_444_800 { n / 1000 } else { n })
            .filter(|&n| (1..4_102_444_800).contains(&n)),
        "extra_used_percent": percent("extra_used_percent"),
        "extra_left": label("extra_left"),
    }))
}

fn reading(data: &Value, source: Source) -> &Value {
    if let Some(readings) = data.get("sources") {
        &readings[source.key()]
    } else if source == Source::Browser {
        data // Readings written before the desktop connection came from Chrome.
    } else {
        &Value::Null
    }
}

fn updated(data: &Value) -> Option<i64> {
    data["updated_at"].as_i64()
}

fn merge(mut previous: Value, source: Source, update: Value, failed: bool) -> Value {
    let mut sources = previous.get_mut("sources").map(Value::take).unwrap_or_else(|| {
        if previous.is_object() { json!({"browser": previous}) } else { json!({}) }
    });
    let current = &mut sources[source.key()];
    if failed {
        current["sync_error"] = update;
    } else if updated(&update) >= updated(current) {
        *current = update;
    }
    let app = &sources["muse-app"];
    let chrome = &sources["browser"];
    // Keep the public fields at the top level, with the newest successful reading.
    // Ties go to the source that just wrote a reading.
    let latest = match updated(app).cmp(&updated(chrome)) {
        std::cmp::Ordering::Greater => app,
        std::cmp::Ordering::Less => chrome,
        std::cmp::Ordering::Equal if source == Source::MuseApp && !failed => app,
        std::cmp::Ordering::Equal if source == Source::Browser && !failed => chrome,
        _ if previous["source"] == "muse-app" => app,
        _ => chrome,
    };
    let mut data = if latest.is_object() { latest.clone() } else { json!({}) };
    data["source"] = json!(if std::ptr::eq(latest, app) { "muse-app" } else { "browser" });
    data["sources"] = sources;
    data
}

pub fn save(source: Source, update: Value, failed: bool) -> io::Result<()> {
    let path = data_file();
    let lock = snapshot::lock_file(&path)?;
    lock.lock()?;
    let data = merge(snapshot::read(&path), source, update, failed);
    snapshot::write(&path, &data)
}

fn preferred_source(data: &Value, enabled: bool, connected: bool) -> Source {
    let app = reading(data, Source::MuseApp);
    let fresh = updated(app).is_some_and(|at| timefmt::now().saturating_sub(at) <= 600);
    let chrome_missing = updated(reading(data, Source::Browser)).is_none();
    if enabled && (connected && fresh && app["sync_error"].is_null()
        || chrome_missing && !app.is_null()) {
        Source::MuseApp
    } else {
        Source::Browser
    }
}

pub fn automatic_source(enabled: bool, connected: bool) -> Source {
    preferred_source(&snapshot::read(&data_file()), enabled, connected)
}

pub fn widget_source() -> Source {
    automatic_source(crate::muse_app::enabled(), crate::muse_app::connected())
}

pub fn sync_error(source: Source) -> Option<sync_status::Error> {
    sync_status::Error::parse(&reading(&snapshot::read(&data_file()), source)["sync_error"]["error"])
}

pub fn usage(source: Source) -> Result<Usage, String> {
    let data = snapshot::read(&data_file());
    let j = reading(&data, source);
    let mut limits = Vec::new();
    if let Some(used) = j["weekly_used_percent"].as_f64() {
        limits.push(Limit::percent("Weekly", used, j["weekly_resets_at"].as_i64()));
    }
    if let Some(used) = j["extra_used_percent"].as_f64() {
        let label = match j["extra_left"].as_str() {
            Some(left) => format!("Extra tokens  ?  {left} left"),
            None => "Extra tokens".into(),
        };
        limits.push(Limit::percent(label, used, None));
    }
    if limits.is_empty() {
        return Err(if source == Source::MuseApp {
            "Waiting for Muse app usage"
        } else {
            "Waiting for Muse usage"
        }.into());
    }
    Ok(Usage {
        plan: j["plan"].as_str().map(String::from),
        limits,
        sampled_at: Some(updated(j).ok_or("Missing Muse sync time")?),
    })
}

impl Provider for Muse {
    fn id(&self) -> &'static str { "muse" }
    fn name(&self) -> &'static str { "Muse" }

    fn open(&self) -> OpenTarget {
        OpenTarget {
            app_id: Some("Facebook.Muse_8xx8rvfyw5nnt!App"),
            url: Some("https://muse.ai"),
        }
    }

    fn fetch(&self) -> Result<Usage, String> {
        usage(widget_source())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_and_validates_muse_usage() {
        let input = json!({
            "plan": "Plus", "weekly_used_percent": 52.5, "weekly_resets_at": 1797811200,
            "extra_used_percent": 25, "extra_left": "1,200 tokens", "unrelated": "discard"
        });
        let saved = snapshot(&input).unwrap();
        assert_eq!(saved["plan"], "Plus");
        assert_eq!(saved["weekly_used_percent"], 52.5);
        assert_eq!(saved["weekly_resets_at"], 1797811200);
        assert_eq!(saved["extra_used_percent"], 25.0);
        assert_eq!(saved["extra_left"], "1,200 tokens");
        assert!(saved.get("unrelated").is_none());
        assert!(snapshot(&json!({"weekly_used_percent":101, "extra_used_percent":-1})).is_none());
    }

    #[test]
    fn shares_newest_reading_and_keeps_sources_independent() {
        let now = timefmt::now();
        let legacy = json!({"updated_at":now - 60, "plan":"Legacy"});
        let app = merge(legacy, Source::MuseApp, json!({"updated_at":now - 30, "plan":"App"}), false);
        let both = merge(app, Source::Browser, json!({"updated_at":now, "plan":"Chrome"}), false);
        assert_eq!(both["plan"], "Chrome");
        assert_eq!(reading(&both, Source::MuseApp)["plan"], "App");
        assert_eq!(preferred_source(&both, true, true), Source::MuseApp);
        assert_eq!(preferred_source(&both, true, false), Source::Browser);
        let failed = merge(both, Source::MuseApp, json!({"error":"signed_out"}), true);
        assert_eq!(failed["updated_at"], now);
        assert_eq!(preferred_source(&failed, true, true), Source::Browser);
        assert!(reading(&failed, Source::Browser)["sync_error"].is_null());
    }
}
