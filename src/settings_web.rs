//! Local, on-demand settings UI. The native widget owns preferences and uses no browser runtime.

use crate::preferences::{self, Preferences, Source};
use crate::providers::{self, catalog};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::process::{Child, Stdio};
use std::ptr::null;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinSock::{WSAPoll, WSAPOLLFD, POLLRDNORM};
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

const MAX_HEADER: u64 = 8 * 1024;
const MAX_BODY: usize = 64 * 1024;
const IDLE: Duration = Duration::from_secs(120);
const TIMEOUT: Duration = Duration::from_secs(2);
const REOPEN_SETTINGS: u8 = 1;
const UPDATE_WIDGET_PREVIEW: u8 = 2;
const MAX_WIDGET_PREVIEW: usize = 256 * 1024;
static OPEN: Mutex<Option<Child>> = Mutex::new(None);
static WIDGET_PREVIEW: Mutex<Value> = Mutex::new(Value::Null);
static MUSE_PORT: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
static SIGNINS: LazyLock<Mutex<HashMap<String, SigninAttempt>>> = LazyLock::new(Default::default);

struct SigninAttempt {
    ticket: String,
    child: Child,
}

pub fn open() -> io::Result<()> {
    let mut open = OPEN.lock().unwrap();
    if let Some(child) = open.as_mut() {
        if child.try_wait()?.is_none() && child.stdin.as_mut().is_some_and(|pipe| pipe.write_all(&[REOPEN_SETTINGS]).is_ok()) {
            return Ok(());
        }
    }
    let mut child = crate::launch::worker("--settings-host")?.stdin(Stdio::piped()).spawn()?;
    if let Some(pipe) = child.stdin.as_mut() {
        send_widget_preview(pipe, &WIDGET_PREVIEW.lock().unwrap())?;
    }
    *open = Some(child);
    Ok(())
}

fn send_widget_preview(pipe: &mut impl Write, preview: &Value) -> io::Result<()> {
    let payload = serde_json::to_vec(preview)?;
    if payload.len() > MAX_WIDGET_PREVIEW {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Widget preview is too large"));
    }
    let mut header = [UPDATE_WIDGET_PREVIEW; 5];
    header[1..].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    pipe.write_all(&header)?;
    pipe.write_all(&payload)
}

pub fn publish_widget_preview(preview: Value) {
    let mut open = OPEN.lock().unwrap();
    let mut latest = WIDGET_PREVIEW.lock().unwrap();
    if *latest == preview { return; }
    *latest = preview;
    if let Some(pipe) = open.as_mut().and_then(|child| child.stdin.as_mut()) {
        let _ = send_widget_preview(pipe, &latest);
    }
}

pub fn close() {
    if let Some(mut child) = OPEN.lock().unwrap().take() {
        drop(child.stdin.take());
        let _ = child.wait();
    }
}

fn new_token() -> io::Result<String> {
    let mut guid = unsafe { std::mem::zeroed::<windows_sys::core::GUID>() };
    if unsafe { CoCreateGuid(&mut guid) } < 0 {
        return Err(io::Error::other("Could not create a Settings token"));
    }
    let tail: String = guid.data4.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{:08x}{:04x}{:04x}{tail}", guid.data1, guid.data2, guid.data3))
}

pub fn run(print_url: bool) -> io::Result<()> {
    let prefix = format!("/{}/", new_token()?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let host = listener.local_addr()?.to_string();
    let url = format!("http://{host}{prefix}");
    if print_url {
        let mut output = io::stdout().lock();
        writeln!(output, "{url}")?;
        output.flush()?;
    } else {
        crate::launch::settings_url(&url)?;
    }
    // Reopen the address on later clicks and receive readings already fetched by the widget.
    std::thread::Builder::new().name("halo-settings-control".into()).stack_size(128 * 1024)
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut command = [0];
            while input.read_exact(&mut command).is_ok() {
                match command[0] {
                    REOPEN_SETTINGS if !print_url => { let _ = crate::launch::settings_url(&url); }
                    UPDATE_WIDGET_PREVIEW => {
                        let mut size = [0; 4];
                        if input.read_exact(&mut size).is_err() { break; }
                        let size = u32::from_le_bytes(size) as usize;
                        if size > MAX_WIDGET_PREVIEW { break; }
                        let mut payload = vec![0; size];
                        if input.read_exact(&mut payload).is_err() { break; }
                        if let Ok(preview) = serde_json::from_slice(&payload) {
                            *WIDGET_PREVIEW.lock().unwrap() = preview;
                        }
                    }
                    _ => (),
                }
            }
            std::process::exit(0);
        })?;
    serve(listener, &host, &prefix, !print_url);
    Ok(())
}

fn serve(listener: TcpListener, host: &str, prefix: &str, launch_apps: bool) {
    let mut alive = Instant::now();
    let mut fd = WSAPOLLFD { fd: listener.as_raw_socket() as _, events: POLLRDNORM, revents: 0 };
    loop {
        let remaining = IDLE.saturating_sub(alive.elapsed());
        if remaining.is_zero() || unsafe { WSAPoll(&mut fd, 1, remaining.as_millis() as i32 + 1) } <= 0 {
            break;
        }
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            // A client that aborts between poll and accept must not end the server.
            Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock) => continue,
            Err(_) => break,
        };
        if let Ok(true) = handle(stream, host, prefix, launch_apps) {
            alive = Instant::now();
        }
    }
}

fn handle(mut stream: TcpStream, host: &str, prefix: &str, launch_apps: bool) -> io::Result<bool> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new(&mut stream);
    let mut headers = String::new();
    {
        let mut head = (&mut reader).take(MAX_HEADER);
        loop {
            let start = headers.len();
            if head.read_line(&mut headers)? == 0 { return Ok(false); }
            if &headers[start..] == "\r\n" { break; }
        }
    }
    let mut lines = headers.split_terminator("\r\n");
    let Some(line) = lines.next() else { return Ok(false) };
    let mut request = line.split_ascii_whitespace();
    let (Some(method), Some(path), Some("HTTP/1.1"), None) =
        (request.next(), request.next(), request.next(), request.next()) else { return Ok(false) };
    let fields: Vec<_> = lines.filter_map(|line| line.split_once(':')).collect();
    let header = |key| {
        let mut values = fields.iter().filter(|(name, _)| name.eq_ignore_ascii_case(key)).map(|(_, value)| value.trim());
        values.next().filter(|_| values.next().is_none())
    };
    let Some(route) = path.strip_prefix(prefix).filter(|_| header("Host") == Some(host)) else {
        let _ = respond(&mut stream, "404 Not Found", "text/plain", b"Settings page not found");
        return Ok(false);
    };
    if method == "POST" {
        let origin = format!("http://{host}");
        let valid = header("Origin") == Some(origin.as_str())
            && header("Content-Type").is_some_and(|t| t.split(';').next() == Some("application/json"));
        let length = header("Content-Length").and_then(|n| n.parse::<usize>().ok());
        let framed = header("Transfer-Encoding").is_none() && matches!(length, Some(1..=MAX_BODY));
        if !valid || !framed {
            if framed {
                // Drain bounded rejected bodies so closing the socket delivers the 403 on Windows.
                let _ = io::copy(&mut (&mut reader).take(length.unwrap_or_default() as u64), &mut io::sink());
            }
            respond(&mut stream, "403 Forbidden", "text/plain", b"Settings request rejected")?;
            return Ok(false);
        }
        let mut body = vec![0; length.unwrap_or_default()];
        reader.read_exact(&mut body)?;
        let (status, output) = match serde_json::from_slice::<Value>(&body) {
            Ok(input) if route == "api/preferences" => update_preferences(input, launch_apps),
            Ok(input) if route == "api/connect" => connect(&input, launch_apps),
            Ok(input) if route == "api/check-usage" => check_usage(&input, launch_apps),
            Ok(input) if route == "api/webview-signin" => webview_signin(&input, launch_apps),
            Ok(input) if route == "api/webview-signout" => webview_signout(&input),
            Ok(input) if route == "api/startup" => update_startup(&input),
            Ok(input) if route == "api/muse-app" && launch_apps => update_muse_app(&input),
            Ok(_) if route == "api/uninstall" => request_uninstall(launch_apps),
            _ => ("400 Bad Request", json!({"error":"Invalid settings request"})),
        };
        json_response(&mut stream, status, &output)?;
        return Ok(true);
    }
    if method != "GET" {
        respond(&mut stream, "405 Method Not Allowed", "text/plain", b"Method not allowed")?;
        return Ok(false);
    }
    match route {
        "" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", include_bytes!("../settings/index.html"))?,
        "settings.css" => respond(&mut stream, "200 OK", "text/css; charset=utf-8", include_bytes!("../settings/settings.css"))?,
        "settings.js" => respond(&mut stream, "200 OK", "text/javascript; charset=utf-8", include_bytes!("../settings/settings.js"))?,
        "halo.png" => respond(&mut stream, "200 OK", "image/png", include_bytes!("../assets/halo.png"))?,
        "brands.png" => respond(&mut stream, "200 OK", "image/png", include_bytes!("../assets/settings-brands.png"))?,
        "brands-white.png" => respond(&mut stream, "200 OK", "image/png", include_bytes!("../assets/settings-brands-white.png"))?,
        "api/state" => json_response(&mut stream, "200 OK", &state())?,
        "api/setup" => json_response(&mut stream, "200 OK", &setup_state())?,
        "api/ping" => respond(&mut stream, "204 No Content", "text/plain", b"")?,
        _ => {
            respond(&mut stream, "404 Not Found", "text/plain", b"Settings page not found")?;
            return Ok(false);
        }
    }
    Ok(true)
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    let cache = if kind == "image/png" && status == "200 OK" { "private, max-age=600" } else { "no-store" };
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
        Connection: close\r\nCache-Control: {cache}\r\nReferrer-Policy: no-referrer\r\n\
        X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; \
        style-src 'self'; img-src 'self'; connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n",
        body.len())?;
    stream.write_all(body)
}

fn json_response(stream: &mut TcpStream, status: &str, body: &Value) -> io::Result<()> {
    respond(stream, status, "application/json; charset=utf-8", body.to_string().as_bytes())
}

fn revision(value: &Value) -> String {
    let mut hasher = DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn state() -> Value {
    muse_port(true);
    let prefs = Preferences::load().to_json();
    let catalog: Vec<_> = providers::all().into_iter().map(|p| {
        let logo = providers::brands::index(p.id());
        let sources: Vec<_> = preferences::sources(p.id()).iter().copied()
            .filter(|mode| *mode != Source::Automatic || providers::has_automatic_usage(p.id()))
            .map(Source::key).collect();
        json!({
            "id": p.id(), "name": p.name(), "group": catalog::group(p.id()),
            "color": preferences::color_hex(p.color()), "sources": sources,
            "logo": logo, "mono_logo": logo.and_then(providers::brands::mono_index), "command": catalog::command(p.id()),
            "url": p.open().url,
            "api_key": providers::accounts::key_name(p.id()),
            "key_page": providers::accounts::key_page(p.id()),
            "api_note": providers::accounts::purpose(p.id()),
            "api_account_id": providers::accounts::account_id_label(p.id()),
            "related_api": providers::accounts::related_api(p.id()),
            "desktop": p.open().app_id.is_some(), "cli": catalog::command(p.id()).is_some(),
        })
    }).collect();
    json!({
        "revision": revision(&prefs), "preferences": prefs, "catalog": catalog,
        "startup": crate::startup_enabled(), "first_run": !Preferences::path().exists(),
        "setup": setup_state(),
    })
}

const BROWSER_PAGES: &[(&str, &str)] = &[
    ("claude", "https://claude.ai/settings/usage"),
    ("codex", "https://chatgpt.com/codex"),
    ("gemini", "https://gemini.google.com/usage"),
    ("muse", "https://muse.ai"),
    ("cursor", "https://cursor.com/dashboard/usage"),
    ("perplexity", "https://www.perplexity.ai/"),
    ("grok", "https://grok.com/"),
    ("le-chat", "https://chat.mistral.ai/"),
    ("kimi", "https://www.kimi.com/membership/subscription?tab=quota"),
];

fn cli_login(id: &str) -> Option<(&'static str, bool)> {
    match id {
        "claude" => Some(("claude auth login", providers::claude::has_login())),
        "codex" => Some(("codex login", providers::codex::has_login())),
        _ => None,
    }
}

pub fn preview_sample(limits: &[providers::Limit], sampled_at: Option<i64>) -> Value {
    use providers::Reading;
    use crate::pill_windows;
    let limits: Vec<_> = limits.iter().map(|limit| {
        let (kind, amount, currency) = match limit.reading {
            Reading::PercentUsed(used) => ("percent", json!((100.0 - used).clamp(0.0, 100.0)), None),
            Reading::CountLeft(left) => ("count", json!(left), None),
            Reading::Credits(credits) => ("credits", json!(credits), None),
            Reading::Balance(currency, cents) => ("balance", json!(cents), Some(currency.code())),
            Reading::Spend(currency, cents) => ("spend", json!(cents), Some(currency.code())),
        };
        let key = pill_windows::key(&limit.label);
        json!({
            "label": limit.label, "session": limit.is_session(), "resets_at": limit.resets_at,
            "kind": kind, "amount": amount, "currency": currency,
            "window": {"key": key, "label": pill_windows::label(&key, &limit.label), "minutes": pill_windows::minutes(&key)},
            "pill_value": crate::ui::pill_value(limit), "used_percent": limit.used_percent(),
        })
    }).collect();
    json!({"sampled_at": sampled_at, "limits": limits})
}

fn muse_port(refresh: bool) -> bool {
    let mut cache = MUSE_PORT.lock().unwrap();
    if refresh || cache.is_none_or(|(checked, _)| checked.elapsed() >= Duration::from_secs(300)) {
        *cache = Some((Instant::now(), crate::muse_app::reachable()));
    }
    cache.is_some_and(|(_, reachable)| reachable)
}

fn setup_state() -> Value {
    let connection = std::fs::read(crate::native_host::connection_path()).ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
    let extension_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|dir| dir.join("extension")));
    let manifest_path = extension_dir.as_ref().map(|dir| dir.join("manifest.json"));
    let extension_present = manifest_path.as_ref().is_some_and(|path| path.is_file());
    let manifest = manifest_path.and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
    let apps = providers::all();
    let mut browser_preview = serde_json::Map::new();
    let readings: serde_json::Map<_, _> = BROWSER_PAGES.iter().map(|&(id, url)| {
        use providers::Provider;
        let sample = match id {
            "gemini" => providers::gemini::Gemini.fetch(),
            "muse" => providers::muse::usage(Source::Browser),
            _ => providers::cached::web(id),
        };
        let timestamp = sample.as_ref().ok().and_then(|usage| usage.sampled_at);
        if let Ok(usage) = sample {
            let mut preview = preview_sample(&usage.limits, usage.sampled_at);
            if id == "claude" {
                preview["current"] = json!(providers::claude::current_browser_reading(&usage, crate::timefmt::now()));
            }
            browser_preview.insert(id.into(), preview);
        }
        let error = (if id == "muse" { providers::muse::sync_error(Source::Browser) }
            else { crate::sync_status::current(id) }).and_then(|error| {
            apps.iter().find(|app| app.id() == id).map(|app| error.message(app.name()))
        });
        (id.to_string(), json!({"url":url, "sampled_at":timestamp, "sync_error":error}))
    }).collect();
    let mut cli = serde_json::Map::new();
    let mut local_signins = serde_json::Map::new();
    let mut local_preview = serde_json::Map::new();
    let samples = WIDGET_PREVIEW.lock().unwrap().clone();
    for id in ["claude", "codex"] {
        let (kind, app) = if id == "claude" { ("claude-code", "Claude Code") } else { ("codex", "Codex") };
        let Some((command, available)) = cli_login(id) else { continue };
        let detected_app = available.then(|| {
            if id == "codex" && crate::launch::desktop_registered(providers::codex::DESKTOP_APP_ID) {
                "Codex desktop"
            } else {
                app
            }
        });
        cli.insert(id.into(), json!({"command":command, "signed_in":available}));
        local_signins.insert(id.into(), json!({"available":available, "kind":kind, "detected_app":detected_app}));
        if available && samples["local"][id].is_object() {
            local_preview.insert(id.into(), samples["local"][id].clone());
        }
    }
    let api: serde_json::Map<_, _> = catalog::SERVICES.iter().filter_map(|app| {
        providers::accounts::key_name(app.id)?;
        Some((app.id.into(), json!(providers::accounts::has_key(app.id))))
    }).collect();
    let prefs = Preferences::load();
    let mut file_preview = serde_json::Map::new();
    let files: serde_json::Map<_, _> = prefs.providers.iter()
        .filter(|(_, app)| app.source == Source::File)
        .map(|(id, _)| {
            let sample = providers::cached::file(id);
            let available = sample.is_ok();
            if let Ok(usage) = sample { file_preview.insert(id.clone(), preview_sample(&usage.limits, usage.sampled_at)); }
            (id.clone(), json!(available))
        })
        .collect();
    let update = prefs.check_for_updates.then(crate::updates::available).flatten()
        .map(|(label, url)| json!({"label": label, "url": url}));
    let muse_sample = providers::muse::usage(Source::MuseApp).ok();
    let muse_preview = muse_sample.as_ref().map(|usage| json!({"muse": preview_sample(&usage.limits, usage.sampled_at)}));
    let muse_error = providers::muse::sync_error(Source::MuseApp).map(|error| error.for_muse_app().message("Muse"));
    let muse_enabled = crate::muse_app::enabled();
    let muse_reachable = muse_port(false);
    let muse_source = providers::muse::automatic_source(muse_enabled, muse_reachable);
    let mut webview = crate::webview::setup();
    let mut webview_preview = serde_json::Map::new();
    for (id, entry) in webview.as_object_mut().unwrap() {
        if let Some(attempt) = SIGNINS.lock().unwrap().get_mut(id) {
            let status = match attempt.child.try_wait() {
                Ok(None) => "pending",
                Ok(Some(exit)) => crate::webview::signin_status(exit.code()),
                Err(_) => "failed",
            };
            entry["signin"] = json!({"ticket": attempt.ticket, "status": status});
        }
        if entry["sync_error"].is_null() {
            if let Ok(usage) = crate::webview::usage(id) {
                webview_preview.insert(id.clone(), preview_sample(&usage.limits, usage.sampled_at));
            }
        }
    }
    json!({
        "extension_folder": extension_dir, "extension_present": extension_present,
        "extension_ids": [crate::native_host::EXTENSION_ID],
        "bundled_extension_version": manifest["version"].as_str(),
        "chrome_version": connection["version"], "checked_at": connection["checked_at"],
        "readings": readings, "cli": cli, "local_signins": local_signins, "api": api, "files": files, "update": update,
        "preview": {"browser": browser_preview, "local": local_preview, "file": file_preview,
            "webview": webview_preview, "muse-app": muse_preview, "api": samples["api"].as_object().cloned().unwrap_or_default()},
        "muse_app": {"enabled": muse_enabled, "reachable": muse_reachable, "automatic": muse_source.key(),
            "sampled_at": muse_sample.and_then(|usage| usage.sampled_at), "sync_error": muse_error},
        "webview": webview,
    })
}

fn parse_update(input: &Value, current: &Value) -> Result<Preferences, (&'static str, Value)> {
    if input["revision"].as_str() != Some(&revision(current)) {
        return Err(("409 Conflict", json!({"error":"Settings changed in another tab. Reload before saving."})));
    }
    let Some(value) = input.get("preferences").filter(|v| v.is_object()) else {
        return Err(("400 Bad Request", json!({"error":"Settings could not be read."})));
    };
    if !value["visible"].as_array().is_some_and(|ids| ids.iter().all(Value::is_string))
        || !value["providers"].is_object() {
        return Err(("400 Bad Request", json!({"error":"The widget apps could not be read."})));
    }
    let updated = Preferences::parse(value.clone(), Value::Null);
    if value["custom"].as_object().is_none_or(|custom| custom.len() != updated.custom.len()) {
        return Err(("400 Bad Request", json!({"error":"Check the name and URL of your custom apps."})));
    }
    Ok(updated)
}

fn update_preferences(input: Value, notify: bool) -> (&'static str, Value) {
    let updated = match parse_update(&input, &Preferences::load().to_json()) {
        Ok(updated) => updated,
        Err(response) => return response,
    };
    if let Err(error) = save_preferences(&updated, notify) { return error; }
    let preferences = updated.to_json();
    ("200 OK", json!({"revision": revision(&preferences), "preferences": preferences}))
}

fn save_preferences(prefs: &Preferences, notify: bool) -> Result<(), (&'static str, Value)> {
    prefs.save().map_err(|_| ("500 Internal Server Error", json!({"error":"Windows could not save Halo settings."})))?;
    if notify { notify_widget(crate::WM_APP_SETTINGS_CHANGED, 0); }
    Ok(())
}

fn notify_widget(message: u32, flag: usize) -> bool {
    unsafe {
        let pill = FindWindowW(crate::wide("HaloPill").as_ptr(), null());
        !pill.is_null() && PostMessageW(pill, message, flag, 0) != 0
    }
}

fn request_uninstall(launch_apps: bool) -> (&'static str, Value) {
    if launch_apps && notify_widget(crate::distribution::WM_UNINSTALL, 0) {
        return ("200 OK", json!({}));
    }
    ("409 Conflict", json!({"error":"Open Settings from the Halo widget to uninstall Halo."}))
}

fn check_usage(input: &Value, notify: bool) -> (&'static str, Value) {
    let id = input["id"].as_str().unwrap_or_default();
    if id == "muse" { muse_port(true); }
    let prefs = Preferences::load();
    let source = preferences::effective_source(id, prefs.provider(id).source);
    let embedded = source == Source::Webview || input["source"] == "webview"
        && crate::webview::session_present(id);
    if notify && embedded {
        if signin_pending(id) { return webview_busy(); }
        if let Err(error) = crate::webview::check_usage(id) {
            return webview_error(error, "Halo could not start the usage check.");
        }
    } else if notify && prefs.enabled(id) && (matches!(source, Source::Local | Source::Api | Source::File | Source::MuseApp)
        || id == "muse" && preferences::allows_muse_app(&prefs)
        || source == Source::Automatic && (cli_login(id).is_some_and(|(_, ready)| ready)
            || providers::accounts::has_key(id))) {
        notify_widget(crate::WM_APP_REFRESH, 1);
    }
    ("200 OK", setup_state())
}

fn webview_signin(input: &Value, launch_apps: bool) -> (&'static str, Value) {
    let id = input["id"].as_str().unwrap_or_default();
    if !crate::webview::supports(id) {
        return ("400 Bad Request", json!({"error":"This app does not support signing in inside Halo."}));
    }
    if !launch_apps { return ("200 OK", json!({"opened": false})); }
    let mut attempts = SIGNINS.lock().unwrap();
    if attempt_pending(attempts.get_mut(id)) { return webview_busy(); }
    let opened = new_token().and_then(|ticket| {
        crate::webview::launch_signin(id).map(|child| SigninAttempt { ticket, child })
    });
    match opened {
        Ok(attempt) => {
            let response = json!({"opened": true, "ticket": attempt.ticket});
            attempts.insert(id.into(), attempt);
            ("200 OK", response)
        }
        Err(error) => webview_error(error, "Halo could not start the sign-in window."),
    }
}

fn attempt_pending(attempt: Option<&mut SigninAttempt>) -> bool {
    attempt.is_some_and(|attempt| matches!(attempt.child.try_wait(), Ok(None)))
}

fn signin_pending(id: &str) -> bool {
    attempt_pending(SIGNINS.lock().unwrap().get_mut(id))
}

fn webview_busy() -> (&'static str, Value) {
    ("409 Conflict", json!({"error":"Close the Halo sign-in window or wait for the usage check, then try again."}))
}

fn webview_error(error: io::Error, fallback: &str) -> (&'static str, Value) {
    if error.kind() == io::ErrorKind::WouldBlock {
        webview_busy()
    } else {
        ("500 Internal Server Error", json!({"error":fallback}))
    }
}

fn webview_signout(input: &Value) -> (&'static str, Value) {
    let id = input["id"].as_str().unwrap_or_default();
    if !crate::webview::supports(id) {
        return ("400 Bad Request", json!({"error":"This app does not support signing in inside Halo."}));
    }
    if signin_pending(id) { return webview_busy(); }
    match crate::webview::sign_out(id) {
        Ok(()) => ("200 OK", setup_state()),
        Err(error) => webview_error(error, "Windows could not delete this app's Halo sign-in data."),
    }
}

fn connect(input: &Value, launch_apps: bool) -> (&'static str, Value) {
    let mut prefs = Preferences::load();
    let old = prefs.to_json();
    if input["revision"].as_str() != Some(&revision(&old)) {
        return ("409 Conflict", json!({"error":"This tab has older settings. Reopen Halo Settings and try again."}));
    }
    let Some(id) = input["id"].as_str().filter(|id| providers::is_builtin(id) || prefs.custom.contains_key(*id)) else {
        return ("400 Bad Request", json!({"error":"Halo could not find that app."}));
    };
    let method = input["method"].as_str().and_then(|key| {
        preferences::sources(id).iter().copied().find(|source| *source != Source::Automatic && source.key() == key)
    });
    let Some(source) = method else {
        return ("400 Bad Request", json!({"error":"That app uses a different connection method."}));
    };
    if source == Source::Webview { return webview_signin(input, launch_apps); }
    if source == Source::Api {
        if let Some(key) = input["key"].as_str() {
            use providers::accounts::KeyError;
            match providers::accounts::save_key(id, key, input["account_id"].as_str()) {
                Ok(()) => {}
                Err(KeyError::Invalid) => return ("400 Bad Request", json!({"error":"Paste a valid API key for this provider."})),
                Err(KeyError::AccountId) => return ("400 Bad Request", json!({"error":"Enter the team ID from your provider’s account page."})),
                Err(KeyError::Storage) => return ("500 Internal Server Error", json!({"error":"Windows could not protect the API key."})),
            }
        } else if !providers::accounts::has_key(id) {
            return ("400 Bad Request", json!({"error":"Paste the API key from the provider’s account page."}));
        }
    }
    if source == Source::File {
        if let Some(value) = input.get("reading") {
            if let Err(error) = providers::cached::save_file(id, value) {
                return if error.kind() == std::io::ErrorKind::InvalidData {
                    ("400 Bad Request", json!({"error":"The JSON file needs at least one valid usage reading."}))
                } else {
                    ("500 Internal Server Error", json!({"error":"Windows could not save the usage file."}))
                };
            }
        }
    }
    if !prefs.enabled(id) { prefs.visible.push(id.into()); }
    prefs.providers.entry(id.into()).or_default().source = source;
    let preferences = prefs.to_json();
    if preferences != old {
        if let Err(error) = save_preferences(&prefs, launch_apps) { return error; }
    }
    let opened = match source {
        Source::Browser => BROWSER_PAGES.iter().find(|(provider, _)| *provider == id)
            .map(|&(_, url)| !launch_apps || crate::launch::setup_chrome(url)),
        Source::Local => cli_login(id).filter(|&(_, signed_in)| !signed_in)
            .map(|(command, _)| !launch_apps || crate::launch::setup_cli(command)),
        _ => None,
    };
    if launch_apps && matches!(source, Source::Local | Source::Api | Source::File | Source::MuseApp) && preferences == old {
        notify_widget(crate::WM_APP_REFRESH, 1);
    }
    ("200 OK", json!({"revision":revision(&preferences), "preferences":preferences, "opened":opened}))
}

fn update_muse_app(input: &Value) -> (&'static str, Value) {
    let Some(enabled) = input["enabled"].as_bool() else {
        return ("400 Bad Request", json!({"error":"Choose whether to read from the Muse app."}));
    };
    if crate::muse_app::set_enabled(enabled).is_err() {
        return ("500 Internal Server Error", json!({"error":"Windows could not change the Muse app setting."}));
    }
    notify_widget(crate::WM_APP_REFRESH, 1);
    ("200 OK", json!({"enabled": crate::muse_app::enabled(), "reachable": muse_port(true)}))
}

fn update_startup(input: &Value) -> (&'static str, Value) {
    let Some(enabled) = input["enabled"].as_bool() else {
        return ("400 Bad Request", json!({"error":"Startup needs an on or off value."}));
    };
    if crate::startup_enabled() != enabled {
        crate::set_startup(enabled);
    }
    if crate::startup_enabled() != enabled {
        return ("500 Internal Server Error", json!({"error":"Windows could not change the startup setting."}));
    }
    ("200 OK", json!({"startup": enabled}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(request: impl FnOnce(&str) -> String) -> String {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let host = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(host).unwrap();
        client.set_read_timeout(Some(TIMEOUT)).unwrap();
        let runner = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle(stream, &host.to_string(), "/test-session/", false).unwrap();
        });
        client.write_all(request(&host.to_string()).as_bytes()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        runner.join().unwrap();
        response
    }

    #[test]
    fn validates_edits_without_overwriting_a_newer_revision() {
        let original = Preferences::default().to_json();
        let mut changed = original.clone();
        changed["visible"] = json!(["muse", "gemini", "local-qa"]);
        changed["layout"] = json!("compact");
        changed["providers"]["gemini"] = json!({"color":"#286EB8", "click":"browser", "source":"file"});
        changed["custom"]["local-qa"] = json!({"name":"QA custom app", "url":"https://example.com/"});
        let update = json!({"revision": revision(&original), "preferences": changed});
        let saved = parse_update(&update, &original).unwrap().to_json();
        assert_eq!(saved, changed);
        assert_eq!(parse_update(&update, &saved).err().unwrap().0, "409 Conflict");
        let mut invalid = update;
        invalid["preferences"]["custom"]["local-qa"]["url"] = json!("file:///C:/example");
        assert_eq!(parse_update(&invalid, &original).err().unwrap().0, "400 Bad Request");
    }

    #[test]
    fn serves_the_page_and_rejects_wrong_session_or_cross_origin_writes() {
        let page = exchange(|host| format!("GET /test-session/ HTTP/1.1\r\nHost: {host}\r\n\r\n"));
        assert!(page.starts_with("HTTP/1.1 200 OK"));
        assert!(page.contains("Content-Security-Policy:"));
        assert!(page.contains("<title>Halo Settings</title>"));
        let other = exchange(|host| format!("GET /other-session/ HTTP/1.1\r\nHost: {host}\r\n\r\n"));
        assert!(other.starts_with("HTTP/1.1 404 Not Found"));
        let cross_origin = exchange(|host| format!(
            "POST /test-session/api/preferences HTTP/1.1\r\nHost: {host}\r\nOrigin: https://example.org\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"));
        assert!(cross_origin.starts_with("HTTP/1.1 403 Forbidden"));
    }
}
