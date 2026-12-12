//! Per-provider WebView2 sessions. Only the worker entry points create a browser.

mod window;

use crate::{distribution, launch, native_host, providers, snapshot, sync_status};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub const RUNTIME_DOWNLOAD: &str = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download";
pub const GOOGLE_SIGNIN: &str = "Google sign-in isn't available in this window. Sign in with email, or use the Chrome extension instead.";

#[derive(Clone, Copy)]
struct Site {
    id: &'static str,
    name: &'static str,
    origin: &'static str,
    alternate_origin: Option<&'static str>,
    signin_origins: &'static [&'static str],
    probe: &'static str,
    decode: fn(&Value) -> Option<Value>,
}

const SITES: &[Site] = &[
    Site { id: "perplexity", name: "Perplexity", origin: "https://www.perplexity.ai",
        alternate_origin: None, signin_origins: &[], probe: include_str!("webview/perplexity.js"), decode: perplexity },
    Site { id: "grok", name: "Grok", origin: "https://grok.com",
        alternate_origin: None, signin_origins: &["https://accounts.x.ai", "https://auth.x.ai",
            "https://accounts.spacexsi.com", "https://auth.grok.com"],
        probe: include_str!("webview/grok.js"), decode: providers::cached::snapshot },
    Site { id: "le-chat", name: "Mistral Le Chat", origin: "https://chat.mistral.ai",
        alternate_origin: None, signin_origins: &["https://auth.mistral.ai", "https://v2.auth.mistral.ai"],
        probe: include_str!("webview/le-chat.js"), decode: providers::cached::snapshot },
    Site { id: "cursor", name: "Cursor", origin: "https://cursor.com",
        alternate_origin: Some("https://www.cursor.com"), signin_origins: &["https://authenticator.cursor.sh"],
        probe: include_str!("webview/cursor.js"), decode: providers::cached::snapshot },
];

fn site(id: &str) -> Option<&'static Site> {
    SITES.iter().find(|site| site.id == id)
}

pub fn supports(id: &str) -> bool { site(id).is_some() }

pub fn data_folder(local: &Path) -> PathBuf { local.join("Halo").join("WebView2") }

fn provider_folder(id: &str) -> io::Result<PathBuf> {
    if !supports(id) { return Err(io::ErrorKind::InvalidInput.into()); }
    let root = data_folder(&distribution::absolute_env("LOCALAPPDATA")?);
    let folder = root.join(id);
    for path in [root.parent().unwrap(), &root, &folder] {
        distribution::check_directory(path)?;
    }
    Ok(folder)
}

fn active_profile(folder: &Path) -> Option<&'static str> {
    match snapshot::read(&folder.join("session.json"))["profile"].as_str()? {
        "session-a" => Some("session-a"),
        "session-b" => Some("session-b"),
        _ => None,
    }.filter(|name| distribution::check_directory(&folder.join(name)).is_ok() && folder.join(name).is_dir())
}

pub fn session_present(id: &str) -> bool {
    provider_folder(id).ok().and_then(|folder| active_profile(&folder)).is_some()
}

pub fn automatic_ready(id: &str) -> bool {
    session_present(id) && sync_error(&reading(id)) != Some(sync_status::Error::SignedOut)
}

fn reading_path(folder: &Path, id: &str) -> PathBuf {
    let dir = active_profile(folder).map_or_else(|| folder.to_path_buf(), |name| folder.join(name));
    dir.join(format!("web-{id}.json"))
}

pub fn reading(id: &str) -> Value {
    provider_folder(id).map(|folder| snapshot::read(&reading_path(&folder, id))).unwrap_or_default()
}

pub fn usage(id: &str) -> Result<providers::Usage, String> {
    providers::cached::web_sample(&reading(id)).ok_or_else(|| "Sign in inside Halo to read usage".into())
}

pub fn sync_error(data: &Value) -> Option<sync_status::Error> {
    sync_status::Error::parse(&data["sync_error"]["error"])
}

pub fn setup() -> Value {
    Value::Object(SITES.iter().map(|site| {
        let id = site.id;
        let data = reading(id);
        (id.into(), json!({
            "session_present": session_present(id),
            "sampled_at": providers::cached::web_sample(&data).and_then(|sample| sample.sampled_at),
            "sync_error": data["sync_error"]["error"],
            "runtime_download_url": RUNTIME_DOWNLOAD,
            "google_signin_message": GOOGLE_SIGNIN,
        }))
    }).collect())
}

pub fn launch_signin(id: &str) -> io::Result<Child> {
    drop(SessionLock::acquire(id)?);
    launch::worker("--webview-signin")?.args([id, "--settings"]).spawn()
}

pub fn launch_poll(id: &str) -> io::Result<()> {
    launch::worker("--webview-poll")?.args([id, "--scheduled"]).spawn().map(drop)
}

pub fn check_usage(id: &str) -> io::Result<()> {
    drop(SessionLock::acquire(id)?);
    launch::worker("--webview-poll")?.arg(id).spawn().map(drop)
}

// Serialize sign-in, polling, and sign-out so a worker cannot repopulate a deleted session.
pub(crate) struct SessionLock(HANDLE);

impl SessionLock {
    pub(crate) fn acquire_all() -> io::Result<Vec<Self>> {
        SITES.iter().map(|site| Self::acquire(site.id)).collect()
    }

    fn acquire(id: &str) -> io::Result<Self> {
        unsafe {
            let handle = CreateMutexW(null(), 0, crate::wide(&format!("Local\\Halo.WebView2.{id}")).as_ptr());
            if handle.is_null() { return Err(io::Error::last_os_error()); }
            match WaitForSingleObject(handle, 0) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
                result => {
                    let error = if result == WAIT_TIMEOUT { io::ErrorKind::WouldBlock.into() } else { io::Error::last_os_error() };
                    CloseHandle(handle);
                    Err(error)
                }
            }
        }
    }
}

impl Drop for SessionLock {
    fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } }
}

fn delete_folder(path: &Path) -> io::Result<()> {
    distribution::check_directory(path)?;
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub fn sign_out(id: &str) -> io::Result<()> {
    let _lock = SessionLock::acquire(id)?;
    delete_folder(&provider_folder(id)?)?;
    native_host::notify_usage_changed();
    Ok(())
}

#[repr(i32)]
enum SigninResult {
    Connected = 0,
    Cancelled = 1,
    MissingRuntime = 2,
    MissingLoader = 3,
    Busy = 4,
    Failed = 5,
}

pub fn signin_status(code: Option<i32>) -> &'static str {
    match code {
        Some(0) => "connected",
        Some(1) => "cancelled",
        Some(2) => "runtime_missing",
        Some(3) => "loader_missing",
        Some(4) => "busy",
        _ => "failed",
    }
}

pub fn signin(id: &str, from_settings: bool) -> i32 {
    let Some(site) = site(id) else { return SigninResult::Failed as i32 };
    let result = (|| {
        let _lock = SessionLock::acquire(id)?;
        let folder = provider_folder(id)?;
        let active = active_profile(&folder);
        let name = if active == Some("session-a") { "session-b" } else { "session-a" };
        let candidate = folder.join(name);
        delete_folder(&candidate)?;
        let outcome = window::run(site, &candidate, true);
        if let window::Outcome::Reading(reading) = outcome {
            let save = snapshot::write(&candidate.join(format!("web-{id}.json")), &reading)
                .and_then(|()| snapshot::write(&folder.join("session.json"), &json!({"profile": name})));
            if let Err(error) = save {
                clean_candidate(&candidate)?;
                return Err(error);
            }
            if let Some(previous) = active { let _ = delete_folder(&folder.join(previous)); }
            native_host::notify_usage_changed();
            return Ok(SigninResult::Connected);
        }
        clean_candidate(&candidate)?;
        Ok(match outcome {
            window::Outcome::MissingRuntime => SigninResult::MissingRuntime,
            window::Outcome::MissingLoader => SigninResult::MissingLoader,
            window::Outcome::Cancelled => SigninResult::Cancelled,
            _ => SigninResult::Failed,
        })
    })();
    let result = match result {
        Ok(result) => result,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => SigninResult::Busy,
        Err(_) => SigninResult::Failed,
    };
    if !from_settings {
        match result {
            SigninResult::Connected => launch::message(&format!("Signed in to {}. Halo can now read your usage.", site.name)),
            SigninResult::MissingRuntime => window::runtime_help(),
            SigninResult::MissingLoader => launch::message("Halo could not load WebView2Loader.dll. Place the SDK loader beside Halo.exe and try again."),
            SigninResult::Busy => launch::message("Halo is already using this sign-in. Close the sign-in window or wait for the usage check, then try again."),
            SigninResult::Failed => launch::message(&format!("Halo could not read the {} sign-in. Try again from Halo Settings.", site.name)),
            SigninResult::Cancelled => (),
        }
    }
    result as i32
}

fn clean_candidate(path: &Path) -> io::Result<()> {
    // The WebView2 browser process can still be closing its profile files after the controller closes.
    for _ in 0..10 {
        match delete_folder(path) {
            Ok(()) => return Ok(()),
            Err(_) => std::thread::sleep(Duration::from_millis(150)),
        }
    }
    delete_folder(path)
}

pub fn poll(id: &str, scheduled: bool) {
    let Some(site) = site(id) else { return };
    let (Ok(_lock), Ok(folder)) = (SessionLock::acquire(id), provider_folder(id)) else { return };
    if scheduled {
        let prefs = crate::preferences::Preferences::load();
        if !prefs.enabled(id) || crate::preferences::effective_source(id, prefs.provider(id).source) != crate::preferences::Source::Webview {
            return;
        }
    }
    let outcome = match active_profile(&folder) {
        Some(name) => window::run(site, &folder.join(name), false),
        None => window::Outcome::Failure("signed_out", "authentication"),
    };
    let path = reading_path(&folder, id);
    let (error, detail) = match outcome {
        window::Outcome::Reading(reading) => {
            native_host::save_usage(path, reading, false);
            return;
        }
        window::Outcome::Failure(error, detail) => (error, detail),
        _ => ("unreadable", "request_failed"),
    };
    if let Some(data) = sync_status::failure(&json!({"error": error, "detail": detail})) {
        native_host::save_usage(path, data, true);
    }
}

fn perplexity(data: &Value) -> Option<Value> {
    let mut limits = Vec::new();
    let mut add = |label, value: &Value| {
        // Match Number.isSafeInteger, including JSON numbers written as decimals or exponents.
        if let Some(count) = value.as_f64().filter(|&n| (0.0..=9_007_199_254_740_991.0).contains(&n) && n.fract() == 0.0) {
            limits.push(json!({"label": label, "remaining": count as u64}));
        }
    };
    for (key, label) in [
        ("remaining_pro", "Pro search"), ("remaining_research", "Deep Research"),
        ("remaining_labs", "Labs"), ("remaining_agentic_research", "Agentic research"),
    ] {
        add(label, &data[key]);
    }
    let free = [&data["free_queries"]["remaining_detail"]["remaining"], &data["free_queries"]["remaining"], &data["remaining_free"]];
    if let Some(value) = free.into_iter().find(|value| !value.is_null()) {
        add("Free queries", value);
    }
    providers::cached::snapshot(&json!({"limits": limits}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_extension_perplexity_fixture() {
        let fixture: Value = serde_json::from_str(include_str!("../tests/fixtures/perplexity.json")).unwrap();
        let sample = perplexity(&fixture["response"]).unwrap();
        let expected = providers::cached::snapshot(&json!({"limits": fixture["limits"]})).unwrap();
        assert_eq!(sample["limits"], expected["limits"]);
    }

    #[test]
    fn decodes_shared_grok_mistral_and_cursor_fixtures() {
        let fixtures: Value = serde_json::from_str(include_str!("../tests/fixtures/webview-usage.json")).unwrap();
        for (id, key) in [("grok", "grok"), ("le-chat", "le-chat"), ("cursor", "cursor"), ("cursor", "cursor-summary")] {
            let site = site(id).unwrap();
            let quota = &fixtures[key]["quota"];
            let data = (site.decode)(quota).unwrap();
            let sample = providers::cached::web_sample(&data).unwrap();
            assert_eq!(sample.plan.as_deref(), quota["plan"].as_str(), "{key}");
            let limits = quota["limits"].as_array().unwrap();
            assert_eq!(sample.limits.len(), limits.len(), "{key}");
            for (limit, expected) in data["limits"].as_array().unwrap().iter().zip(limits) {
                assert_eq!(limit["label"], expected["label"], "{key}");
                assert_eq!(limit["resets_at"], expected["resets_at"], "{key}");
                assert_eq!(limit["remaining"], expected["remaining"], "{key}");
                for field in ["max", "used_percent"] {
                    assert_eq!(limit[field].as_f64(), expected[field].as_f64(), "{key}.{field}");
                }
            }
        }
    }

    #[test]
    fn decodes_safe_integer_counts_and_uses_nullish_free_query_fallback() {
        let data = json!({"remaining_pro": 9_007_199_254_740_992_u64, "remaining_labs": 1.5,
            "remaining_agentic_research": 2.0, "remaining_free": 8, "free_queries": {"remaining": 0}});
        let sample = perplexity(&data).unwrap();
        assert_eq!(sample["limits"][0]["remaining"], 2);
        assert_eq!(sample["limits"][1]["remaining"], 0);
        assert!(perplexity(&json!({"free_queries":{"remaining":"bad"}, "remaining_free":5})).is_none());
    }
}
