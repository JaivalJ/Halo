//! Local, on-demand settings UI. The native widget owns preferences and uses no browser runtime.

use crate::preferences::{self, Preferences, Source};
use crate::providers::{self, catalog};
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::process::{Child, Stdio};
use std::ptr::null;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinSock::{WSAPoll, WSAPOLLFD, POLLRDNORM};
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

const MAX_HEADER: u64 = 8 * 1024;
const MAX_BODY: usize = 64 * 1024;
const IDLE: Duration = Duration::from_secs(120);
const TIMEOUT: Duration = Duration::from_secs(2);
static OPEN: Mutex<Option<Child>> = Mutex::new(None);

pub fn open() -> io::Result<()> {
    let mut open = OPEN.lock().unwrap();
    if let Some(child) = open.as_mut() {
        if child.try_wait()?.is_none() && child.stdin.as_mut().is_some_and(|pipe| pipe.write_all(&[1]).is_ok()) {
            return Ok(());
        }
    }
    *open = Some(crate::launch::worker("--settings-host")?.stdin(Stdio::piped()).spawn()?);
    Ok(())
}

pub fn run(print_url: bool) -> io::Result<()> {
    let mut guid = unsafe { std::mem::zeroed::<windows_sys::core::GUID>() };
    if unsafe { CoCreateGuid(&mut guid) } < 0 {
        return Err(io::Error::other("Could not create the settings address"));
    }
    let tail: String = guid.data4.iter().map(|byte| format!("{byte:02x}")).collect();
    let prefix = format!("/{:08x}{:04x}{:04x}{tail}/", guid.data1, guid.data2, guid.data3);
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
    // Reopen the address on later clicks. The pipe closes if the widget exits.
    std::thread::Builder::new().name("halo-settings-control".into()).stack_size(128 * 1024)
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut command = [0];
            while input.read_exact(&mut command).is_ok() {
                if command[0] == 1 && !print_url {
                    let _ = crate::launch::settings_url(&url);
                }
            }
            std::process::exit(0);
        })?;
    serve(listener, &host, &prefix);
    Ok(())
}

fn serve(listener: TcpListener, host: &str, prefix: &str) {
    let mut alive = Instant::now();
    let mut fd = WSAPOLLFD { fd: listener.as_raw_socket() as _, events: POLLRDNORM, revents: 0 };
    loop {
        let remaining = IDLE.saturating_sub(alive.elapsed());
        if remaining.is_zero() || unsafe { WSAPoll(&mut fd, 1, remaining.as_millis() as i32 + 1) } <= 0 {
            break;
        }
        let Ok((stream, _)) = listener.accept() else { break };
        if let Ok(true) = handle(stream, host, prefix) {
            alive = Instant::now();
        }
    }
}

fn handle(mut stream: TcpStream, host: &str, prefix: &str) -> io::Result<bool> {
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
        if !valid || header("Transfer-Encoding").is_some() || !matches!(length, Some(1..=MAX_BODY)) {
            respond(&mut stream, "403 Forbidden", "text/plain", b"Settings request rejected")?;
            return Ok(false);
        }
        let mut body = vec![0; length.unwrap_or_default()];
        reader.read_exact(&mut body)?;
        let (status, output) = match serde_json::from_slice::<Value>(&body) {
            Ok(input) if route == "api/preferences" => update_preferences(input),
            Ok(input) if route == "api/startup" => update_startup(&input),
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
        "api/state" => json_response(&mut stream, "200 OK", &state())?,
        "api/setup" => json_response(&mut stream, "200 OK", &setup_state())?,
        "api/ping" => respond(&mut stream, "204 No Content", "text/plain", b"")?,
        _ => {
            if let Some(logo) = route.strip_prefix("logos/").and_then(|name| name.strip_suffix(".png")).and_then(providers::brands::logo) {
                respond(&mut stream, "200 OK", "image/png", logo)?;
            } else {
                respond(&mut stream, "404 Not Found", "text/plain", b"Settings page not found")?;
                return Ok(false);
            }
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
    let prefs = Preferences::load().to_json();
    let catalog: Vec<_> = providers::all().into_iter().map(|p| {
        let sources: Vec<_> = preferences::sources(p.id()).iter().copied()
            .filter(|mode| *mode != Source::Automatic || providers::has_automatic_usage(p.id()))
            .map(Source::key).collect();
        json!({
            "id": p.id(), "name": p.name(), "group": catalog::group(p.id()),
            "color": preferences::color_hex(p.color()), "sources": sources,
            "api_key": providers::accounts::key_name(p.id()),
            "desktop": p.open().app_id.is_some(), "cli": catalog::command(p.id()).is_some(),
        })
    }).collect();
    json!({
        "revision": revision(&prefs), "preferences": prefs, "catalog": catalog,
        "startup": crate::startup_enabled(), "first_run": !Preferences::path().exists(),
        "setup": setup_state(),
    })
}

fn setup_state() -> Value {
    let connection = std::fs::read(crate::native_host::connection_path()).ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
    let extension_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|dir| dir.join("extension")));
    let extension_present = extension_dir.as_ref().is_some_and(|dir| dir.join("manifest.json").is_file());
    let setup_urls = [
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
    let readings: serde_json::Map<_, _> = setup_urls.into_iter().map(|(id, url)| {
        use providers::Provider;
        let sample = match id {
            "gemini" => providers::gemini::Gemini.fetch(),
            "muse" => providers::muse::Muse.fetch(),
            _ => providers::cached::web(id),
        };
        let timestamp = sample.ok().and_then(|usage| usage.sampled_at);
        (id.to_string(), json!({"url":url, "sampled_at":timestamp}))
    }).collect();
    json!({
        "extension_folder": extension_dir, "extension_present": extension_present,
        "chrome_version": connection["version"], "checked_at": connection["checked_at"],
        "readings": readings,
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

fn update_preferences(input: Value) -> (&'static str, Value) {
    let updated = match parse_update(&input, &Preferences::load().to_json()) {
        Ok(updated) => updated,
        Err(response) => return response,
    };
    if updated.save().is_err() {
        return ("500 Internal Server Error", json!({"error":"Windows could not save Halo settings."}));
    }
    unsafe {
        let pill = FindWindowW(crate::wide("HaloPill").as_ptr(), null());
        if !pill.is_null() {
            PostMessageW(pill, crate::WM_APP_SETTINGS_CHANGED, 0, 0);
        }
    }
    let preferences = updated.to_json();
    ("200 OK", json!({"revision": revision(&preferences), "preferences": preferences}))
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
            handle(stream, &host.to_string(), "/test-session/").unwrap();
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
