//! Usage thresholds and temporary notification-area balloons.

use crate::preferences::Alerts;
use crate::providers::{self, Limit, Reading};
use crate::{snapshot, timefmt, PREFS, STATE};
use serde_json::json;
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const MESSAGE: u32 = WM_APP + 6;
pub const TIMER: usize = 3;
const TIMEOUT_MS: u32 = 60_000;
type MeterKey = (String, String, Option<i64>);

struct Alert {
    key: MeterKey,
    text: String,
}

struct Notifications {
    fired: Vec<MeterKey>,
    active: Option<(u32, String)>,
    next_id: u32,
}

thread_local! {
    static NOTIFICATIONS: RefCell<Notifications> = RefCell::new(Notifications {
        fired: serde_json::from_value(snapshot::read(&providers::browser_data_file("usage-alerts.json"))).unwrap_or_default(),
        active: None,
        next_id: 0,
    });
}

fn threshold(reading: &Limit, setting: Alerts) -> Option<String> {
    let percent = match setting {
        Alerts::Off => return None,
        Alerts::At80 => 80.0,
        Alerts::At90 => 90.0,
    };
    match reading.reading {
        Reading::PercentUsed(used) if used >= percent => Some(format!("{used:.0}% used")),
        Reading::CountLeft(left) if reading.max.is_some_and(|max| (left as f64) * 10.0 < max) => {
            Some(format!("{left} left"))
        }
        Reading::Credits(left) if reading.max.is_some_and(|max| left * 10.0 < max) => {
            Some(format!("{left:.2} left"))
        }
        _ => None,
    }
}

fn meter_label<'a>(id: &str, meter: &'a Limit) -> &'a str {
    if id == "muse" && meter.label.starts_with("Extra tokens") {
        "Extra tokens"
    } else if meter.is_session() {
        "5-hour"
    } else {
        &meter.label
    }
}

/// Keys with a reset time expire with it. Keys without one (credits, balances) re-arm
/// once a current reading of the same meter is back under the threshold.
fn rearmed(key: &MeterKey, rows: &[(&str, &[Limit])], now: i64, setting: Alerts) -> bool {
    let (id, label, reset) = key;
    match reset {
        Some(at) => *at <= now,
        None => rows.iter().any(|(row, limits)| *row == id.as_str() && limits.iter().any(|meter|
            meter_label(row, meter) == label.as_str() && threshold(meter, setting).is_none())),
    }
}

fn candidate(
    id: &str, name: &str, meter: &Limit, sampled_at: i64, now: i64, setting: Alerts, fired: &[MeterKey],
) -> Option<Alert> {
    if now.saturating_sub(sampled_at) >= 24 * 60 * 60 || meter.expired(now) { return None; }
    let usage = threshold(meter, setting)?;
    let label = meter_label(id, meter);
    let key = (id.into(), label.into(), meter.resets_at);
    if fired.contains(&key) { return None; }
    let mut text = format!("{name}: {label} limit {usage}");
    if let Some(reset) = meter.resets_at {
        text.push_str(&format!(" · resets in {}", timefmt::countdown(reset - now)));
    }
    Some(Alert { key, text })
}

pub unsafe fn refresh(hwnd: HWND) {
    let setting = PREFS.lock().unwrap().alerts;
    if setting == Alerts::Off {
        dismiss(hwnd);
        return;
    }
    let now = timefmt::now();
    let Some((icon, alert)) = NOTIFICATIONS.with_borrow_mut(|notifications| {
        if notifications.active.is_some() { return None; }
        let prefs = PREFS.lock().unwrap();
        let rows = STATE.lock().unwrap();
        let visible = crate::visible_rows(&rows, &prefs);
        let fresh: Vec<(&str, &[Limit])> = visible.iter()
            .filter(|row| row.updated_at.is_some_and(|at| now.saturating_sub(at) < 24 * 60 * 60))
            .map(|row| (row.id.as_str(), row.limits.as_slice()))
            .collect();
        notifications.fired.retain(|key| !rearmed(key, &fresh, now, setting));
        let alert = visible.into_iter().find_map(|row| {
            let at = row.updated_at?;
            row.limits.iter().find_map(|meter|
                candidate(&row.id, &row.name, meter, at, now, setting, &notifications.fired))
        })?;
        notifications.next_id = notifications.next_id.wrapping_add(1);
        Some((notifications.next_id, alert))
    }) else { return };

    if show(hwnd, icon, &alert.text) {
        NOTIFICATIONS.with_borrow_mut(|notifications| {
            notifications.active = Some((icon, alert.key.0.clone()));
            notifications.fired.push(alert.key);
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

    #[test]
    fn threshold_crossing_alerts_once_in_each_reset_window() {
        let now = 100_000;
        let sample = |percent, reset| Limit::percent("Session", percent, Some(reset));
        let alert = |meter: &Limit, fired: &[MeterKey]| candidate(
            "claude", "Claude", meter, now - 1, now, Alerts::At90, fired,
        );
        assert!(alert(&sample(89.99, now + 6000), &[]).is_none());
        let first = alert(&sample(90.0, now + 6000), &[]).unwrap();
        assert_eq!(first.text, "Claude: 5-hour limit 90% used · resets in 1h 40m");
        let fired: Vec<MeterKey> = serde_json::from_value(json!([first.key])).unwrap();
        assert!(alert(&sample(97.0, now + 6000), &fired).is_none());
        assert!(alert(&sample(97.0, now + 12000), &fired).is_some());
        assert!(alert(&sample(99.0, now), &[]).is_none());
        assert!(candidate("claude", "Claude", &sample(95.0, now + 6000), now - 86400,
            now, Alerts::At90, &[]).is_none());
    }

    #[test]
    fn counts_and_credits_need_a_max_and_use_strictly_less_than_ten_percent() {
        let mut meter = Limit { label: "Research".into(), reading: Reading::CountLeft(4),
            max: None, resets_at: None };
        assert!(threshold(&meter, Alerts::At80).is_none());
        meter.max = Some(40.0);
        assert!(threshold(&meter, Alerts::At80).is_none());
        meter.reading = Reading::CountLeft(3);
        assert_eq!(threshold(&meter, Alerts::At80).as_deref(), Some("3 left"));
        meter.reading = Reading::Credits(0.25);
        assert!(threshold(&meter, Alerts::At90).is_some());
        assert!(threshold(&meter, Alerts::Off).is_none());
        let percent = Limit::percent("Weekly", 80.0, None);
        assert!(threshold(&percent, Alerts::At80).is_some());
        assert!(threshold(&percent, Alerts::At90).is_none());
    }

    #[test]
    fn alerts_without_a_reset_rearm_once_a_fresh_reading_is_back_under_the_threshold() {
        let now = 100_000;
        let key: MeterKey = ("openai".into(), "Credits".into(), None);
        let low = Limit { label: "Credits".into(), reading: Reading::Credits(1.0), max: Some(100.0), resets_at: None };
        let topped = Limit { label: "Credits".into(), reading: Reading::Credits(50.0), max: Some(100.0), resets_at: None };
        assert!(!rearmed(&key, &[], now, Alerts::At90), "no reading: stay muted");
        assert!(!rearmed(&key, &[("openai", std::slice::from_ref(&low))], now, Alerts::At90));
        assert!(rearmed(&key, &[("openai", std::slice::from_ref(&topped))], now, Alerts::At90));
        assert!(!rearmed(&key, &[("claude", std::slice::from_ref(&topped))], now, Alerts::At90));
        let windowed: MeterKey = ("claude".into(), "5-hour".into(), Some(now + 1));
        assert!(!rearmed(&windowed, &[], now, Alerts::At90));
        assert!(rearmed(&windowed, &[], now + 1, Alerts::At90));
    }
}
