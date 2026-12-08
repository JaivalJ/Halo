//! Watches Windows' notification history for toasts from the Claude, ChatGPT and Muse apps,
//! and adds each one as a finished chat. Toasts the app posts while you're looking at it are
//! skipped.
//!
//! The history is a SQLite file (%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db).
//! It's read with Windows' own winsqlite3.dll, so nothing is added to the exe.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, PostMessageW};

use crate::{activity, STATE};

const POLL_MS: u64 = 4000;
const SQLITE_OPEN_READONLY: i32 = 0x1;
const SQLITE_ROW: i32 = 100;

type Db = *mut c_void;
type Stmt = *mut c_void;

struct Sqlite {
    open: unsafe extern "system" fn(*const u8, *mut Db, i32, *const u8) -> i32,
    close: unsafe extern "system" fn(Db) -> i32,
    prepare: unsafe extern "system" fn(Db, *const u8, i32, *mut Stmt, *mut *const u8) -> i32,
    bind_i64: unsafe extern "system" fn(Stmt, i32, i64) -> i32,
    step: unsafe extern "system" fn(Stmt) -> i32,
    col_i64: unsafe extern "system" fn(Stmt, i32) -> i64,
    col_text: unsafe extern "system" fn(Stmt, i32) -> *const u8,
    col_blob: unsafe extern "system" fn(Stmt, i32) -> *const c_void,
    col_bytes: unsafe extern "system" fn(Stmt, i32) -> i32,
    finalize: unsafe extern "system" fn(Stmt) -> i32,
}

impl Sqlite {
    fn load() -> Option<Sqlite> {
        unsafe {
            let lib = LoadLibraryW(wide("winsqlite3.dll").as_ptr());
            if lib.is_null() {
                return None;
            }
            macro_rules! f {
                ($name:literal) => {
                    std::mem::transmute(GetProcAddress(lib, concat!($name, "\0").as_ptr())?)
                };
            }
            Some(Sqlite {
                open: f!("sqlite3_open_v2"),
                close: f!("sqlite3_close"),
                prepare: f!("sqlite3_prepare_v2"),
                bind_i64: f!("sqlite3_bind_int64"),
                step: f!("sqlite3_step"),
                col_i64: f!("sqlite3_column_int64"),
                col_text: f!("sqlite3_column_text"),
                col_blob: f!("sqlite3_column_blob"),
                col_bytes: f!("sqlite3_column_bytes"),
                finalize: f!("sqlite3_finalize"),
            })
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Now as a Windows FILETIME (100 ns ticks since 1601), the unit ArrivalTime uses.
fn filetime_now() -> i64 {
    (crate::timefmt::now() + 11_644_473_600) * 10_000_000
}

struct Toast {
    id: i64,
    provider: &'static str,
    title: String,
}

fn new_toasts(sql: &Sqlite, path: &[u8], since: &mut i64) -> Vec<Toast> {
    let mut out = Vec::new();
    unsafe {
        let mut db: Db = null_mut();
        if (sql.open)(path.as_ptr(), &mut db, SQLITE_OPEN_READONLY, null()) != 0 {
            if !db.is_null() {
                (sql.close)(db);
            }
            return out;
        }
        let q = b"SELECT n.Id, n.ArrivalTime, h.PrimaryId, n.Payload FROM Notification n \
                  JOIN NotificationHandler h ON n.HandlerId = h.RecordId \
                  WHERE n.Type = 'toast' AND n.ArrivalTime > ?1 ORDER BY n.ArrivalTime\0";
        let mut st: Stmt = null_mut();
        if (sql.prepare)(db, q.as_ptr(), -1, &mut st, null_mut()) == 0 {
            (sql.bind_i64)(st, 1, *since);
            while (sql.step)(st) == SQLITE_ROW {
                *since = (*since).max((sql.col_i64)(st, 1));
                let handler = (sql.col_text)(st, 2);
                if handler.is_null() { continue; }
                let handler = std::ffi::CStr::from_ptr(handler.cast()).to_string_lossy();
                let Some(provider) = provider_of(&handler) else { continue };
                let payload = (sql.col_blob)(st, 3).cast::<u8>();
                let title = if payload.is_null() {
                    title_of("")
                } else {
                    let bytes = (sql.col_bytes)(st, 3).max(0) as usize;
                    // Borrow SQLite's row buffer. Keep only the title after stepping to the next row.
                    title_of(&String::from_utf8_lossy(std::slice::from_raw_parts(payload, bytes)))
                };
                out.push(Toast { id: (sql.col_i64)(st, 0), provider, title });
            }
            (sql.finalize)(st);
        }
        (sql.close)(db);
    }
    out
}

/// Which provider's app posted this toast.
fn provider_of(handler: &str) -> Option<&'static str> {
    if handler.starts_with("Claude_pzs8sxrjxfjjc!Claude") {
        Some("claude")
    } else if handler.starts_with("OpenAI.Codex_2p2nqsd0c76g0!App") {
        Some("codex")
    } else if handler.contains("hichoggbhebcgfpkjmohpcflhh") {
        Some("muse")
    } else {
        None
    }
}

/// First <text> line of the toast XML: the chat title for ChatGPT.
fn title_of(payload: &str) -> String {
    let t = payload
        .split("<text")
        .nth(1)
        .and_then(|s| s.split_once('>'))
        .and_then(|(_, rest)| rest.split("</text>").next())
        .unwrap_or("Chat finished");
    let t = t
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let t = t.trim();
    if t.is_empty() { "Chat finished".into() } else { t.chars().take(80).collect() }
}

pub fn spawn_watcher() {
    let _ = std::thread::Builder::new().name("halo-notifications".into()).stack_size(256 * 1024).spawn(|| {
        let Some(sql) = Sqlite::load() else { return };
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let mut path = format!("{local}\\Microsoft\\Windows\\Notifications\\wpndatabase.db").into_bytes();
        path.push(0);
        // Only toasts from now on; older ones were already seen (or Halo wasn't running).
        let mut since = filetime_now();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(POLL_MS));
            let toasts = new_toasts(&sql, &path, &mut since);
            if toasts.is_empty() {
                continue;
            }
            let front = unsafe { activity::app_of_window(GetForegroundWindow()) };
            let mut changed = false;
            {
                let mut st = STATE.lock().unwrap();
                for toast in toasts {
                    if front == Some(toast.provider) {
                        continue; // you're already looking at it
                    }
                    let Some(row) = activity::row_for(&st, toast.provider) else { continue };
                    activity::add_app_item(&mut st, row, format!("toast:{}", toast.id), toast.title);
                    changed = true;
                }
                if changed {
                    activity::save(&st);
                }
            }
            if changed {
                unsafe {
                    PostMessageW(crate::pill_hwnd(), crate::WM_APP_DATA, 0, 0);
                }
            }
        }
    });
}
