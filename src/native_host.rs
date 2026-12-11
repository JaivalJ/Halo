//! Chrome native messaging host for Halo's browser extension (`extension/`).
//!
//! Chrome starts this same exe with the extension's origin as the first argument and sends one
//! length-prefixed JSON message on stdin. We save the expected usage fields under
//! %APPDATA%\Halo, nudge the running widget to refresh, and exit.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::ptr::null_mut;

use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};

pub const HOST_NAME: &str = "com.halo.muse";
/// Fixed by the "key" in extension/manifest.json.
pub const EXTENSION_ID: &str = "iniinbobdkokjobaopkenhoedkmcbicb";
/// Set this to the assigned Chrome Web Store ID after creating the listing. See docs/WEBSTORE.md.
pub const WEB_STORE_EXTENSION_ID: Option<&str> = None;
pub const REGISTRY_KEY: &str = r"Software\Google\Chrome\NativeMessagingHosts\com.halo.muse";

pub fn extension_ids(store: Option<&str>) -> impl Iterator<Item = &str> {
    store.filter(|id| *id != EXTENSION_ID).into_iter().chain([EXTENSION_ID])
}

pub fn manifest_path() -> std::path::PathBuf {
    crate::providers::browser_data_file(&format!("{HOST_NAME}.json"))
}

pub fn connection_path() -> std::path::PathBuf {
    crate::providers::browser_data_file("chrome-connection.json")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// True when Chrome launched us as the native messaging host.
pub fn is_host_launch() -> bool {
    std::env::args().nth(1).is_some_and(|a| a.starts_with("chrome-extension://"))
}

pub fn run() {
    let mut stdin = std::io::stdin().lock();
    let mut len = [0u8; 4];
    if stdin.read_exact(&mut len).is_err() {
        return;
    }
    let n = u32::from_le_bytes(len) as usize;
    if n > 64 * 1024 {
        return;
    }
    let mut buf = vec![0u8; n];
    if stdin.read_exact(&mut buf).is_err() {
        return;
    }
    let reply = serde_json::to_vec(&handle(&buf)).unwrap_or_default();
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(&(reply.len() as u32).to_le_bytes());
    let _ = out.write_all(&reply);
    let _ = out.flush();
}

fn handle(buf: &[u8]) -> Value {
    let Ok(value) = serde_json::from_slice::<Value>(buf) else { return json!({"ok": false}) };
    if value["action"].as_str() == Some("connection-check") {
        let version = value["version"].as_str().filter(|version|
            !version.is_empty() && version.len() <= 24
                && version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())));
        let ok = version.is_some_and(|version| write_snapshot(connection_path(), json!({
            "version": version, "checked_at": crate::timefmt::now(),
        })));
        return json!({"ok": ok});
    }
    if value["action"].as_str() == Some("usage-enabled") {
        let id = value["provider"].as_str().unwrap_or_default();
        return json!({"ok": crate::preferences::allows_browser(id, &crate::preferences::Preferences::load())});
    }
    json!({"ok": save(&value)})
}

fn save(v: &Value) -> bool {
    if let Some(event) = v["chat_event"].as_str() {
        return forward_chat_event(event, v);
    }
    if v.get("error").is_some() {
        let Some(id) = v["provider"].as_str() else { return false };
        if !crate::preferences::allows_browser(id, &crate::preferences::Preferences::load()) { return false; }
        let Some(error) = crate::sync_status::failure(v) else { return false };
        return save_usage(crate::sync_status::path(id), error, true);
    }
    if v["action"].as_str() == Some("web-usage") {
        let id = v["provider"].as_str().unwrap_or_default();
        if !crate::providers::has_web_usage(id)
            || !crate::preferences::allows_browser(id, &crate::preferences::Preferences::load()) {
            return false;
        }
        let Some(data) = crate::providers::cached::snapshot(v) else { return false };
        return save_usage(crate::providers::cached::web_path(id), data, false);
    }
    if v["provider"].as_str() == Some("gemini") {
        if !crate::preferences::allows_browser("gemini", &crate::preferences::Preferences::load()) { return false; }
        let Some(data) = crate::providers::gemini::snapshot(v) else { return false };
        return save_usage(crate::providers::gemini::data_file(), data, false);
    }
    if !crate::preferences::allows_browser("muse", &crate::preferences::Preferences::load()) { return false; }
    let percent = |k: &str| v[k].as_f64().filter(|x| x.is_finite() && (0.0..=100.0).contains(x));
    let label = |k: &str| {
        v[k].as_str()
            .filter(|s| s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || " .,".contains(c)))
            .map(String::from)
    };
    if percent("weekly_used_percent").is_none() && percent("extra_used_percent").is_none() {
        return false;
    }
    let data = json!({
        "updated_at": crate::timefmt::now(),
        "plan": label("plan"),
        "weekly_used_percent": percent("weekly_used_percent"),
        "weekly_resets_at": v["weekly_resets_at"].as_i64(),
        "extra_used_percent": percent("extra_used_percent"),
        "extra_left": label("extra_left"),
    });

    save_usage(crate::providers::muse::data_file(), data, false)
}

fn write_snapshot(path: std::path::PathBuf, data: Value) -> bool {
    crate::snapshot::write(&path, &data).is_ok()
}

fn save_usage(path: std::path::PathBuf, data: Value, failed: bool) -> bool {
    if crate::sync_status::save(&path, data, failed).is_err() { return false; }
    // Tell the widget (if running) to refresh now instead of waiting for its next poll.
    unsafe {
        let pill = FindWindowW(wide("HaloPill").as_ptr(), std::ptr::null());
        if !pill.is_null() {
            PostMessageW(pill, crate::WM_APP_REFRESH, 0, 0);
        }
    }
    true
}

/// Atlas finished a reply while Muse was in the background ("done"), or you looked at Muse
/// ("seen"). Handed to the running widget like a CLI hook event.
fn forward_chat_event(event: &str, v: &Value) -> bool {
    let event = match event {
        "done" => "app-done",
        "seen" => "app-seen",
        _ => return false,
    };
    let label: String = v["label"]
        .as_str()
        .unwrap_or("Reply ready")
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let msg = json!({
        "provider": "muse",
        "event": event,
        "session": format!("muse:{}", crate::timefmt::now()),
        "folder": if label.trim().is_empty() { "Reply ready".to_string() } else { label },
    })
    .to_string();
    unsafe {
        let pill = FindWindowW(wide("HaloPill").as_ptr(), std::ptr::null());
        if pill.is_null() {
            return false;
        }
        let cds = COPYDATASTRUCT { dwData: crate::activity::COPYDATA_TAG, cbData: msg.len() as u32, lpData: msg.as_ptr() as *mut _ };
        let mut result = 0;
        SendMessageTimeoutW(pill, WM_COPYDATA, 0, &cds as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut result);
    }
    true
}

/// Register this exe with Chrome as the host (per user, no admin). Run on every widget start
/// so it keeps pointing at the right exe even if the folder moves.
pub fn register() {
    let Ok(exe) = std::env::current_exe() else { return };
    let manifest_path = manifest_path();
    if let Some(dir) = manifest_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let manifest = host_manifest(&exe, WEB_STORE_EXTENSION_ID);
    if std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap_or_default()).is_err() {
        return;
    }

    unsafe {
        let mut key: HKEY = null_mut();
        let sub = wide(REGISTRY_KEY);
        if RegCreateKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, null_mut(), 0, KEY_SET_VALUE, null_mut(), &mut key, null_mut()) != 0 {
            return;
        }
        let value = wide(&manifest_path.display().to_string());
        RegSetValueExW(key, null_mut(), 0, REG_SZ, value.as_ptr() as *const u8, (value.len() * 2) as u32);
        RegCloseKey(key);
    }
}

fn host_manifest(exe: &std::path::Path, store: Option<&str>) -> Value {
    json!({
        "name": HOST_NAME,
        "description": "Halo widget",
        "path": exe,
        "type": "stdio",
        "allowed_origins": extension_ids(store).map(|id| format!("chrome-extension://{id}/")).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_accepts_web_store_and_unpacked_extensions() {
        let exe = std::path::Path::new(r"C:\Halo\Halo.exe");
        let web_store = "abcdefghijklmnopabcdefghijklmnop";
        assert_eq!(host_manifest(exe, Some(web_store))["allowed_origins"], json!([
            format!("chrome-extension://{web_store}/"), format!("chrome-extension://{EXTENSION_ID}/"),
        ]));
        assert_eq!(host_manifest(exe, None)["allowed_origins"], json!([format!("chrome-extension://{EXTENSION_ID}/")]));
    }
}
