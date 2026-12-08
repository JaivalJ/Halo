#![windows_subsystem = "windows"]

//! A tiny always-on-top pill showing how much of each AI plan's limits is left.
//! Hover for details, click an icon to open that app, drag to move, right-click for options.
//! Plain Win32 + GDI+: no webview, no runtime.

mod activity;
mod gfx;
mod http;
mod menu;
mod native_host;
mod preferences;
mod providers;
mod timefmt;
mod toasts;
mod ui;

use std::cell::Cell;
use std::io::Write;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{LazyLock, Mutex};
use preferences::{Click, Detail, Preferences, Source};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, ShellExecuteW, SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---- state ------------------------------------------------------------------

pub struct Status {
    pub id: String,
    pub name: String,
    pub color: u32,
    pub icon: providers::Icon,
    pub open: providers::OpenTarget,
    pub custom_url: Option<String>,
    pub plan: Option<String>,
    pub limits: Vec<providers::Limit>,
    pub error: Option<String>,
    pub updated_at: Option<i64>,
    pub open_only: bool,
    /// Finished sessions/chats you haven't looked at yet, oldest first.
    pub done: Vec<activity::Item>,
}

static STATE: Mutex<Vec<Status>> = Mutex::new(Vec::new());
static PREFS: LazyLock<Mutex<Preferences>> = LazyLock::new(|| Mutex::new(Preferences::load()));
static PILL_HWND: AtomicIsize = AtomicIsize::new(0);
static FETCHING: AtomicBool = AtomicBool::new(false);
static FETCH_REQUESTED: AtomicBool = AtomicBool::new(false);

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
/// Sent by the native messaging host when new browser usage numbers arrive.
pub const WM_APP_REFRESH: u32 = WM_APP + 2;
/// Sent by a second launch (Start menu, login) so a hidden widget shows itself again.
const WM_APP_SHOW: u32 = WM_APP + 3;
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
    unsafe {
        // Only one copy at a time (matters with "Start with Windows"). Launching it again
        // brings the running widget back instead of silently doing nothing.
        CreateMutexW(null(), 1, wide("Halo.SingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let pill = FindWindowW(wide("HaloPill").as_ptr(), null());
            if !pill.is_null() {
                PostMessageW(pill, WM_APP_SHOW, 0, 0);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _); // needed to launch Store apps
        gfx::startup();
        native_host::register();

        *STATE.lock().unwrap() = providers::all()
            .iter()
            .map(|p| Status {
                id: p.id().into(),
                name: p.name().into(),
                color: p.color(),
                icon: p.icon(),
                open: p.open(),
                custom_url: None,
                plan: None,
                limits: Vec::new(),
                error: None,
                updated_at: None,
                open_only: !providers::has_automatic_usage(p.id()),
                done: Vec::new(),
            })
            .collect();
        let prefs = PREFS.lock().unwrap().clone();
        apply_custom_rows(&mut STATE.lock().unwrap(), &prefs);
        activity::load(&mut STATE.lock().unwrap());

        let hinst = GetModuleHandleW(null());
        let pill_class = wide("HaloPill");
        let card_class = wide("HaloCard");
        register_class(&pill_class, Some(pill_proc), hinst);
        register_class(&card_class, Some(DefWindowProcW), hinst);

        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let title = wide("Halo");
        let pill = CreateWindowExW(ex, pill_class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hinst, null());
        // The card ignores the mouse entirely, so it never steals hover or clicks.
        let card = CreateWindowExW(
            ex | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            card_class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if pill.is_null() || card.is_null() {
            return;
        }
        PILL_HWND.store(pill as isize, SeqCst);
        CARD.set(card);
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
                    show_menu(hwnd);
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
            spawn_fetch();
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
            if wp == TIMER_FETCH {
                spawn_fetch();
            } else if wp == TIMER_TICK {
                {
                    let mut st = STATE.lock().unwrap();
                    if activity::expire(&mut st) {
                        activity::save(&st);
                    }
                }
                render_pill();
                if !USER_HIDDEN.get() && IsWindowVisible(hwnd) == 0 {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    if IsWindowVisible(hwnd) != 0 {
                        log_event("unexpected hide repaired");
                    }
                }
                restore_topmost(hwnd);
                render_card();
            }
            0
        }
        WM_APP_DATA => {
            render_pill();
            render_card();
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
            refresh_placement(hwnd);
            0
        }
        WM_DESTROY => {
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
    let (x, bottom) = ANCHOR.get();
    let wa = monitor_area(MonitorFromPoint(POINT { x: x + px(24.0), y: bottom - 5 }, MONITOR_DEFAULTTONEAREST));
    let grid = grid_for(&prefs, shown.len(), wa);
    GRID.set(Some(grid));
    let (w, h) = grid.size();
    let (pw, ph) = (px(w), px(h));
    let canvas = gfx::Canvas::new(pw, ph, scale());
    ui::draw_pill(&canvas, &shown, grid, prefs.summary);
    drop(st);
    let x = x.min(wa.right - pw).max(wa.left);
    let bottom = bottom.max(wa.top + ph).min(wa.bottom);
    ANCHOR.set((x, bottom));
    canvas.present(pill_hwnd(), x, bottom - ph);
}

fn visible_rows<'a>(st: &'a [Status], prefs: &Preferences) -> Vec<&'a Status> {
    prefs.visible.iter().filter_map(|id| st.iter().find(|entry| &entry.id == id)).collect()
}

fn apply_custom_rows(st: &mut Vec<Status>, prefs: &Preferences) {
    st.retain(|item| item.custom_url.is_none() || prefs.custom.contains_key(&item.id));
    for (id, custom) in &prefs.custom {
        let icon = providers::Icon::Letter(custom.name.chars().next().unwrap_or('A'));
        if let Some(item) = st.iter_mut().find(|item| item.id == *id) {
            item.name.clone_from(&custom.name);
            item.custom_url = Some(custom.url.clone());
            item.icon = icon;
            continue;
        }
        st.push(Status {
            id: id.clone(), name: custom.name.clone(), color: 0xFF9C_B4E8, icon,
            open: providers::OpenTarget { app_id: None, url: None },
            custom_url: Some(custom.url.clone()), plan: None, limits: vec![],
            error: None, updated_at: None, open_only: true, done: vec![],
        });
    }
}

fn grid_for(prefs: &Preferences, count: usize, area: RECT) -> ui::Grid {
    ui::Grid::new(prefs.layout, count,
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
    if shown.is_empty() { return; }
    let hovered = HOVER_CELL.get().and_then(|i| shown.get(i)).unwrap_or(&shown[0]);
    let selected = [*hovered];
    let use_selected = prefs.detail == Detail::Hovered || px(ui::card_height(&shown)) > wa.bottom - wa.top;
    let entries = if use_selected { &selected[..] } else { &shown[..] };
    let (cw, ch) = (px(ui::CARD_W), px(ui::card_height(entries)));
    let canvas = gfx::Canvas::new(cw, ch, scale());
    ui::draw_card(&canvas, entries, timefmt::now());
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

    let card = CARD.get();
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
    while click == Click::Automatic {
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
    let (open, custom_url) = {
        let st = STATE.lock().unwrap();
        (st[row].open, st[row].custom_url.clone())
    };
    if click == Click::Cli {
        if let Some(command) = providers::catalog::command(id) {
            let args = wide(&format!("/d /k {command}"));
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("cmd.exe").as_ptr(), args.as_ptr(), null(), SW_SHOWNORMAL);
        }
        return;
    }
    if let Some(id) = open.app_id.filter(|_| matches!(click, Click::Automatic | Click::Desktop)) {
        let file = wide(&format!("shell:AppsFolder\\{id}"));
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_FLAG_NO_UI;
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) != 0 {
            return;
        }
    }
    if click == Click::Desktop {
        MessageBoxW(pill_hwnd(), wide("Windows could not open the desktop app. Check that it is installed.").as_ptr(),
            wide("Halo").as_ptr(), MB_OK | MB_ICONINFORMATION);
    } else if let Some(url) = custom_url.as_deref().or(open.url) {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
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
    ShowWindow(CARD.get(), SW_HIDE);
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
    if FETCHING.swap(true, SeqCst) {
        FETCH_REQUESTED.store(true, SeqCst);
        return;
    }
    let prefs = PREFS.lock().unwrap().clone();
    std::thread::spawn(move || {
        let known = providers::all();
        let results: Vec<_> = prefs.visible.iter().map(|id| {
            let source = prefs.provider(id).source;
            let result = match known.iter().find(|p| p.id() == id) {
                Some(provider) => providers::usage_from(provider.as_ref(), source),
                None if source == Source::File => providers::cached::file(id),
                None => Ok(providers::Usage::new(None, vec![])),
            };
            (id, source, result)
        }).collect();
        {
            let current = PREFS.lock().unwrap();
            let mut st = STATE.lock().unwrap();
            for (id, source, result) in results {
                if !current.enabled(id) || current.provider(id).source != source { continue; }
                let Some(status) = st.iter_mut().find(|p| &p.id == id) else { continue };
                match result {
                    Ok(u) => {
                        let now = timefmt::now();
                        status.error = u.browser_notice(now);
                        status.plan = u.plan;
                        status.limits = u.limits;
                        status.open_only = status.limits.is_empty();
                        status.updated_at = (!status.open_only).then_some(u.sampled_at.unwrap_or(now));
                    }
                    // Keep the last good numbers on screen and show why they're stale.
                    Err(e) => status.error = Some(e),
                }
            }
        }
        FETCHING.store(false, SeqCst);
        unsafe {
            PostMessageW(pill_hwnd(), WM_APP_DATA, 0, 0);
        }
        if FETCH_REQUESTED.swap(false, SeqCst) {
            spawn_fetch();
        }
    });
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
    if let Some((x, bottom)) = load_pos() {
        let mon = MonitorFromPoint(POINT { x: x + px(24.0), y: bottom - 5 }, MONITOR_DEFAULTTONULL);
        if !mon.is_null() {
            // Keep the whole pill inside that screen's work area.
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(mon, &mut mi);
            let wa = mi.rcWork;
            let (w, h) = grid_for(&prefs, prefs.visible.len(), wa).size();
            let (pw, ph) = (px(w), px(h));
            let x = x.min(wa.right - pw).max(wa.left);
            let bottom = bottom.min(wa.bottom).max(wa.top + ph);
            return (x, bottom);
        }
    }
    let wa = work_area(hwnd);
    let pw = px(grid_for(&prefs, prefs.visible.len(), wa).size().0);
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

const ID_REFRESH: usize = 1;
const ID_TOPMOST: usize = 2;
const ID_STARTUP: usize = 3;
const ID_EXIT: usize = 4;
const ID_HIDE: usize = 5;

unsafe fn show_menu(hwnd: HWND) {
    let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, ID_REFRESH, wide("Refresh now").as_ptr());
    let actions = {
        let prefs = PREFS.lock().unwrap().clone();
        menu::add_to(m, &STATE.lock().unwrap(), &prefs)
    };
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, ID_HIDE, wide("Hide\tCtrl+Alt+U").as_ptr());
    AppendMenuW(m, MF_STRING | check(TOPMOST.get()), ID_TOPMOST, wide("Always on top").as_ptr());
    AppendMenuW(m, MF_STRING | check(startup_enabled()), ID_STARTUP, wide("Start with Windows").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, ID_EXIT, wide("Exit").as_ptr());

    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null()) as usize;
    DestroyMenu(m);

    match cmd {
        ID_REFRESH => spawn_fetch(),
        ID_HIDE => hide_pill(hwnd),
        ID_TOPMOST => {
            let on = !TOPMOST.get();
            TOPMOST.set(on);
            let z = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
            SetWindowPos(hwnd, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        ID_STARTUP => set_startup(!startup_enabled()),
        ID_EXIT => {
            DestroyWindow(hwnd);
        }
        _ => {
            if let Some(action) = menu::Action::resolve(&actions, cmd) {
                change_preferences(action);
            }
        }
    }
}

unsafe fn change_preferences(action: menu::Action) {
    use menu::Action;
    if let Action::OpenData = action {
        let folder = providers::browser_data_file("usage");
        if std::fs::create_dir_all(&folder).is_ok() {
            if let Some(root) = folder.parent() {
                ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&root.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
            }
        }
        return;
    }
    if let Action::EditCustom = action {
        let path = providers::browser_data_file("providers.json");
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        if !path.exists() {
            let sample = "{\n  \"my-ai\": { \"name\": \"My AI\", \"url\": \"https://example.com/\" }\n}\n";
            if let Ok(mut file) = std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                let _ = file.write_all(sample.as_bytes());
            }
        }
        let file = wide(&format!("\"{}\"", path.display()));
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("notepad.exe").as_ptr(), file.as_ptr(), null(), SW_SHOWNORMAL);
        return;
    }
    let before = PREFS.lock().unwrap().clone();
    let mut next = before.clone();
    match &action {
        Action::Toggle(id) => next.toggle(id),
        Action::Layout(layout) => next.layout = *layout,
        Action::Detail(detail) => next.detail = *detail,
        Action::Summary(summary) => next.summary = *summary,
        Action::Click(id, click) => next.providers.entry(id.clone()).or_default().click = *click,
        Action::Source(id, source) => next.providers.entry(id.clone()).or_default().source = *source,
        Action::Reload => next = Preferences::load(),
        Action::OpenData | Action::EditCustom => return,
    }
    if !matches!(action, Action::Reload) && next.save().is_err() {
        MessageBoxW(pill_hwnd(), wide("Halo could not save the preferences file.").as_ptr(), wide("Halo").as_ptr(), MB_OK | MB_ICONERROR);
        return;
    }
    let refetch = before.visible != next.visible || matches!(action, Action::Source(..) | Action::Reload);
    if refetch {
        let mut st = STATE.lock().unwrap();
        apply_custom_rows(&mut st, &next);
        for status in st.iter_mut() {
            let source = next.provider(&status.id).source;
            if source != before.provider(&status.id).source {
                status.plan = None;
                status.limits.clear();
                status.error = None;
                status.updated_at = None;
                status.open_only = source == Source::Shortcut || source == Source::Automatic && !providers::has_automatic_usage(&status.id);
            }
        }
    }
    *PREFS.lock().unwrap() = next;
    render_pill();
    restore_topmost(pill_hwnd());
    if refetch { spawn_fetch(); }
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
