use super::{Site, GOOGLE_SIGNIN, RUNTIME_DOWNLOAD};
use crate::{launch, wide};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND as ComHwnd, RECT as ComRect};
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod loader;
use loader::Loader;

pub(super) enum Outcome {
    Reading(Value),
    Failure(&'static str, &'static str),
    MissingRuntime,
    MissingLoader,
    Cancelled,
}

const CANCEL: usize = 1;
const POLL_TIMEOUT: Duration = Duration::from_secs(30);
const SIGNIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

pub(super) fn run(site: &Site, profile: &Path, visible: bool) -> Outcome {
    // Only this worker owns COM and its UI thread. Ignore process-level WebView2 profile overrides.
    for key in ["WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] {
        std::env::remove_var(key);
    }
    let Some(loader) = Loader::load() else { return Outcome::MissingLoader };
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return Outcome::Failure("unreadable", "request_failed");
        }
        let outcome = run_com(&loader, site, profile, visible);
        CoUninitialize();
        outcome
    }
}

unsafe fn run_com(loader: &Loader, site: &Site, profile: &Path, visible: bool) -> Outcome {
    let mut version = PWSTR::null();
    if let Err(error) = loader.runtime_version(&mut version) {
        return if matches!(error.code().0 as u32, 0x80070002 | 0x8007007E) {
            Outcome::MissingRuntime
        } else {
            Outcome::Failure("unreadable", "request_failed")
        };
    }
    drop(CoTaskMemPWSTR::from(version));
    let Some(window) = Window::new(site, visible) else { return Outcome::Failure("unreadable", "request_failed") };
    let deadline = Instant::now() + POLL_TIMEOUT;
    let browser = match Browser::new(loader, &window, profile, deadline) {
        Ok(browser) => browser,
        Err(outcome) => return outcome,
    };
    let deadline = if visible { Instant::now() + SIGNIN_TIMEOUT } else { deadline };
    browser.read(&window, site, visible, deadline)
}

pub(super) fn runtime_help() {
    let text = format!("The Microsoft Edge WebView2 Runtime is required to sign in inside Halo.\n\nOpen Microsoft's runtime download page?\n\n{RUNTIME_DOWNLOAD}");
    unsafe {
        if MessageBoxW(null_mut(), wide(&text).as_ptr(), wide("Halo").as_ptr(),
            MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND) == IDYES
        {
            launch::shell_open(RUNTIME_DOWNLOAD, None, false);
        }
    }
}

struct Window {
    hwnd: HWND,
    cancel: HWND,
}

impl Window {
    unsafe fn new(site: &Site, visible: bool) -> Option<Self> {
        let instance = GetModuleHandleW(null());
        let class = wide("HaloWebViewSignIn");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 { return None; }
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide(&format!("Sign in to {} — Halo", site.name)).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 720, 760,
            null_mut(), null_mut(), instance, null());
        if hwnd.is_null() { return None; }
        let mut window = Self { hwnd, cancel: null_mut() };
        if SetTimer(hwnd, 1, 250, None) == 0 { return None; }
        if visible {
            window.cancel = CreateWindowExW(0, wide("BUTTON").as_ptr(), wide("Cancel").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP, 8, 8, 94, 26,
                hwnd, CANCEL as _, instance, null());
            if window.cancel.is_null() { return None; }
            ShowWindow(hwnd, SW_SHOW);
        }
        Some(window)
    }

    unsafe fn step(&self, deadline: Instant) -> Result<(), Outcome> {
        if Instant::now() >= deadline { return Err(Outcome::Failure("unreadable", "request_failed")); }
        let mut msg: MSG = std::mem::zeroed();
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            0 => Err(Outcome::Cancelled),
            -1 => Err(Outcome::Failure("unreadable", "request_failed")),
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                Ok(())
            }
        }
    }

    fn wait<T>(&self, slot: &RefCell<Option<T>>, deadline: Instant) -> Result<T, Outcome> {
        loop {
            if let Some(result) = slot.take() { return Ok(result); }
            unsafe { self.step(deadline)?; }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) { unsafe { DestroyWindow(self.hwnd); } }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_CLOSE || message == WM_COMMAND && wp & 0xFFFF == CANCEL {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, message, wp, lp)
}

struct Browser {
    controller: ICoreWebView2Controller,
    process: HANDLE,
}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
            if !self.process.is_null() {
                WaitForSingleObject(self.process, 2_000);
                CloseHandle(self.process);
            }
        }
    }
}

impl Browser {
    unsafe fn new(loader: &Loader, window: &Window, profile: &Path, deadline: Instant) -> Result<Self, Outcome> {
        let failed = || Outcome::Failure("unreadable", "request_failed");
        std::fs::create_dir_all(profile).map_err(|_| failed())?;
        let result = Rc::new(RefCell::new(None));
        let done = result.clone();
        let path: Vec<_> = profile.as_os_str().encode_wide().chain(Some(0)).collect();
        loader.environment(PCWSTR(path.as_ptr()),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                done.replace(Some(hr.ok().and(env)));
                Ok(())
            }))).map_err(|_| failed())?;
        let env = window.wait(&result, deadline)?.ok_or_else(failed)?;
        let env_folder = env.cast::<ICoreWebView2Environment7>().map_err(|_| failed())?;
        let actual = read_string(|value| env_folder.UserDataFolder(value)).map_err(|_| failed())?;
        if !std::fs::canonicalize(&actual).ok().zip(std::fs::canonicalize(profile).ok())
            .is_some_and(|(actual, wanted)| actual == wanted)
        {
            return Err(failed());
        }
        let result = Rc::new(RefCell::new(None));
        let done = result.clone();
        env.CreateCoreWebView2Controller(ComHwnd(window.hwnd),
            &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, controller| {
                done.replace(Some(hr.ok().and(controller)));
                Ok(())
            }))).map_err(|_| failed())?;
        let controller = window.wait(&result, deadline)?.ok_or_else(failed)?;
        let mut browser = Self { controller, process: null_mut() };
        let mut pid = 0;
        if browser.controller.CoreWebView2().and_then(|view| view.BrowserProcessId(&mut pid)).is_ok() && pid != 0 {
            browser.process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        }
        Ok(browser)
    }

    unsafe fn read(&self, window: &Window, site: &Site, visible: bool, deadline: Instant) -> Outcome {
        match self.read_inner(window, site, visible, deadline) {
            Ok(outcome) => outcome,
            Err(_) => Outcome::Failure("unreadable", "request_failed"),
        }
    }

    unsafe fn read_inner(&self, window: &Window, site: &Site, visible: bool, deadline: Instant) -> windows::core::Result<Outcome> {
        let view = self.controller.CoreWebView2()?;
        let settings = view.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings4>() {
            settings.SetIsPasswordAutosaveEnabled(false)?;
            settings.SetIsGeneralAutofillEnabled(false)?;
        }
        let events = Events::install(&view, *site, visible)?;
        self.controller.SetIsVisible(visible)?;
        let url = wide(&format!("{}/", site.origin));
        view.Navigate(PCWSTR(url.as_ptr()))?;
        let source = wide(&format!("{}({})", include_str!("probe.js"), site.probe));
        let mut next_probe = Instant::now();
        let mut last_bounds = None;
        loop {
            let mut bounds: RECT = std::mem::zeroed();
            if GetClientRect(window.hwnd, &mut bounds) != 0 {
                let height = (bounds.bottom - if visible { 42 } else { 0 }).max(0);
                if last_bounds != Some((bounds.right, height)) {
                    last_bounds = Some((bounds.right, height));
                    self.controller.SetBounds(ComRect { left: 0, top: 0, right: bounds.right, bottom: height })?;
                    if visible { MoveWindow(window.cancel, 8, height + 8, 94, 26, 1); }
                }
            }
            if events.google.replace(false) && visible {
                MessageBoxW(window.hwnd, wide(GOOGLE_SIGNIN).as_ptr(), wide("Halo").as_ptr(), MB_OK | MB_ICONINFORMATION);
            }
            if let Some(target) = events.popup.take() {
                view.Navigate(PCWSTR(wide(&target).as_ptr()))?;
            }
            if let Some(outcome) = events.reading.take() {
                if !visible || matches!(outcome, Outcome::Reading(_)) { return Ok(outcome); }
            }
            if let Some(success) = events.loaded.take() {
                if !success && !visible { return Ok(Outcome::Failure("unreadable", "request_failed")); }
                next_probe = Instant::now();
            }
            if Instant::now() >= next_probe && usage_origin(&read_string(|uri| view.Source(uri))?, site) {
                next_probe = Instant::now() + Duration::from_secs(5);
                view.ExecuteScript(PCWSTR(source.as_ptr()), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
            }
            if let Err(outcome) = window.step(deadline) { return Ok(outcome); }
        }
    }
}

struct Events {
    google: Rc<Cell<bool>>,
    popup: Rc<RefCell<Option<String>>>,
    reading: Rc<RefCell<Option<Outcome>>>,
    loaded: Rc<Cell<Option<bool>>>,
}

impl Events {
    unsafe fn install(view: &ICoreWebView2, site: Site, visible: bool) -> windows::core::Result<Self> {
        let result = Self {
            google: Rc::default(), popup: Rc::default(), reading: Rc::default(), loaded: Rc::default(),
        };
        let google = result.google.clone();
        let reading = result.reading.clone();
        let mut token = EventRegistrationToken::default();
        view.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let uri = read_string(|uri| args.Uri(uri))?;
                let signin = site.signin_origins.iter().any(|origin| in_origin(&uri, origin));
                let blocked = !(usage_origin(&uri, &site) || visible && signin);
                if blocked {
                    args.SetCancel(true)?;
                    if in_origin(&uri, "https://accounts.google.com") { google.set(true); }
                    if !visible && signin {
                        reading.replace(Some(Outcome::Failure("signed_out", "authentication")));
                    }
                }
            }
            Ok(())
        })), &mut token)?;
        let google = result.google.clone();
        view.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                if in_origin(&read_string(|uri| args.Uri(uri))?, "https://accounts.google.com") {
                    args.SetCancel(true)?;
                    google.set(true);
                }
            }
            Ok(())
        })), &mut token)?;
        let google = result.google.clone();
        let popup = result.popup.clone();
        view.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let uri = read_string(|uri| args.Uri(uri))?;
                args.SetHandled(true)?;
                if in_origin(&uri, "https://accounts.google.com") {
                    google.set(true);
                } else if visible && (usage_origin(&uri, &site)
                    || site.signin_origins.iter().any(|origin| in_origin(&uri, origin))) {
                    popup.replace(Some(uri));
                }
            }
            Ok(())
        })), &mut token)?;
        let reading = result.reading.clone();
        let decode = site.decode;
        view.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                if usage_origin(&read_string(|uri| args.Source(uri))?, &site) {
                    let data = read_string(|value| args.WebMessageAsJson(value))?;
                    if let Ok(data) = serde_json::from_str::<Value>(&data) {
                        let outcome = if let Some(quota) = data.get("quota") {
                            decode(quota).map_or(Outcome::Failure("unreadable", "invalid_response"), Outcome::Reading)
                        } else {
                            match data["detail"].as_str() {
                                Some("authentication") if data["error"] == "signed_out" => Outcome::Failure("signed_out", "authentication"),
                                Some("http_status") => Outcome::Failure("unreadable", "http_status"),
                                Some("invalid_response") => Outcome::Failure("unreadable", "invalid_response"),
                                Some("request_failed") => Outcome::Failure("unreadable", "request_failed"),
                                _ => return Ok(()),
                            }
                        };
                        reading.replace(Some(outcome));
                    }
                }
            }
            Ok(())
        })), &mut token)?;
        let loaded = result.loaded.clone();
        view.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut success = false.into();
                args.IsSuccess(&mut success)?;
                loaded.set(Some(success.as_bool()));
            }
            Ok(())
        })), &mut token)?;
        Ok(result)
    }
}

fn read_string(read: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> windows::core::Result<String> {
    let mut value = PWSTR::null();
    read(&mut value)?;
    Ok(CoTaskMemPWSTR::from(value).to_string())
}

fn in_origin(uri: &str, origin: &str) -> bool {
    uri == origin || uri.strip_prefix(origin).is_some_and(|suffix| suffix.starts_with(['/', '?', '#']))
}

fn usage_origin(uri: &str, site: &Site) -> bool {
    in_origin(uri, site.origin) || site.alternate_origin.is_some_and(|origin| in_origin(uri, origin))
}
