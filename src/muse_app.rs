//! Collects usage from the signed-in Muse Windows app through its loopback WebView2 endpoint.

#[path = "muse_app_policy.rs"]
mod policy;

use crate::{http, native_host, preferences::{self, Preferences, Source}};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const PORT: u16 = 9333;
const ORIGIN: &str = "https://muse.ai";
const BINDING: &str = "__haloMuseDesktopEvent";
const COLLECTOR: &str = "__haloMuseDesktopCollector";
const SCRIPT: &str = include_str!("../extension/page.js");
static RUNNING: AtomicBool = AtomicBool::new(false);
static CONNECTED: AtomicBool = AtomicBool::new(false);

pub use policy::{enabled, set_enabled};

pub fn reachable() -> bool {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, PORT);
    TcpStream::connect_timeout(&address.into(), Duration::from_millis(150)).is_ok()
}

pub fn connected() -> bool {
    CONNECTED.load(Relaxed) && enabled()
}

fn allowed() -> bool {
    enabled() && preferences::allows_muse_app(&Preferences::load())
}

pub fn start_if_enabled(prefs: &Preferences) {
    if !preferences::allows_muse_app(prefs) || !enabled() || RUNNING.swap(true, Relaxed) { return; }
    if std::thread::Builder::new().name("halo-muse".into()).stack_size(256 * 1024)
        .spawn(|| {
            let mut delay = 1;
            while allowed() {
                let _ = collect();
                if CONNECTED.swap(false, Relaxed) {
                    native_host::notify_usage_changed();
                    delay = 1;
                }
                if !allowed() { break; }
                std::thread::sleep(Duration::from_secs(delay));
                delay = (delay * 2).min(30);
            }
            RUNNING.store(false, Relaxed);
            // Settings can switch sources while the worker exits.
            start_if_enabled(&Preferences::load());
        }).is_err() {
        RUNNING.store(false, Relaxed);
    }
}

fn target_path(target: &Value) -> Option<&str> {
    if target["type"] != "page" { return None; }
    if !muse_url(target["url"].as_str()?) { return None; }
    let path = target["webSocketDebuggerUrl"].as_str()?.strip_prefix("ws://127.0.0.1:9333")?;
    let id = path.strip_prefix("/devtools/page/")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    Some(path)
}

fn muse_url(url: &str) -> bool {
    let authority = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next());
    matches!(authority, Some("muse.ai" | "muse.ai:443"))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
}

fn install_script() -> String {
    format!(r#"(() => {{
        if (window !== window.top || location.origin !== "{ORIGIN}") return;
        // A new connection always starts a fresh observer: one left by an earlier Halo
        // process would keep reporting to a binding nobody is listening to.
        globalThis.{COLLECTOR}?.stop();
        const lifecycle = new AbortController();
        let expiry;
        const stop = () => {{
            lifecycle.abort();
            clearTimeout(expiry);
            delete globalThis.{COLLECTOR};
        }};
        const renew = () => {{
            clearTimeout(expiry);
            expiry = setTimeout(stop, 11 * 60 * 1000);
        }};
        globalThis.{COLLECTOR} = {{ renew, stop }};
        renew();
        const haloMuseConnection = {{
            lifecycle,
            send: message => globalThis.{BINDING}(JSON.stringify(message)),
        }};
        const start = () => {{
            {SCRIPT}
        }};
        if (document.body) start();
        else document.addEventListener("DOMContentLoaded", start, {{ once: true, signal: lifecycle.signal }});
    }})()"#)
}

fn receive_payload(payload: &Value) {
    match payload["__halo"].as_str() {
        Some("muse") => { native_host::save_muse(Source::MuseApp, &payload["usage"], false); }
        Some("muse-sync-error") => { native_host::save_muse(Source::MuseApp, payload, true); }
        Some("muse-chat") => {
            if let Some(event) = payload["chat_event"].as_str() {
                native_host::forward_chat_event(event, payload);
            }
        }
        _ => {}
    }
}

fn collect() -> Option<()> {
    let targets: Value = serde_json::from_str(&http::loopback_get(PORT, "/json/list").ok()?).ok()?;
    let path = targets.as_array()?.iter().find_map(target_path)?;
    let mut socket = http::WebSocket::connect(PORT, path).ok()?;
    socket.send(&json!({"id":1, "method":"Page.getFrameTree"})).ok()?;
    let frame_tree = socket.receive().ok()??;
    let frame = &frame_tree["result"]["frameTree"]["frame"];
    let main_frame = frame["id"].as_str()?;
    if !muse_url(frame["url"].as_str()?) { return None; }
    socket.send(&json!({"id":2, "method":"Page.enable"})).ok()?;
    socket.send(&json!({"id":3, "method":"Runtime.enable"})).ok()?;
    let mut context: Option<(i64, String)> = None;
    let mut command_id = 3;
    let mut renewed = Instant::now();
    let mut binding_id = None;
    let mut install_id = None;
    loop {
        let event = socket.receive().ok()?;
        if !allowed() {
            if let Some((_, unique_id)) = context {
                let _ = socket.evaluate(command_id + 1, &unique_id, &format!("globalThis.{COLLECTOR}?.stop()"));
            }
            return None;
        }
        if event.is_none() || renewed.elapsed() >= Duration::from_secs(295) {
            if let Some((_, ref unique_id)) = context {
                command_id += 1;
                socket.evaluate(command_id, unique_id, &format!("globalThis.{COLLECTOR}?.renew()")).ok()?;
                renewed = Instant::now();
            } else if event.is_none() {
                return None;
            }
        }
        let Some(event) = event else { continue };
        let params = &event["params"];
        let id = event["id"].as_u64();
        if event["error"].is_object() && id.is_some_and(|id| id <= 3 || Some(id) == binding_id || Some(id) == install_id) {
            return None;
        }
        match event["method"].as_str() {
            Some("Page.frameNavigated") if params["frame"]["parentId"].is_null() => {
                if !params["frame"]["url"].as_str().is_some_and(muse_url) { return None; }
            }
            Some("Runtime.executionContextCreated") => {
                let info = &params["context"];
                if info["auxData"]["isDefault"] != true || info["auxData"]["frameId"] != main_frame
                    || info["origin"] != ORIGIN { continue; }
                let (Some(id), Some(unique_id)) = (info["id"].as_i64(), info["uniqueId"].as_str()) else { continue };
                if context.as_ref().is_some_and(|(known, _)| *known == id) { continue; }
                command_id += 1;
                socket.send(&json!({"id":command_id, "method":"Runtime.addBinding",
                    "params":{"name":BINDING, "executionContextId":id}})).ok()?;
                binding_id = Some(command_id);
                command_id += 1;
                socket.evaluate(command_id, unique_id, &install_script()).ok()?;
                install_id = Some(command_id);
                context = Some((id, String::from(unique_id)));
                renewed = Instant::now();
            }
            Some("Runtime.executionContextsCleared" | "Runtime.executionContextDestroyed") => {
                if event["method"] == "Runtime.executionContextsCleared" ||
                    context.as_ref().is_some_and(|(id, _)| params["executionContextId"].as_i64() == Some(*id)) {
                    context = None;
                    binding_id = None;
                    install_id = None;
                    if CONNECTED.swap(false, Relaxed) { native_host::notify_usage_changed(); }
                }
            }
            Some("Runtime.bindingCalled") if params["name"] == BINDING
                && context.as_ref().is_some_and(|(id, _)| params["executionContextId"].as_i64() == Some(*id)) => {
                if let Some(payload) = params["payload"].as_str().and_then(|s| serde_json::from_str(s).ok()) {
                    receive_payload(&payload);
                }
            }
            _ if id.is_some_and(|id| Some(id) == install_id) => {
                if event["result"]["exceptionDetails"].is_object() { return None; }
                if !CONNECTED.swap(true, Relaxed) { native_host::notify_usage_changed(); }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attaches_only_to_muse_pages_with_loopback_websockets() {
        let mut target = json!({"type":"page", "webSocketDebuggerUrl":"ws://127.0.0.1:9333/devtools/page/ABC-42"});
        for url in ["https://muse.ai", "https://muse.ai/settings", "https://muse.ai:443/?settings", "https://muse.ai#chat"] {
            target["url"] = json!(url);
            assert_eq!(target_path(&target), Some("/devtools/page/ABC-42"), "{url}");
        }
        for url in ["http://muse.ai", "https://muse.ai.bad/", "https://evil.example/?https://muse.ai",
            "https://muse.ai:9333/", "https://muse.ai@evil.example/", "https://muse.ai\\@evil.example/",
            "https://muse.ai /", "https://sub.muse.ai/"] {
            target["url"] = json!(url);
            assert_eq!(target_path(&target), None, "{url}");
        }
        target["url"] = json!("https://muse.ai/");
        target["type"] = json!("worker");
        assert_eq!(target_path(&target), None);
        target["type"] = json!("page");
        for url in ["ws://localhost:9333/devtools/page/ABC-42", "ws://127.0.0.1:9334/devtools/page/ABC-42",
            "wss://127.0.0.1:9333/devtools/page/ABC-42", "ws://127.0.0.1:9333/devtools/page/../browser/x"] {
            target["webSocketDebuggerUrl"] = json!(url);
            assert_eq!(target_path(&target), None, "{url}");
        }
    }
}
