#![windows_subsystem = "windows"]

//! A tiny always-on-top pill showing how much of each AI plan's limits is left.
//! Hover for details, click an icon to open that app, drag to move, right-click for options.
//! The widget uses Win32 + GDI+. WebView2 runs in separate worker processes.

#[cfg(all(windows, target_env = "gnu"))]
std::arch::global_asm!(include_str!(concat!(env!("OUT_DIR"), "/version.s")));

mod activity;
mod alerts;
mod distribution;
mod gfx;
mod http;
mod launch;
mod muse_app;
mod native_host;
mod pill_windows;
mod preferences;
mod providers;
mod settings_web;
mod snapshot;
mod sync_status;
mod timefmt;
mod toasts;
mod ui;
mod updates;
mod webview;

use std::cell::Cell;
use std::io::Write;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering::SeqCst};
use std::sync::{LazyLock, Mutex};
use preferences::{Click, Detail, Preferences, Source};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---- state ------------------------------------------------------------------

pub struct Status {
    pub id: String,
    pub name: String,
    pub color: u32,
    pub icon: providers::Icon,
    pub custom: bool,
    pub plan: Option<String>,
    pub limits: Vec<providers::Limit>,
    pub error: Option<String>,
    pub sync_error: Option<sync_status::Error>,
    pub updated_at: Option<i64>,
    pub from_browser: bool,
    pub from_webview: bool,
    pub open_only: bool,
    /// Finished sessions/chats you haven't looked at yet, oldest first.
    pub done: Vec<activity::Item>,
}

impl Status {
    fn reading_is_stale(&self, now: i64) -> bool {
        self.updated_at.is_some_and(|at| now.saturating_sub(at) >= 24 * 60 * 60)
    }

    fn automatic_local_reading(&self, source: Source, now: i64) -> bool {
        source == Source::Automatic && providers::prefers_local(&self.id)
            && !self.from_browser && self.updated_at.is_some() && self.error.is_none()
            && !self.reading_is_stale(now)
    }

    fn clear_reading(&mut self) {
        self.plan = None;
        self.limits.clear();
        self.error = None;
        self.sync_error = None;
        self.updated_at = None;
        self.from_browser = false;
        self.from_webview = false;
    }
}

static STATE: Mutex<Vec<Status>> = Mutex::new(Vec::new());
static PREFS: LazyLock<Mutex<Preferences>> = LazyLock::new(|| Mutex::new(Preferences::load()));
static PILL_HWND: AtomicIsize = AtomicIsize::new(0);
static FETCHING: AtomicBool = AtomicBool::new(false);
static FETCH_REQUESTED: AtomicU8 = AtomicU8::new(0);
const FETCH_BROWSER: u8 = 1;
const FETCH_ALL: u8 = 2;

thread_local! {
    static CARD: Cell<HWND> = const { Cell::new(null_mut()) };
    static DPI: Cell<u32> = const { Cell::new(96) };
    /// Pill's left edge and bottom edge; it grows upward from here.
    static ANCHOR: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static HOVER: Cell<bool> = const { Cell::new(false) };
    static HOVER_CELL: Cell<Option<usize>> = const { Cell::new(None) };
    static GRID: Cell<Option<ui::Grid>> = const { Cell::new(None) };
    static TOPMOST: Cell<bool> = const { Cell::new(true) };
    static USER_HIDDEN: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    // A display change can wait until the mouse is released.
    static REFRESH_PLACEMENT: Cell<bool> = const { Cell::new(false) };
    /// While the left button is down: (cursor at press, anchor at press, moved past drag threshold).
    static DRAG: Cell<Option<(POINT, (i32, i32), bool)>> = const { Cell::new(None) };
}

pub const WM_APP_DATA: u32 = WM_APP + 1;
/// Sent by usage workers when their cached readings change.
pub const WM_APP_REFRESH: u32 = WM_APP + 2;
/// Sent by a second launch (Start menu, login) so a hidden widget shows itself again.
const WM_APP_SHOW: u32 = WM_APP + 3;
pub const WM_APP_SETTINGS_CHANGED: u32 = WM_APP + 4;
const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 5;
const WM_MOUSE_LEAVE: u32 = 0x02A3; // WM_MOUSELEAVE (lives in a windows-sys module we don't pull in)
const HOTKEY_TOGGLE: i32 = 1; // Ctrl+Alt+U shows/hides the widget
const TIMER_FETCH: usize = 1;
const TIMER_TICK: usize = 2;
const FETCH_MS: u32 = 5 * 60 * 1000; // poll providers every 5 minutes
const TICK_MS: u32 = 30 * 1000; // redraw countdowns every 30 seconds

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn scale() -> f32 {
    DPI.get() as f32 / 96.0
}

fn px(v: f32) -> i32 {
    (v * scale()).ceil() as i32
}

pub fn pill_hwnd() -> HWND {
    PILL_HWND.load(SeqCst) as HWND
}

// ---- main -------------------------------------------------------------------

fn main() {
    // Launched by Chrome to deliver usage or an activity event: handle it and exit, no window.
    if native_host::is_host_launch() {
        native_host::run();
        return;
    }
    // Started by a Claude Code / Codex hook: report the event and exit, no window.
    if activity::is_hook_launch() {
        activity::run_hook();
        return;
    }
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    match mode.as_deref() {
        Some("--settings-host") => {
            if settings_web::run(false).is_err() {
                launch::message("Halo could not start the settings page.");
            }
            return;
        }
        // Run the same settings server with a pipe instead of invoking a browser.
        Some("--settings-host-url") => {
            if settings_web::run(true).is_err() { std::process::exit(1); }
            return;
        }
        Some("--open-settings-url") => { launch::run_settings_url(); return; }
        Some("--open-provider") => {
            if let Some(id) = args.next() { launch::run_provider(&id); }
            return;
        }
        Some("--http-get") => { http::run_worker(); return; }
        Some("--webview-signin") => {
            if let Some(id) = args.next() {
                std::process::exit(webview::signin(&id, args.next().as_deref() == Some("--settings")));
            }
            return;
        }
        Some("--webview-poll") => {
            if let Some(id) = args.next() { webview::poll(&id, args.next().as_deref() == Some("--scheduled")); }
            return;
        }
        Some("--uninstall") => { distribution::uninstall(None); return; }
        Some("--check-updates") => { updates::run_worker(); return; }
        Some("--open-update") => { launch::run_open_update(); return; }
        _ => {}
    }
    let open_settings = mode.as_deref() == Some("--settings");
    if distribution::handle_launch(open_settings) { return; }
    unsafe {
        // Only one copy at a time (matters with "Start with Windows"). Launching it again
        // brings the running widget back instead of silently doing nothing.
        CreateMutexW(null(), 1, wide("Halo.SingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let pill = FindWindowW(wide("HaloPill").as_ptr(), null());
            if !pill.is_null() {
                PostMessageW(pill, if open_settings { WM_APP_OPEN_SETTINGS } else { WM_APP_SHOW }, 0, 0);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        gfx::startup();
        let first_launch = !native_host::manifest_path().exists() && !Preferences::path().exists();
        native_host::register();

        *STATE.lock().unwrap() = providers::all()
            .iter()
            .map(|p| Status {
                id: p.id().into(),
                name: p.name().into(),
                color: p.color(),
                icon: p.icon(),
                custom: false,
                plan: None,
                limits: Vec::new(),
                error: None,
                sync_error: None,
                updated_at: None,
                from_browser: false,
                from_webview: false,
                open_only: !providers::has_automatic_usage(p.id()),
                done: Vec::new(),
            })
            .collect();
        let prefs = PREFS.lock().unwrap().clone();
        let mut st = STATE.lock().unwrap();
        apply_provider_preferences(&mut st, &prefs);
        drop(st);
        activity::load(&mut STATE.lock().unwrap());

        let hinst = GetModuleHandleW(null());
        let pill_class = wide("HaloPill");
        let card_class = wide("HaloCard");
        register_class(&pill_class, Some(pill_proc), hinst);
        register_class(&card_class, Some(DefWindowProcW), hinst);

        TOPMOST.set(prefs.topmost);
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | if prefs.topmost { WS_EX_TOPMOST } else { 0 };
        let title = wide("Halo");
        let pill = CreateWindowExW(ex, pill_class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hinst, null());
        if pill.is_null() {
            return;
        }
        PILL_HWND.store(pill as isize, SeqCst);
        TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

        log_event("start");
        DPI.set(GetDpiForWindow(pill));
        ANCHOR.set(initial_anchor(pill));
        render_pill();
        ShowWindow(pill, SW_SHOWNOACTIVATE);
        restore_topmost(pill);

        RegisterHotKey(pill, HOTKEY_TOGGLE, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'U' as u32);
        SetTimer(pill, TIMER_FETCH, FETCH_MS, None);
        SetTimer(pill, TIMER_TICK, TICK_MS, None);
        // Looking at an app or terminal counts as having seen what finished there.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        toasts::spawn_watcher();
        spawn_fetch();
        if open_settings || first_launch {
            PostMessageW(pill, WM_APP_OPEN_SETTINGS, 0, 0);
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn register_class(name: &[u16], proc_: WNDPROC, hinst: HINSTANCE) {
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: proc_,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: name.as_ptr(),
    };
    RegisterClassW(&wc);
}

unsafe extern "system" fn pill_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Hand cursor over a clickable row.
        WM_SETCURSOR => {
            let cursor = if can_click(hwnd) { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(null_mut(), cursor));
            1
        }
        // Press + move past the drag threshold = drag; press + release in place = click.
        WM_LBUTTONDOWN => {
            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            DRAG.set(Some((pt, ANCHOR.get(), false)));
            SetCapture(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            if let Some((start, anchor, moved)) = DRAG.get() {
                let mut pt: POINT = zeroed();
                GetCursorPos(&mut pt);
                let (dx, dy) = (pt.x - start.x, pt.y - start.y);
                let moved = moved || dx.abs() > GetSystemMetrics(SM_CXDRAG) || dy.abs() > GetSystemMetrics(SM_CYDRAG);
                DRAG.set(Some((start, anchor, moved)));
                if moved {
                    hide_card();
                    let (x, bottom) = (anchor.0 + dx, anchor.1 + dy);
                    ANCHOR.set((x, bottom));
                    let mut r: RECT = zeroed();
                    GetWindowRect(hwnd, &mut r);
                    SetWindowPos(hwnd, null_mut(), x, bottom - (r.bottom - r.top), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            } else {
                let cell = cell_under_cursor(hwnd);
                if !HOVER.get() {
                    HOVER.set(true);
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    HOVER_CELL.set(cell);
                    render_card();
                } else if HOVER_CELL.replace(cell) != cell {
                    render_card();
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some((_, _, moved)) = DRAG.take() {
                ReleaseCapture();
                if moved {
                    save_pos();
                } else if PREFS.lock().unwrap().visible.is_empty() {
                    open_settings_page();
                } else if let Some(cell) = cell_under_cursor(hwnd) {
                    let id = PREFS.lock().unwrap().visible.get(cell).cloned();
                    if let Some(id) = id { open_provider(&id); }
                }
                if REFRESH_PLACEMENT.get() {
                    refresh_placement(hwnd);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            // Capture lost mid-drag (e.g. Alt+Tab): keep wherever it ended up.
            if let Some((_, _, moved)) = DRAG.take() {
                if moved {
                    save_pos();
                }
                if REFRESH_PLACEMENT.get() {
                    refresh_placement(hwnd);
                }
            }
            0
        }
        WM_MOUSE_LEAVE => {
            hide_card();
            0
        }
        WM_RBUTTONUP => {
            hide_card();
            show_menu(hwnd);
            0
        }
        WM_APP_REFRESH => {
            if wp == 1 { spawn_fetch(); } else { queue_fetch(FETCH_BROWSER); }
            0
        }
        WM_APP_OPEN_SETTINGS => {
            open_settings_page();
            0
        }
        WM_APP_SETTINGS_CHANGED => {
            reload_preferences();
            0
        }
        distribution::WM_UNINSTALL => {
            distribution::uninstall(Some(hwnd));
            0
        }
        WM_APP_SHOW => {
            if DRAG.get().is_none() {
                ANCHOR.set(initial_anchor(hwnd));
            }
            show_pill(hwnd);
            0
        }
        // A Claude Code / Codex hook reporting that a session finished or got busy again.
        WM_COPYDATA => {
            let cds = &*(lp as *const COPYDATASTRUCT);
            if cds.dwData != activity::COPYDATA_TAG || cds.lpData.is_null() {
                return 0;
            }
            let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
            let Ok(event) = serde_json::from_slice::<serde_json::Value>(bytes) else { return 1 };
            let front = GetAncestor(GetForegroundWindow(), GA_ROOT);
            let front_app = if event["event"] == "app-done" { activity::app_of_window(front) } else { None };
            let changed = {
                let mut st = STATE.lock().unwrap();
                let changed = activity::on_hook_message(&mut st, &event, front as isize, front_app);
                if changed {
                    activity::save(&st);
                }
                changed
            };
            if changed {
                PostMessageW(hwnd, WM_APP_DATA, 0, 0);
            }
            1
        }
        WM_HOTKEY => {
            toggle_visible(hwnd);
            0
        }
        WM_TIMER => {
            if wp == alerts::TIMER {
                alerts::dismiss(hwnd);
                alerts::refresh(hwnd);
            } else if wp == TIMER_FETCH {
                spawn_fetch();
            } else if wp == TIMER_TICK {
                let expired = {
                    let mut st = STATE.lock().unwrap();
                    let expired = activity::expire(&mut st);
                    if expired {
                        activity::save(&st);
                    }
                    expired
                };
                if expired || !USER_HIDDEN.get() {
                    render_pill();
                }
                if !USER_HIDDEN.get() && IsWindowVisible(hwnd) == 0 {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    if IsWindowVisible(hwnd) != 0 {
                        log_event("unexpected hide repaired");
                    }
                }
                restore_topmost(hwnd);
                render_card();
                alerts::refresh(hwnd);
            }
            0
        }
        WM_APP_DATA => {
            render_pill();
            render_card();
            alerts::refresh(hwnd);
            0
        }
        alerts::MESSAGE => {
            alerts::callback(hwnd, wp as u32, lp as u32);
            0
        }
        WM_DPICHANGED => {
            DPI.set((wp & 0xffff) as u32);
            render_pill();
            0
        }
        WM_DISPLAYCHANGE => {
            log_event("display change");
            refresh_placement(hwnd);
            0
        }
        // Windows sends this on every wake, before the optional user-resume message.
        WM_POWERBROADCAST if wp == PBT_APMRESUMEAUTOMATIC as usize => {
            log_event("resume");
            refresh_placement(hwnd);
            1
        }
        msg if msg != 0 && msg == TASKBAR_CREATED.get() => {
            log_event("taskbar created");
            alerts::dismiss(hwnd);
            refresh_placement(hwnd);
            0
        }
        WM_DESTROY => {
            alerts::dismiss(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---- rendering --------------------------------------------------------------

unsafe fn render_pill() {
    let prefs = PREFS.lock().unwrap().clone();
    let st = STATE.lock().unwrap();
    let shown = visible_rows(&st, &prefs);
    let now = timefmt::now();
    let tiles: Vec<_> = shown.iter().map(|row| ui::PillTile::new(row, &prefs.pill_windows, now)).collect();
    let label_width = tiles.iter().filter_map(|tile| tile.label_width(prefs.layout)).reduce(f32::max);
    let (x, bottom) = ANCHOR.get();
    let wa = monitor_area(MonitorFromPoint(POINT { x: x + px(24.0), y: bottom - 5 }, MONITOR_DEFAULTTONEAREST));
    let grid = grid_for(&prefs, shown.len(), label_width, wa);
    GRID.set(Some(grid));
    let (w, h) = grid.size();
    let (pw, ph) = (px(w), px(h));
    let canvas = gfx::Canvas::new(pw, ph, scale() * grid.fit_scale());
    ui::draw_pill(&canvas, &tiles, grid, now, prefs.pill_color);
    drop(st);
    let x = x.min(wa.right - pw).max(wa.left);
    let bottom = bottom.max(wa.top + ph).min(wa.bottom);
    ANCHOR.set((x, bottom));
    canvas.present(pill_hwnd(), x, bottom - ph);
}

fn visible_rows<'a>(st: &'a [Status], prefs: &Preferences) -> Vec<&'a Status> {
    prefs.visible.iter().filter_map(|id| st.iter().find(|entry| &entry.id == id)).collect()
}

fn apply_provider_preferences(st: &mut Vec<Status>, prefs: &Preferences) {
    st.retain(|item| !item.custom || prefs.custom.contains_key(&item.id));
    for (id, custom) in &prefs.custom {
        let icon = providers::Icon::Letter(custom.name.chars().next().unwrap_or('A'));
        if let Some(item) = st.iter_mut().find(|item| item.id == *id) {
            item.name.clone_from(&custom.name);
            item.icon = icon;
            continue;
        }
        st.push(Status {
            id: id.clone(), name: custom.name.clone(), color: 0xFF9C_B4E8, icon,
            custom: true, plan: None, limits: vec![],
            error: None, sync_error: None, updated_at: None, from_browser: false, from_webview: false, open_only: true, done: vec![],
        });
    }
    for row in st {
        row.color = prefs.provider(&row.id).color.unwrap_or_else(|| providers::brands::accent(&row.id));
    }
}

fn grid_for(prefs: &Preferences, count: usize, label_width: Option<f32>, area: RECT) -> ui::Grid {
    ui::Grid::new(prefs.layout, count, label_width,
        (area.right - area.left) as f32 / scale(),
        (area.bottom - area.top) as f32 / scale())
}

/// Draw the detail card next to the pill, on whichever side has room.
unsafe fn render_card() {
    if !HOVER.get() {
        return;
    }
    let pill = pill_hwnd();
    let mut pr: RECT = zeroed();
    GetWindowRect(pill, &mut pr);
    let wa = work_area(pill);
    let prefs = PREFS.lock().unwrap().clone();
    let st = STATE.lock().unwrap();
    let shown = visible_rows(&st, &prefs);
    if shown.is_empty() {
        hide_card();
        return;
    }
    let mut card = CARD.get();
    if card.is_null() {
        // Release the card's layered bitmap when the pointer leaves the widget.
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE
            | if TOPMOST.get() { WS_EX_TOPMOST } else { 0 };
        card = CreateWindowExW(ex, wide("HaloCard").as_ptr(), wide("Halo").as_ptr(),
            WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if card.is_null() { return; }
        CARD.set(card);
    }
    let hovered = HOVER_CELL.get().and_then(|i| shown.get(i)).unwrap_or(&shown[0]);
    let selected = [*hovered];
    let use_selected = prefs.detail == Detail::Hovered || px(ui::card_height(&shown)) > wa.bottom - wa.top;
    let entries = if use_selected { &selected[..] } else { &shown[..] };
    let (cw, ch) = (px(ui::CARD_W), px(ui::card_height(entries)));
    let canvas = gfx::Canvas::new(cw, ch, scale());
    ui::draw_card(&canvas, entries, timefmt::now(), prefs.pill_color);
    drop(st);

    let gap = px(8.0);
    let beside = if (pr.left + pr.right) / 2 > (wa.left + wa.right) / 2 {
        pr.left - gap - cw
    } else {
        pr.right + gap
    };
    let (x, y) = if beside >= wa.left && beside + cw <= wa.right {
        (beside, pr.top)
    } else if pr.top - gap - ch >= wa.top {
        (pr.left, pr.top - gap - ch)
    } else {
        (pr.left, pr.bottom + gap)
    };
    let x = x.min(wa.right - cw).max(wa.left);
    let y = y.min(wa.bottom - ch).max(wa.top);

    canvas.present(card, x, y);
    ShowWindow(card, SW_SHOWNOACTIVATE);
}

unsafe fn cell_under_cursor(hwnd: HWND) -> Option<usize> {
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mut r: RECT = zeroed();
    GetWindowRect(hwnd, &mut r);
    GRID.get()?.index((pt.x - r.left) as f32 / scale(), (pt.y - r.top) as f32 / scale(), PREFS.lock().unwrap().visible.len())
}

unsafe fn can_click(hwnd: HWND) -> bool {
    let cell = cell_under_cursor(hwnd);
    let prefs = PREFS.lock().unwrap();
    prefs.visible.is_empty() || cell.and_then(|i| prefs.visible.get(i))
        .is_some_and(|id| prefs.provider(id).click != Click::None)
}

/// Something switched to the front: whatever finished in that app or terminal is now seen.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    restore_topmost(pill_hwnd());
    if hwnd.is_null() {
        return;
    }
    let root = GetAncestor(hwnd, GA_ROOT);
    let root = if root.is_null() { hwnd } else { root };
    let app = activity::app_of_window(root);
    let changed = {
        let mut st = STATE.lock().unwrap();
        let mut changed = false;
        if let Some(row) = app.and_then(|a| activity::row_for(&st, a)) {
            changed |= activity::clear_app_items(&mut st, row);
        }
        changed |= activity::clear_window_items(&mut st, root as isize);
        if changed {
            activity::save(&st);
        }
        changed
    };
    if changed {
        render_pill();
        render_card();
    }
}

/// Clicking a row jumps to the newest finished thing there: the terminal a CLI session ran in,
/// or the app. With nothing finished, it opens the app (or website) as before.
unsafe fn open_provider(id: &str) {
    let click = PREFS.lock().unwrap().provider(id).click;
    if click == Click::None { return; }
    let Some(row) = STATE.lock().unwrap().iter().position(|p| p.id == id) else { return };
    if click == Click::Automatic {
        loop {
            let newest = STATE.lock().unwrap()[row].done.iter().max_by_key(|i| i.at).cloned();
            let Some(item) = newest else { break };
            if !item.cli {
                break; // app chat: opening the app below shows it (and clears it)
            }
            let w = item.hwnd as HWND;
            if item.hwnd != 0 && IsWindow(w) != 0 {
                if IsIconic(w) != 0 {
                    ShowWindow(w, SW_RESTORE);
                }
                SetForegroundWindow(w);
                return;
            }
            // Its terminal is gone: nothing left to show.
            let mut st = STATE.lock().unwrap();
            activity::remove_item(&mut st, row, &item.key);
            activity::save(&st);
            drop(st);
            render_pill();
        }
    }
    if launch::provider(id).is_err() {
        launch::message("Halo could not open this app.");
    }
}

// ---- visibility -------------------------------------------------------------

/// A covered pill needs to come forward before the hotkey can hide it.
unsafe fn toggle_visible(hwnd: HWND) {
    if IsWindowVisible(hwnd) == 0 {
        show_pill(hwnd);
        return;
    }
    let z = if TOPMOST.get() { HWND_TOPMOST } else { HWND_TOP };
    if !raise_if_covered(hwnd, z) {
        hide_pill(hwnd);
    }
}

unsafe fn hide_pill(hwnd: HWND) {
    USER_HIDDEN.set(true);
    hide_card();
    ShowWindow(hwnd, SW_HIDE);
    log_event("user hide");
}

unsafe fn show_pill(hwnd: HWND) {
    USER_HIDDEN.set(false);
    render_pill();
    if IsWindowVisible(hwnd) == 0 {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if IsWindowVisible(hwnd) != 0 {
            log_event("user show");
        }
    }
    restore_topmost(hwnd);
}

unsafe fn restore_topmost(hwnd: HWND) {
    if TOPMOST.get() && !USER_HIDDEN.get() && IsWindowVisible(hwnd) != 0 {
        raise_if_covered(hwnd, HWND_TOPMOST);
    }
}

/// Returns true if the hotkey should leave the pill showing.
unsafe fn raise_if_covered(hwnd: HWND, z: HWND) -> bool {
    unsafe extern "system" fn collect(window: HWND, lp: LPARAM) -> BOOL {
        (*(lp as *mut Vec<HWND>)).push(window);
        1
    }

    let mut pill: RECT = zeroed();
    let mut windows = Vec::<HWND>::new();
    // EnumWindows walks the desktop's z-order, even across topmost and normal windows.
    if GetWindowRect(hwnd, &mut pill) == 0 || EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) == 0 {
        return true;
    }
    let Some(index) = windows.iter().position(|&window| window == hwnd) else { return true };
    let mut covering: HWND = null_mut();
    for &window in &windows[..index] {
        if window == CARD.get() || IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            continue;
        }
        let mut bounds: RECT = zeroed();
        // Use the visible frame when available (GetWindowRect includes invisible resize borders).
        let frame = DwmGetWindowAttribute(
            window, DWMWA_EXTENDED_FRAME_BOUNDS as _, (&mut bounds as *mut RECT).cast(), size_of::<RECT>() as _,
        );
        if frame < 0 && GetWindowRect(window, &mut bounds) == 0 {
            continue;
        }
        let mut overlap: RECT = zeroed();
        if IntersectRect(&mut overlap, &pill, &bounds) == 0 {
            continue;
        }
        let mut cloaked = 0u32;
        let result = DwmGetWindowAttribute(window, DWMWA_CLOAKED as _, (&mut cloaked as *mut u32).cast(), size_of::<u32>() as _);
        if result < 0 || cloaked != 0 {
            continue;
        }
        // Other topmost windows (often invisible overlays) may sit above the pill; that's normal.
        if GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
            continue;
        }
        if covering.is_null() {
            covering = window;
        }
    }
    if covering.is_null() {
        return false;
    }
    let mut class = [0u16; 256];
    let len = GetClassNameW(covering, class.as_mut_ptr(), class.len() as i32);
    if IsWindowVisible(hwnd) != 0 && SetWindowPos(hwnd, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) != 0 {
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
        let class = if class.is_empty() { "<unknown>" } else { &class };
        log_event(&format!("covered pill raised (class {class:?})"));
    }
    true
}

fn log_event(event: &str) {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let dir = PathBuf::from(appdata).join("Halo");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("halo.log");
    let line = format!("{} {event}\n", timefmt::now());
    if std::fs::metadata(&path).is_ok_and(|m| m.len() + line.len() as u64 > 64 * 1024) {
        let _ = std::fs::write(path, line);
    } else if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = log.write_all(line.as_bytes());
    }
}

unsafe fn hide_card() {
    HOVER.set(false);
    HOVER_CELL.set(None);
    let card = CARD.replace(null_mut());
    if !card.is_null() { DestroyWindow(card); }
}

unsafe fn work_area(hwnd: HWND) -> RECT {
    monitor_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
}

unsafe fn monitor_area(monitor: HMONITOR) -> RECT {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut mi);
    mi.rcWork
}

// ---- fetching ---------------------------------------------------------------

fn spawn_fetch() {
    muse_app::start_if_enabled(&PREFS.lock().unwrap());
    queue_fetch(FETCH_ALL);
    updates::check_if_due(PREFS.lock().unwrap().check_for_updates);
}

fn queue_fetch(kind: u8) {
    FETCH_REQUESTED.fetch_or(kind, SeqCst);
    if FETCHING.swap(true, SeqCst) { return; }
    if std::thread::Builder::new().name("halo-refresh".into()).stack_size(256 * 1024)
        .spawn(|| loop {
            let requested = FETCH_REQUESTED.swap(0, SeqCst);
            if requested != 0 {
                fetch_usage(requested & FETCH_ALL == 0);
                continue;
            }
            FETCHING.store(false, SeqCst);
            if FETCH_REQUESTED.load(SeqCst) == 0 || FETCHING.swap(true, SeqCst) { break; }
        }).is_err() {
        FETCHING.store(false, SeqCst);
    }
}

fn fetch_usage(browser_only: bool) {
    let prefs = PREFS.lock().unwrap().clone();
    let known = providers::all();
    let results: Vec<_> = prefs.visible.iter().filter_map(|id| {
        let source = prefs.provider(id).source;
        let muse = id == "muse" && matches!(source, Source::Automatic | Source::Browser | Source::MuseApp);
        let effective = if muse && source == Source::Automatic {
            providers::muse::widget_source()
        } else {
            preferences::effective_source(id, source)
        };
        let embedded = effective == Source::Webview;
        let chrome = preferences::allows_browser(id, &prefs);
        if browser_only && !embedded && !chrome && !muse { return None; }
        if embedded && !browser_only { let _ = webview::launch_poll(id); }
        let selected = if browser_only && !embedded && !muse { Source::Browser } else { effective };
        let result = match known.iter().find(|p| p.id() == id) {
            Some(provider) => providers::usage_from(provider.as_ref(), selected),
            None if selected == Source::File => providers::cached::file(id),
            None => Ok(providers::Usage::new(None, vec![])),
        };
        let sync_error = if muse { providers::muse::sync_error(effective).map(|error| {
            if effective == Source::MuseApp { error.for_muse_app() } else { error }
        }) }
            else if embedded { webview::sync_error(&webview::reading(id)) }
            else if chrome { sync_status::current(id) } else { None };
        Some((id, source, effective, result, sync_error, muse))
    }).collect();
    let (changed, preview) = {
        let current = PREFS.lock().unwrap();
        let mut st = STATE.lock().unwrap();
        let mut changed = false;
        for (id, source, effective, result, sync_error, muse) in results {
            if !current.enabled(id) || current.provider(id).source != source
                || !muse && preferences::effective_source(id, source) != effective { continue; }
            let Some(status) = st.iter_mut().find(|p| &p.id == id) else { continue };
            let embedded = effective == Source::Webview;
            let switched = status.from_webview != embedded;
            if switched || embedded && result.is_err() && status.updated_at.is_some() {
                status.clear_reading();
                status.from_webview = embedded;
                changed = true;
            }
            // An Automatic source can change when its embedded session signs out.
            let cached_only = browser_only && !embedded && !switched && !muse;
            let now = timefmt::now();
            changed |= apply_usage(status, effective, cached_only, result, now);
            let sync_error = if status.automatic_local_reading(source, now) { None } else { sync_error };
            changed |= status.sync_error != sync_error;
            status.sync_error = sync_error;
        }
        let mut local = serde_json::Map::new();
        let mut api = serde_json::Map::new();
        for row in visible_rows(&st, &current) {
            if row.from_browser || row.from_webview || row.updated_at.is_none() { continue; }
            let source = current.provider(&row.id).source;
            let samples = match source {
                Source::Automatic if providers::prefers_local(&row.id) => &mut local,
                Source::Local => &mut local,
                Source::Automatic if providers::accounts::supports(&row.id) => &mut api,
                Source::Api => &mut api,
                _ => continue,
            };
            samples.insert(row.id.clone(), settings_web::preview_sample(&row.limits, row.updated_at));
        }
        (changed, serde_json::json!({"local": local, "api": api}))
    };
    settings_web::publish_widget_preview(preview);
    if changed {
        unsafe { PostMessageW(pill_hwnd(), WM_APP_DATA, 0, 0) };
    }
}

fn apply_usage(
    status: &mut Status,
    source: Source,
    browser_only: bool,
    result: Result<providers::Usage, String>,
    now: i64,
) -> bool {
    match result {
        Ok(usage) => {
            if browser_only && status.automatic_local_reading(source, now) {
                return false;
            }
            let from_browser = usage.sampled_at.is_some() && !matches!(source, Source::File | Source::Webview | Source::MuseApp);
            if from_browser && source == Source::Automatic
                && status.updated_at.zip(usage.sampled_at).is_some_and(|(current, cached)| current > cached)
            {
                // An older browser fallback must not replace a newer CLI reading.
                let notice = "Waiting for a newer Chrome reading";
                if browser_only || status.error.as_deref() == Some(notice) { return false; }
                status.error = Some(notice.into());
                return true;
            }
            let open_only = usage.limits.is_empty();
            let updated_at = (!open_only).then_some(usage.sampled_at.unwrap_or(now));
            if (status.from_browser, status.updated_at, status.open_only, &status.error, &status.plan, &status.limits)
                == (from_browser, updated_at, open_only, &None, &usage.plan, &usage.limits)
            {
                return false;
            }
            status.error = None;
            status.plan = usage.plan;
            status.limits = usage.limits;
            status.open_only = open_only;
            status.updated_at = updated_at;
            status.from_browser = from_browser;
            true
        }
        Err(error) if !browser_only && status.error.as_ref() != Some(&error) => {
            status.error = Some(error);
            true
        }
        Err(_) => false,
    }
}

// ---- position ---------------------------------------------------------------

fn pos_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Halo")
        .join("pill-position.txt")
}

fn load_pos() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(pos_file()).ok()?;
    let mut it = text.split_whitespace().map(|t| t.parse::<i32>().ok());
    Some((it.next()??, it.next()??))
}

fn save_pos() {
    let path = pos_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let (x, bottom) = ANCHOR.get();
    let _ = std::fs::write(path, format!("{x} {bottom}"));
}

/// Saved position if it's still on a screen, else bottom-right above the taskbar.
unsafe fn initial_anchor(hwnd: HWND) -> (i32, i32) {
    let prefs = PREFS.lock().unwrap().clone();
    let rows = STATE.lock().unwrap();
    let shown = visible_rows(&rows, &prefs);
    let now = timefmt::now();
    let label_width = shown.iter().filter_map(|row| {
        ui::PillTile::new(row, &prefs.pill_windows, now).label_width(prefs.layout)
    }).reduce(f32::max);
    if let Some((x, bottom)) = load_pos() {
        let mon = MonitorFromPoint(POINT { x: x + px(24.0), y: bottom - 5 }, MONITOR_DEFAULTTONULL);
        if !mon.is_null() {
            // Keep the whole pill inside that screen's work area.
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(mon, &mut mi);
            let wa = mi.rcWork;
            let (w, h) = grid_for(&prefs, shown.len(), label_width, wa).size();
            let (pw, ph) = (px(w), px(h));
            let x = x.min(wa.right - pw).max(wa.left);
            let bottom = bottom.min(wa.bottom).max(wa.top + ph);
            return (x, bottom);
        }
    }
    let wa = work_area(hwnd);
    let pw = px(grid_for(&prefs, shown.len(), label_width, wa).size().0);
    (wa.right - pw - px(12.0), wa.bottom - px(12.0))
}

unsafe fn refresh_placement(hwnd: HWND) {
    if DRAG.get().is_some() {
        REFRESH_PLACEMENT.set(true);
    } else {
        REFRESH_PLACEMENT.set(false);
        DPI.set(GetDpiForWindow(hwnd));
        ANCHOR.set(initial_anchor(hwnd));
        render_pill();
        render_card();
    }
    restore_topmost(hwnd);
}

// ---- right-click menu -------------------------------------------------------

const ID_SETTINGS: usize = 1;
const ID_REFRESH: usize = 2;
const ID_HIDE: usize = 3;
const ID_EXIT: usize = 4;
const ID_UPDATE: usize = 5;

fn open_settings_page() {
    if settings_web::open().is_err() {
        launch::message("Halo could not start the settings page.");
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, ID_SETTINGS, wide("Settings…").as_ptr());
    AppendMenuW(menu, MF_STRING, ID_REFRESH, wide("Refresh now").as_ptr());
    if PREFS.lock().unwrap().check_for_updates {
        if let Some((label, _)) = updates::available() {
            AppendMenuW(menu, MF_STRING, ID_UPDATE, wide(&label).as_ptr());
        }
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, ID_HIDE, wide("Hide\tCtrl+Alt+U").as_ptr());
    AppendMenuW(menu, MF_STRING, ID_EXIT, wide("Exit").as_ptr());

    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null()) as usize;
    DestroyMenu(menu);

    match cmd {
        ID_SETTINGS => open_settings_page(),
        ID_REFRESH => spawn_fetch(),
        ID_UPDATE => { let _ = launch::open_update(); }
        ID_HIDE => hide_pill(hwnd),
        ID_EXIT => { DestroyWindow(hwnd); }
        _ => {}
    }
}

unsafe fn reload_preferences() {
    let next = Preferences::load();
    let before = PREFS.lock().unwrap().clone();
    if before == next { return; }
    let mut refetch = before.visible != next.visible;
    {
        let mut st = STATE.lock().unwrap();
        apply_provider_preferences(&mut st, &next);
        for status in st.iter_mut() {
            let source = next.provider(&status.id).source;
            if source != before.provider(&status.id).source {
                status.clear_reading();
                status.open_only = source == Source::Shortcut || source == Source::Automatic && !providers::has_automatic_usage(&status.id);
                refetch |= next.enabled(&status.id);
            }
        }
    }
    let topmost = next.topmost;
    let check_updates = next.check_for_updates && !before.check_for_updates;
    *PREFS.lock().unwrap() = next;
    if TOPMOST.replace(topmost) != topmost {
        let z = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        for hwnd in [pill_hwnd(), CARD.get()].into_iter().filter(|hwnd| !hwnd.is_null()) {
            SetWindowPos(hwnd, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    render_pill();
    render_card();
    alerts::refresh(pill_hwnd());
    restore_topmost(pill_hwnd());
    if refetch { spawn_fetch(); } else if check_updates { updates::check_if_due(true); }
}

// ---- start with Windows (HKCU\...\Run) --------------------------------------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Halo";

fn startup_enabled() -> bool {
    unsafe {
        let mut key: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return false;
        }
        let found = RegQueryValueExW(key, wide(RUN_VALUE).as_ptr(), null_mut(), null_mut(), null_mut(), null_mut()) == 0;
        RegCloseKey(key);
        found
    }
}

fn set_startup(on: bool) {
    unsafe {
        let mut key: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return;
        }
        let name = wide(RUN_VALUE);
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = wide(&format!("\"{}\"", exe.display()));
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, cmd.as_ptr() as *const u8, (cmd.len() * 2) as u32);
            }
        } else {
            RegDeleteValueW(key, name.as_ptr());
        }
        RegCloseKey(key);
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    use providers::{Icon, Limit, Usage};

    fn loading(id: &str) -> Status {
        Status {
            id: id.into(), name: id.into(), color: 0, icon: Icon::Letter('T'), custom: false,
            plan: None, limits: vec![], error: None, sync_error: None, updated_at: None, from_browser: false, from_webview: false,
            open_only: false, done: vec![],
        }
    }

    #[test]
    fn shortcut_mode_finishes_loading_on_a_cold_start() {
        let mut status = loading("gemini");
        assert!(apply_usage(&mut status, Source::Shortcut, false, Ok(Usage::new(None, vec![])), 10_000));
        assert!(status.open_only);
    }

    #[test]
    fn browser_writes_do_not_replace_fresh_claude_usage_with_stale_data() {
        let mut status = loading("claude");
        let fresh = Usage::new(None, vec![Limit::percent("Session", 25.0, None)]);
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(fresh), 10_000));
        let outdated = Usage {
            plan: None, limits: vec![Limit::percent("Session", 90.0, None)], sampled_at: Some(6000),
        };
        assert!(!apply_usage(&mut status, Source::Automatic, true, Ok(outdated), 10_001));
        assert_eq!(status.updated_at, Some(10_000));
        assert!(status.error.is_none());
    }

    #[test]
    fn newer_chrome_updates_wait_for_a_local_failure_in_automatic() {
        for id in ["claude", "codex"] {
            let mut status = loading(id);
            let local = Usage::new(None, vec![Limit::percent("Weekly", 25.0, None)]);
            let browser = || Usage {
                plan: None, limits: vec![Limit::percent("Weekly", 90.0, None)], sampled_at: Some(10_001),
            };
            assert!(apply_usage(&mut status, Source::Automatic, false, Ok(local), 10_000));
            assert!(!apply_usage(&mut status, Source::Automatic, true, Ok(browser()), 10_001));
            assert!(!status.from_browser);
            assert!(apply_usage(&mut status, Source::Automatic, false, Err("Offline".into()), 10_001));
            assert!(apply_usage(&mut status, Source::Automatic, true, Ok(browser()), 10_001));
            assert!(status.from_browser);
        }
    }

    #[test]
    fn an_expired_claude_session_keeps_the_newer_cli_reading() {
        let mut status = loading("claude");
        let local = Usage::new(None, vec![Limit::percent("Session", 25.0, Some(20_000))]);
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(local), 10_000));
        let browser = Usage {
            plan: None, limits: vec![Limit::percent("Session", 90.0, Some(9_900))], sampled_at: Some(9_800),
        };
        assert!(!apply_usage(&mut status, Source::Automatic, true, Ok(browser), 10_001));
        assert!(matches!(status.limits[0].reading, providers::Reading::PercentUsed(25.0)));
    }

    #[test]
    fn full_poll_keeps_a_newer_meter_and_flags_an_outdated_fallback() {
        let mut status = loading("claude");
        let current = Usage::new(None, vec![Limit::percent("Session", 25.0, None)]);
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(current), 10_000));
        let fallback = Usage {
            plan: None, limits: vec![Limit::percent("Session", 90.0, None)], sampled_at: Some(6000),
        };
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(fallback), 10_001));
        assert!(matches!(status.limits[0].reading, providers::Reading::PercentUsed(25.0)));
        assert_eq!(status.updated_at, Some(10_000));
        assert!(status.error.is_some());
    }

    #[test]
    fn browser_readings_keep_their_age_and_go_stale_after_a_day() {
        let mut status = loading("claude");
        let sample = |at, used| Usage {
            plan: None, limits: vec![Limit::percent("Session", used, None)], sampled_at: Some(at),
        };
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(sample(6000, 90.0)), 10_000));
        assert_eq!(status.updated_at, Some(6000));
        assert!(!status.reading_is_stale(6000 + 86_399));
        assert!(status.reading_is_stale(6000 + 86_400));
        assert!(apply_usage(&mut status, Source::Automatic, true, Ok(sample(10_001, 20.0)), 10_001));
        assert!(status.error.is_none());
        assert_eq!(status.updated_at, Some(10_001));
    }

    #[test]
    fn a_failed_refresh_keeps_the_old_sample_time_and_its_colors_for_a_day() {
        let mut status = loading("codex");
        let reading = Usage::new(None, vec![Limit::percent("Weekly", 25.0, None)]);
        assert!(apply_usage(&mut status, Source::Automatic, false, Ok(reading), 10_000));
        assert!(apply_usage(&mut status, Source::Automatic, false, Err("Offline".into()), 10_200));
        assert_eq!(status.error.as_deref(), Some("Offline"));
        assert_eq!(status.updated_at, Some(10_000));
        assert!(!status.reading_is_stale(10_200));
    }
}
