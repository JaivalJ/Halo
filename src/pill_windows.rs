//! Window names and selection shared by the widget and the Settings preview data.

use crate::providers::Limit;

pub const CLOSEST: &str = "closest";

pub fn key(label: &str) -> String {
    // Muse adds the current token balance to this label.
    let label = if label.starts_with("Extra tokens  ·  ") { "Extra tokens" } else { label };
    let label = label.to_lowercase().replace(['‐', '‑', '–', '_'], "-");
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    match label.as_str() {
        "session" => "session".into(),
        "daily" => "daily".into(),
        "weekly" => "weekly".into(),
        "monthly" => "monthly".into(),
        _ => match duration(&label) {
            Some(300) => "session".into(),
            Some(1440) => "daily".into(),
            Some(10080) => "weekly".into(),
            Some(43200) => "monthly".into(),
            Some(minutes) if minutes % 1440 == 0 => format!("{}d", minutes / 1440),
            Some(minutes) if minutes % 60 == 0 => format!("{}h", minutes / 60),
            Some(minutes) => format!("{minutes}m"),
            None => label,
        },
    }
}

fn duration(label: &str) -> Option<u64> {
    let unit_at = label.find(|c: char| !c.is_ascii_digit())?;
    let amount: u64 = label[..unit_at].parse().ok()?;
    let unit = label[unit_at..].trim_start_matches([' ', '-']);
    let minutes = match unit {
        "m" | "min" | "minute" | "minutes" => 1,
        "h" | "hr" | "hour" | "hours" => 60,
        "d" | "day" | "days" => 1440,
        "w" | "wk" | "week" | "weeks" => 10080,
        "mo" | "month" | "months" => 43200,
        _ => return None,
    };
    amount.checked_mul(minutes).filter(|&minutes| minutes > 0)
}

pub fn minutes(key: &str) -> Option<u64> {
    match key {
        "session" => Some(300),
        "daily" => Some(1440),
        "weekly" => Some(10080),
        "monthly" => Some(43200),
        _ => duration(key),
    }
}

pub fn label<'a>(key: &str, reported: &'a str) -> &'a str {
    match key {
        "session" => "5-hour",
        "daily" => "Daily",
        "weekly" => "Weekly",
        "monthly" => "Monthly",
        "extra tokens" => "Extra tokens",
        _ => reported,
    }
}

pub fn selected<'a>(limits: &'a [Limit], windows: &[String], now: i64) -> Vec<&'a Limit> {
    if windows.is_empty() { return Vec::new(); }
    let current: Vec<_> = limits.iter().filter(|limit| !limit.expired(now))
        .map(|limit| (key(&limit.label), limit)).collect();
    let mut selected: Vec<&Limit> = Vec::new();
    for window in windows {
        let matched = if window == CLOSEST {
            current.iter().filter_map(|(_, limit)| Some((limit.used_percent()?, *limit)))
                .reduce(|best, next| if next.0 > best.0 { next } else { best }).map(|(_, limit)| limit)
        } else {
            current.iter().find(|(key, _)| key == window).map(|(_, limit)| *limit)
        };
        if let Some(limit) = matched {
            if !selected.iter().any(|&entry| std::ptr::eq(entry, limit)) { selected.push(limit); }
        }
    }
    if selected.is_empty() { selected.extend(current.first().map(|(_, limit)| *limit)); }
    selected
}
