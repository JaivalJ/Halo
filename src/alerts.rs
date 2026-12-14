//! Usage thresholds and temporary notification-area balloons.

use crate::providers::{self, Limit};
use crate::{pill_windows, snapshot, timefmt, PREFS, STATE};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const MESSAGE: u32 = WM_APP + 6;
pub const TIMER: usize = 3;
const TIMEOUT_MS: u32 = 60_000;
// A legacy entry has no threshold, so it covers the rest of its reset window.
type Fired = (String, String, Option<i64>, Option<u8>);

struct Alert {
    crossed: Vec<Fired>,
    text: String,
}

struct Notifications {
    fired: Vec<Fired>,
    active: Option<(u32, String)>,
    next_id: u32,
}

thread_local! {
    static NOTIFICATIONS: RefCell<Notifications> = RefCell::new(Notifications {
        fired: read_fired(snapshot::read(&providers::browser_data_file("usage-alerts.json"))),
        active: None,
        next_id: 0,
    });
}

fn read_fired(value: Value) -> Vec<Fired> {
    value.as_array().into_iter().flatten().filter_map(|entry| {
        let (id, label, reset, threshold) = serde_json::from_value::<Fired>(entry.clone()).ok().or_else(|| {
            let (id, label, reset) = serde_json::from_value::<(String, String, Option<i64>)>(entry.clone()).ok()?;
            Some((id, label, reset, None))
        })?;
        Some((id, pill_windows::key(&label), reset, threshold))
    }).collect()
}

fn meter_label<'a>(id: &str, meter: &'a Limit) -> &'a str {
    if id == "muse" && meter.label.starts_with("Extra tokens") { "Extra tokens" } else { &meter.label }
}

/// Entries with a reset time expire with it. Entries without one (credits, balances) re-arm
/// once a current reading of the same meter is back under that threshold, so they can alert again.
fn rearmed(entry: &Fired, rows: &[(&str, &[Limit])], now: i64, thresholds: &[u8]) -> bool {
    let (id, key, reset, threshold) = entry;
    match reset {
        Some(at) => *at <= now,
        None => {
            // A legacy entry has no threshold; treat it as the lowest one still selected.
            let Some(limit) = threshold.or_else(|| thresholds.iter().copied().min()) else { return true };
            rows.iter().any(|(row, limits)| *row == id.as_str() && limits.iter().any(|meter|
                pill_windows::key(meter_label(row, meter)) == *key
                    && meter.used_percent().is_some_and(|used| used < f64::from(limit))))
        }
    }
}

fn candidate(
    id: &str, name: &str, meter: &Limit, sampled_at: i64, now: i64, thresholds: &[u8], fired: &[Fired],
) -> Option<Alert> {
    if now.saturating_sub(sampled_at) >= 24 * 60 * 60 || meter.expired(now) { return None; }
    let used = meter.used_percent()?;
    let label = meter_label(id, meter);
    let key = pill_windows::key(label);
    let crossed: Vec<_> = thresholds.iter().copied().filter(|&threshold| {
        used >= f64::from(threshold) && !fired.iter().any(|(app, label, reset, previous)| {
            app == id && *label == key && *reset == meter.resets_at && previous.is_none_or(|n| n == threshold)
        })
    }).map(|threshold| (id.into(), key.clone(), meter.resets_at, Some(threshold))).collect();
    let highest = crossed.iter().filter_map(|entry| entry.3).max()?;
    let label = pill_windows::label(&key, label);
    let mut text = format!("{name}: {label} limit crossed {highest}% used");
    if let Some(reset) = meter.resets_at {
        text.push_str(&format!(" · resets in {}", timefmt::countdown(reset - now)));
    }
    Some(Alert { crossed, text })
}

pub unsafe fn refresh(hwnd: HWND) {
    let prefs = PREFS.lock().unwrap().clone();
    if prefs.alerts.is_empty() {
        dismiss(hwnd);
        return;
    }
    let now = timefmt::now();
    let Some((icon, alert)) = NOTIFICATIONS.with_borrow_mut(|notifications| {
        if notifications.active.is_some() { return None; }
        let rows = STATE.lock().unwrap();
        let visible = crate::visible_rows(&rows, &prefs);
        let fresh: Vec<(&str, &[Limit])> = visible.iter()
            .filter(|row| row.updated_at.is_some_and(|at| now.saturating_sub(at) < 24 * 60 * 60))
            .map(|row| (row.id.as_str(), row.limits.as_slice()))
            .collect();
        notifications.fired.retain(|entry| !rearmed(entry, &fresh, now, &prefs.alerts));
        let alert = visible.into_iter().find_map(|row| {
            let at = row.updated_at?;
            row.limits.iter().find_map(|meter|
                candidate(&row.id, &row.name, meter, at, now, &prefs.alerts, &notifications.fired))
        })?;
        notifications.next_id = notifications.next_id.wrapping_add(1);
        Some((notifications.next_id, alert))
    }) else { return };

    if show(hwnd, icon, &alert.text) {
        NOTIFICATIONS.with_borrow_mut(|notifications| {
            notifications.active = Some((icon, alert.crossed[0].0.clone()));
            notifications.fired.extend(alert.crossed);
            let path = providers::browser_data_file("usage-alerts.json");
            let _ = snapshot::write(&path, &json!(notifications.fired));
        });
    }
}

fn icon_data(hwnd: HWND, id: u32) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = id;
    data
}

fn copy_text(target: &mut [u16], text: &str) {
    let mut written = 0;
    for character in text.chars() {
        let end = written + character.len_utf16();
        if end >= target.len() { break; }
        character.encode_utf16(&mut target[written..end]);
        written = end;
    }
}

unsafe fn show(hwnd: HWND, id: u32, text: &str) -> bool {
    let mut data = icon_data(hwnd, id);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = MESSAGE;
    data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    copy_text(&mut data.szTip, "Halo");
    if Shell_NotifyIconW(NIM_ADD, &data) == 0 { return false; }

    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_WARNING | NIIF_RESPECT_QUIET_TIME;
    copy_text(&mut data.szInfoTitle, "Halo");
    copy_text(&mut data.szInfo, text);
    if Shell_NotifyIconW(NIM_MODIFY, &data) != 0 && SetTimer(hwnd, TIMER, TIMEOUT_MS, None) != 0 {
        return true;
    }
    Shell_NotifyIconW(NIM_DELETE, &data);
    false
}

pub unsafe fn dismiss(hwnd: HWND) -> Option<String> {
    let (icon, provider) = NOTIFICATIONS.with_borrow_mut(|notifications| notifications.active.take())?;
    KillTimer(hwnd, TIMER);
    Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd, icon));
    Some(provider)
}

pub unsafe fn callback(hwnd: HWND, icon: u32, event: u32) {
    if !NOTIFICATIONS.with_borrow(|notifications| notifications.active.as_ref().is_some_and(|(id, _)| *id == icon)) {
        return;
    }
    if matches!(event, NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT | NIN_BALLOONUSERCLICK) {
        if let Some(provider) = dismiss(hwnd).filter(|_| event == NIN_BALLOONUSERCLICK) {
            crate::open_provider(&provider);
        }
        refresh(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Reading;

    #[test]
    fn thresholds_fire_in_sequence_and_only_once_in_each_reset_window() {
        let now = 100_000;
        let reset = now + 6000;
        let sample = |percent| Limit::percent("Session", percent, Some(reset));
        let alert = |meter: &Limit, fired: &[Fired]| candidate(
            "claude", "Claude", meter, now - 1, now, &[80, 90], fired,
        );
        assert!(alert(&sample(79.99), &[]).is_none());
        let first = alert(&sample(81.0), &[]).unwrap();
        assert_eq!(first.text, "Claude: 5-hour limit crossed 80% used · resets in 1h 40m");
        let mut fired = read_fired(json!(first.crossed));
        assert!(alert(&sample(89.99), &fired).is_none());
        let second = alert(&sample(90.0), &fired).unwrap();
        assert_eq!(second.crossed, [("claude".into(), "session".into(), Some(reset), Some(90))]);
        fired.extend(second.crossed);
        assert!(alert(&sample(97.0), &fired).is_none());
        assert!(alert(&Limit::percent("5h", 97.0, Some(reset)), &fired).is_none());
        assert!(alert(&Limit::percent("Weekly", 97.0, Some(reset)), &fired).is_some());
        assert!(alert(&Limit::percent("Session", 97.0, Some(reset + 60)), &fired).is_some());
        assert!(alert(&Limit::percent("Session", 99.0, Some(now)), &[]).is_none());
        assert!(candidate("claude", "Claude", &sample(95.0), now - 86400, now, &[90], &[]).is_none());
    }

    #[test]
    fn a_jump_reports_the_highest_threshold_and_records_all_crossed() {
        let meter = Limit::percent("Weekly", 97.0, None);
        let alert = |thresholds: &[u8], fired: &[Fired]| candidate("codex", "Codex", &meter, 120, 120, thresholds, fired);
        let first = alert(&[80, 90, 95, 99], &[]).unwrap();
        assert_eq!(first.text, "Codex: Weekly limit crossed 95% used");
        assert_eq!(first.crossed.iter().map(|entry| entry.3.unwrap()).collect::<Vec<_>>(), [80, 90, 95]);
        assert!(alert(&[80, 90, 95, 99], &read_fired(json!(first.crossed))).is_none());
        assert!(alert(&[], &[]).is_none());
        assert!(alert(&[80, 90], &read_fired(json!([["codex", "Weekly", null]]))).is_none());
    }

    #[test]
    fn counts_and_credits_use_the_reported_max_and_selected_threshold() {
        let mut meter = Limit { label: "Research".into(), reading: Reading::CountLeft(4),
            max: None, resets_at: None };
        let alert = |meter: &Limit| candidate("gemini", "Gemini", meter, 100, 100, &[80, 90], &[]);
        assert!(alert(&meter).is_none());
        meter.max = Some(20.0);
        assert_eq!(alert(&meter).unwrap().crossed[0].3, Some(80));
        meter.reading = Reading::Credits(1.5);
        assert_eq!(alert(&meter).unwrap().crossed[1].3, Some(90));
    }

    #[test]
    fn alerts_without_a_reset_rearm_once_a_fresh_reading_is_back_under_the_threshold() {
        let now = 100_000;
        let entry: Fired = ("openai".into(), pill_windows::key("Credits"), None, Some(90));
        let low = Limit { label: "Credits".into(), reading: Reading::Credits(5.0), max: Some(100.0), resets_at: None };
        let topped = Limit { label: "Credits".into(), reading: Reading::Credits(50.0), max: Some(100.0), resets_at: None };
        assert!(!rearmed(&entry, &[], now, &[90]), "no reading: stay muted");
        assert!(!rearmed(&entry, &[("openai", std::slice::from_ref(&low))], now, &[90]));
        assert!(rearmed(&entry, &[("openai", std::slice::from_ref(&topped))], now, &[90]));
        assert!(!rearmed(&entry, &[("claude", std::slice::from_ref(&topped))], now, &[90]));
        let legacy: Fired = ("openai".into(), pill_windows::key("Credits"), None, None);
        assert!(rearmed(&legacy, &[("openai", std::slice::from_ref(&topped))], now, &[80, 90]));
        let windowed: Fired = ("claude".into(), "session".into(), Some(now + 1), Some(90));
        assert!(!rearmed(&windowed, &[], now, &[90]));
        assert!(rearmed(&windowed, &[], now + 1, &[90]));
    }
}
