//! "Finished, not yet seen": which AI sessions are done and waiting for you.
//!
//! Three sources feed it:
//! - Claude Code and the Codex CLI run `Halo.exe hook <claude|codex> <done|busy|end>` from their
//!   hooks. That short-lived process works out which terminal window the session lives in and
//!   hands the event to the running widget with WM_COPYDATA, then exits.
//! - The Claude, ChatGPT and Muse apps are seen through the toasts they post (`toasts.rs`).
//! - Switching to one of those apps clears its finished chats (foreground-window hook).
//!
//! CLI sessions are tracked one by one (session id + folder). App chats are grouped per app,
//! since Halo can't tell which chat you look at.

use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_DISK, FILE_TYPE_PIPE};
use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleTitleW, GetConsoleWindow, GetStdHandle, STD_INPUT_HANDLE};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{timefmt, Status};

/// WM_COPYDATA tag so we ignore anything else that sends us data.
pub const COPYDATA_TAG: usize = 0x4841_4C4F; // "HALO"
/// Finished items nobody looked at are dropped after a day.
const EXPIRE_SECS: i64 = 24 * 60 * 60;

#[derive(Clone)]
pub struct Item {
    /// True for a CLI session, false for a desktop-app chat.
    pub cli: bool,
    /// Session id (CLI) or toast id (app).
    pub key: String,
    /// Folder name (CLI) or chat title (app).
    pub label: String,
    pub at: i64,
    /// Terminal window the CLI session runs in (0 if unknown).
    pub hwnd: isize,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn data_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Halo")
        .join("activity.json")
}

/// Which pill row a hook/toast/app belongs to. Rows are matched by provider name.
pub fn row_for(st: &[Status], provider: &str) -> Option<usize> {
    st.iter().position(|s| s.id == provider)
}

// ---- persistence --------------------------------------------------------------

pub fn load(st: &mut [Status]) {
    let Ok(raw) = std::fs::read_to_string(data_file()) else { return };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else { return };
    let now = timefmt::now();
    for s in st.iter_mut() {
        let saved = v[&s.id[..]].as_array().or_else(|| v[s.name.as_str()].as_array()).or_else(|| (s.id == "muse").then(|| v["Atlas"].as_array()).flatten());
        let Some(items) = saved else { continue };
        s.done = items
            .iter()
            .filter_map(|i| {
                Some(Item {
                    cli: i["cli"].as_bool()?,
                    key: i["key"].as_str()?.to_string(),
                    label: i["label"].as_str()?.to_string(),
                    at: i["at"].as_i64()?,
                    hwnd: i["hwnd"].as_i64().unwrap_or(0) as isize,
                })
            })
            .filter(|i| now - i.at < EXPIRE_SECS)
            .collect();
    }
}

pub fn save(st: &[Status]) {
    let mut out = serde_json::Map::new();
    for s in st {
        let items: Vec<Value> = s
            .done
            .iter()
            .map(|i| json!({ "cli": i.cli, "key": i.key, "label": i.label, "at": i.at, "hwnd": i.hwnd as i64 }))
            .collect();
        out.insert(s.id.to_string(), Value::Array(items));
    }
    let path = data_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, Value::Object(out).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

// ---- state changes (call with STATE locked) ------------------------------------

/// A CLI hook event arrived via WM_COPYDATA. `front` is the window you're looking at right
/// now: a session that finishes in front of you isn't "unseen". Returns true if anything changed.
pub fn on_hook_message(st: &mut [Status], v: &Value, front: isize, front_app: Option<&str>) -> bool {
    let Some(row) = row_for(st, v["provider"].as_str().unwrap_or("")) else { return false };
    let Some(key) = v["session"].as_str().filter(|k| !k.is_empty()) else { return false };
    let done = &mut st[row].done;
    match v["event"].as_str() {
        Some("done") => {
            let label = v["folder"].as_str().unwrap_or("Session").chars().take(60).collect();
            let hwnd = v["hwnd"].as_i64().unwrap_or(0) as isize;
            if hwnd != 0 && hwnd == front {
                let before = done.len();
                done.retain(|i| !(i.cli && i.key == key));
                return done.len() != before;
            }
            let at = timefmt::now();
            match done.iter_mut().find(|i| i.cli && i.key == key) {
                Some(i) => {
                    i.at = at;
                    i.label = label;
                    if hwnd != 0 {
                        i.hwnd = hwnd;
                    }
                }
                None => done.push(Item { cli: true, key: key.to_string(), label, at, hwnd }),
            }
            true
        }
        // You sent a new prompt, or the session closed: it's no longer waiting for you.
        Some("busy") | Some("end") => {
            let before = done.len();
            done.retain(|i| !(i.cli && i.key == key));
            done.len() != before
        }
        // A web app (Muse, via the extension) finished a reply / was looked at.
        Some("app-done") => {
            // Muse may be open in several places (the app window and a tab), each reporting the
            // same reply: skip it if you're looking at Muse anywhere right now, or if one of
            // the others already reported this reply.
            let provider = v["provider"].as_str().unwrap_or("");
            if front_app == Some(provider) {
                return false;
            }
            let title: String = v["folder"].as_str().unwrap_or("Reply ready").chars().take(80).collect();
            if done.iter().any(|i| !i.cli && (i.key == key || i.label == title)) {
                return false;
            }
            done.push(Item { cli: false, key: key.to_string(), label: title, at: timefmt::now(), hwnd: 0 });
            true
        }
        Some("app-seen") => clear_app_items(st, row),
        _ => false,
    }
}

/// A desktop app posted a toast (it finished, or needs you).
pub fn add_app_item(st: &mut [Status], row: usize, key: String, title: String) {
    let done = &mut st[row].done;
    if done.iter().any(|i| !i.cli && i.key == key) {
        return;
    }
    done.push(Item { cli: false, key, label: title, at: timefmt::now(), hwnd: 0 });
}

pub fn clear_app_items(st: &mut [Status], row: usize) -> bool {
    let before = st[row].done.len();
    st[row].done.retain(|i| i.cli);
    st[row].done.len() != before
}

/// You switched to this terminal window: its finished CLI sessions are seen.
pub fn clear_window_items(st: &mut [Status], hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut changed = false;
    for s in st.iter_mut() {
        let before = s.done.len();
        s.done.retain(|i| !(i.cli && i.hwnd == hwnd));
        changed |= s.done.len() != before;
    }
    changed
}

pub fn remove_item(st: &mut [Status], row: usize, key: &str) {
    st[row].done.retain(|i| i.key != key);
}

pub fn expire(st: &mut [Status]) -> bool {
    let now = timefmt::now();
    let mut changed = false;
    for s in st.iter_mut() {
        let before = s.done.len();
        s.done.retain(|i| now - i.at < EXPIRE_SECS);
        changed |= s.done.len() != before;
    }
    changed
}

// ---- which app is in front ---------------------------------------------------

pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Provider whose desktop app owns this window, if any.
pub unsafe fn app_of_window(hwnd: HWND) -> Option<&'static str> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let path = exe_path(pid)?.to_ascii_lowercase();
    if path.contains("\\windowsapps\\claude_") {
        return Some("claude");
    }
    if path.contains("\\windowsapps\\openai.codex_") {
        return Some("codex");
    }
    if path.contains("\\windowsapps\\facebook.muse_") && path.ends_with("\\muse.root.exe") {
        return Some("muse");
    }
    if path.ends_with("\\chrome.exe") {
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        // A Chrome window's title is its active tab's: "Muse - Google Chrome", "Chat — Atlas - Google Chrome".
        let title = title.strip_suffix(" - Google Chrome").unwrap_or(&title);
        if title == "Muse" || title.ends_with(" - Muse") || title.ends_with("— Atlas") {
            return Some("muse");
        }
    }
    None
}

// ---- hook mode (runs in the short-lived process the CLIs start) ----------------

/// True when started as `Halo.exe hook ...`.
pub fn is_hook_launch() -> bool {
    std::env::args().nth(1).as_deref() == Some("hook")
}

/// `Halo.exe hook <claude|codex> <done|busy|end>`, hook JSON on stdin.
pub fn run_hook() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(provider), Some(event)) = (args.get(2), args.get(3)) else { return };
    let input = read_stdin();

    let chain = ancestors();
    // Sessions run by the Claude/ChatGPT desktop apps are covered by their toasts instead.
    // (Only those two: Windows Terminal also lives under WindowsApps.)
    let in_app = |p: String| {
        let p = p.to_ascii_lowercase();
        p.contains("\\windowsapps\\claude_") || p.contains("\\windowsapps\\openai.codex_")
    };
    if chain.iter().any(|&pid| exe_path(pid).is_some_and(in_app)) {
        return;
    }
    let (mut hwnd, mut tab_title) = unsafe { terminal_window(&chain) };

    let cwd = input["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let session_id = ["session_id", "sessionId", "thread_id", "conversation_id"]
        .iter()
        .find_map(|k| input[*k].as_str().map(String::from));
    // Name it the way you see it: Codex's own name for the session, else the session's tab
    // title (Claude Code titles each tab after the conversation), else the folder it runs in.
    let codex_name = match (provider.as_str(), &session_id) {
        ("codex", Some(id)) => codex_thread_name(id),
        _ => None,
    };
    let folder_name = cwd
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| cwd.display().to_string());
    // Codex runs sessions (and their hooks) in a background service with no terminal; the
    // `codex` you typed is a front end. Find that front end's terminal instead.
    if hwnd.is_null() && provider == "codex" {
        if let Some((w, t)) = unsafe { codex_frontend_window(codex_name.as_deref(), &folder_name) } {
            hwnd = w;
            tab_title = tab_title.or(t);
        }
    }
    let folder = codex_name.or(tab_title).unwrap_or(folder_name);
    // Prefer the session id; fall back to window + folder so busy/done still pair up.
    let session = session_id.unwrap_or_else(|| format!("{}:{}", hwnd as isize, cwd.display()));

    let msg = json!({
        "provider": provider,
        "event": event,
        "session": session,
        "folder": folder,
        "hwnd": hwnd as isize as i64,
    })
    .to_string();

    unsafe {
        let pill = FindWindowW(wide("HaloPill").as_ptr(), null());
        if pill.is_null() {
            return;
        }
        let cds = COPYDATASTRUCT { dwData: COPYDATA_TAG, cbData: msg.len() as u32, lpData: msg.as_ptr() as *mut _ };
        let mut result = 0;
        SendMessageTimeoutW(pill, WM_COPYDATA, 0, &cds as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut result);
    }
}

/// The name Codex gave this session (what its session list and `codex resume` show), from
/// session_index.jsonl. The file is appended to on renames, so the last matching line wins.
fn codex_thread_name(id: &str) -> Option<String> {
    let path = crate::providers::config_dir("CODEX_HOME", ".codex").join("session_index.jsonl");
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .rev()
        .filter(|l| l.contains(id))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["id"].as_str() == Some(id))
        .and_then(|v| v["thread_name"].as_str().map(|s| s.trim().chars().take(60).collect::<String>()))
        .filter(|s| !s.is_empty())
}

/// Hook JSON from stdin, if stdin is a pipe/file. Gives up after a moment so a hook never hangs.
fn read_stdin() -> Value {
    unsafe {
        let t = GetFileType(GetStdHandle(STD_INPUT_HANDLE));
        if t != FILE_TYPE_PIPE && t != FILE_TYPE_DISK {
            return Value::Null;
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = std::io::stdin().lock().take(1 << 20).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx.recv_timeout(std::time::Duration::from_millis(1500))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// Parent, grandparent, ... of this process (stops at Explorer or after 12 levels).
fn ancestors() -> Vec<u32> {
    let mut parent = std::collections::HashMap::new();
    let mut names = std::collections::HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut pe: PROCESSENTRY32W = zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe);
        while ok != 0 {
            parent.insert(pe.th32ProcessID, pe.th32ParentProcessID);
            let n = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            names.insert(pe.th32ProcessID, String::from_utf16_lossy(&pe.szExeFile[..n]).to_ascii_lowercase());
            ok = Process32NextW(snap, &mut pe);
        }
        CloseHandle(snap);
    }
    let mut chain = Vec::new();
    let mut pid = std::process::id();
    while chain.len() < 12 {
        match parent.get(&pid) {
            Some(&p) if p != 0 && p != pid && !chain.contains(&p) => {
                if names.get(&p).is_some_and(|n| n == "explorer.exe") {
                    break;
                }
                chain.push(p);
                pid = p;
            }
            _ => break,
        }
    }
    chain
}

/// The visible window the session's terminal lives in, plus that session's own tab title.
/// Uses the console of the nearest ancestor that has one (Windows Terminal hands back its own
/// window as the owner; the console title is per tab), else the nearest ancestor that owns a
/// visible top-level window (e.g. VS Code), whose title then isn't the session's.
unsafe fn terminal_window(chain: &[u32]) -> (HWND, Option<String>) {
    let mut title = None;
    for &pid in chain {
        let Some((w, raw)) = console_of(pid) else { continue };
        if title.is_none() {
            title = clean_title(&raw);
        }
        if !w.is_null() {
            return (w, title);
        }
    }
    for &pid in chain {
        let w = top_window_of(pid);
        if !w.is_null() {
            return (w, title);
        }
    }
    (null_mut(), title)
}

/// The console `pid` runs in: its visible terminal window (null if hidden) and its raw title
/// (per tab in Windows Terminal). None if the process has no console we can attach to.
unsafe fn console_of(pid: u32) -> Option<(HWND, String)> {
    FreeConsole();
    if AttachConsole(pid) == 0 {
        return None;
    }
    let con = GetConsoleWindow();
    let mut buf = [0u16; 512];
    let n = GetConsoleTitleW(buf.as_mut_ptr(), buf.len() as u32) as usize;
    let title = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    FreeConsole();
    if con.is_null() {
        return Some((null_mut(), title));
    }
    let root = GetAncestor(con, GA_ROOTOWNER);
    let w = if root.is_null() { con } else { root };
    Some((if IsWindowVisible(w) != 0 { w } else { null_mut() }, title))
}

/// Terminal of the running `codex` front end this session most likely belongs to: the one
/// whose tab title mentions the session's name or folder, else the only one open.
unsafe fn codex_frontend_window(name: Option<&str>, folder: &str) -> Option<(HWND, Option<String>)> {
    let mut best: Option<(i32, HWND, String)> = None;
    let mut count = 0;
    for pid in pids_named("codex.exe") {
        let Some(path) = exe_path(pid).map(|p| p.to_ascii_lowercase()) else { continue };
        // Skip the background service and the ChatGPT app's own copies.
        if path.contains("\\windowsapps\\") || path.contains("app-server-daemon") || path.contains("\\.codex\\packages\\") {
            continue;
        }
        let Some((w, title)) = console_of(pid) else { continue };
        if w.is_null() {
            continue;
        }
        count += 1;
        let t = title.to_lowercase();
        let score = match name {
            Some(n) if !n.is_empty() && t.contains(&n.to_lowercase()) => 2,
            _ if !folder.is_empty() && t.contains(&folder.to_lowercase()) => 1,
            _ => 0,
        };
        if best.as_ref().map_or(true, |b| score > b.0) {
            best = Some((score, w, title));
        }
    }
    let (score, w, title) = best?;
    (score > 0 || count == 1).then(|| (w, clean_title(&title)))
}

fn pids_named(exe: &str) -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut pe: PROCESSENTRY32W = zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe);
        while ok != 0 {
            let n = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            if String::from_utf16_lossy(&pe.szExeFile[..n]).eq_ignore_ascii_case(exe) {
                out.push(pe.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut pe);
        }
        CloseHandle(snap);
    }
    out
}

/// A tab title worth showing: drops Claude Code's leading status glyph (✳, spinner dots) and
/// ignores default titles that are just a shell's path or name.
fn clean_title(raw: &str) -> Option<String> {
    let t = raw.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
    let lower = t.to_ascii_lowercase();
    let generic = t.is_empty()
        || t.contains(":\\")
        || t.starts_with('/')
        || lower.starts_with("administrator:")
        || ["windows powershell", "powershell", "command prompt", "cmd", "bash", "pwsh", "claude", "claude code", "codex"]
            .contains(&lower.as_str())
        || lower.ends_with(".exe");
    (!generic).then(|| t.chars().take(60).collect())
}

unsafe fn top_window_of(pid: u32) -> HWND {
    struct Find {
        pid: u32,
        found: HWND,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let f = &mut *(lp as *mut Find);
        let mut p = 0;
        GetWindowThreadProcessId(hwnd, &mut p);
        if p == f.pid && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
            f.found = hwnd;
            return 0;
        }
        1
    }
    let mut f = Find { pid, found: null_mut() };
    EnumWindows(Some(each), &mut f as *mut Find as LPARAM);
    f.found
}
