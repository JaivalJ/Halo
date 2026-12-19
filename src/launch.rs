//! Shell integration runs in a short-lived process so the widget can stay small.

use crate::{preferences::{Click, Preferences}, providers, wide};
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::process::{Command, Stdio};
use std::ptr::null;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, MessageBoxW, MB_ICONINFORMATION, MB_OK, SW_SHOWNORMAL};

mod packages;

const PERPLEXITY_FAMILY: &str = "PerplexityAI.PerplexityApp_3jh4kjrg4dzr2";

pub fn desktop_registered(app_id: &str) -> bool {
    app_id.split_once('!').is_some_and(|(family, _)| {
        packages::applications(family).iter().any(|id| id == app_id)
    })
}

pub fn worker(mode: &str) -> io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg(mode).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

pub fn provider(id: &str) -> io::Result<()> {
    worker("--open-provider")?.arg(id).spawn().map(drop)
}

pub fn settings_url(url: &str) -> io::Result<()> {
    let mut child = worker("--open-settings-url")?.stdin(Stdio::piped()).spawn()?;
    child.stdin.take().ok_or_else(|| io::Error::other("Missing launch pipe"))?.write_all(url.as_bytes())
}

pub fn open_update() -> io::Result<()> {
    worker("--open-update")?.spawn().map(drop)
}

pub fn run_open_update() {
    if let Some((_, url)) = crate::updates::available() {
        shell_open(&url, None, false);
    }
}

struct ShellApartment(bool);

impl ShellApartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) } >= 0)
    }
}

impl Drop for ShellApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) fn shell_open(target: &str, args: Option<&str>, quiet: bool) -> bool {
    let _com = ShellApartment::enter();
    let target = wide(target);
    let args = args.map(wide);
    unsafe {
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | if quiet { SEE_MASK_FLAG_NO_UI } else { 0 };
        info.lpFile = target.as_ptr();
        info.lpParameters = args.as_ref().map_or(null(), |args| args.as_ptr());
        info.nShow = SW_SHOWNORMAL;
        ShellExecuteExW(&mut info) != 0
    }
}

pub fn message(text: &str) {
    unsafe {
        let pill = FindWindowW(wide("HaloPill").as_ptr(), null());
        MessageBoxW(pill, wide(text).as_ptr(), wide("Halo").as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

pub fn run_settings_url() {
    let mut url = String::new();
    let read = io::stdin().take(256).read_to_string(&mut url).is_ok();
    if read && url.starts_with("http://127.0.0.1:")
        && (setup_chrome(&url) || shell_open(&url, None, true))
    {
        return;
    }
    message("Halo could not open settings in your browser.");
}

pub fn setup_chrome(url: &str) -> bool {
    shell_open("chrome.exe", Some(&format!("\"{url}\"")), true)
}

pub fn setup_cli(command: &str) -> bool {
    shell_open("cmd.exe", Some(&format!("/d /k {command}")), true)
}

pub fn run_provider(id: &str) {
    let prefs = Preferences::load();
    let click = prefs.provider(id).click;
    if click == Click::None { return; }
    if click == Click::Chat {
        shell_open(providers::codex::CHAT_URL, None, false);
        return;
    }
    if click == Click::Cli {
        if let Some(command) = providers::catalog::command(id) {
            shell_open("cmd.exe", Some(&format!("/d /k {command}")), false);
        }
        return;
    }
    if id == "perplexity" && matches!(click, Click::Automatic | Click::PerplexityApp) {
        if packages::applications(PERPLEXITY_FAMILY).into_iter()
            .any(|app| shell_open(&format!("shell:AppsFolder\\{app}"), None, true))
        {
            return;
        }
        if click == Click::PerplexityApp {
            message("Windows could not open Perplexity. Check that the Perplexity desktop app from Microsoft Store is installed.");
            return;
        }
    }
    let target = providers::all().iter().find(|p| p.id() == id).map(|p| p.open());
    if let Some(app) = target.and_then(|open| open.app_id).filter(|_| matches!(click, Click::Automatic | Click::Desktop)) {
        if (id != "muse" || desktop_registered(app))
            && shell_open(&format!("shell:AppsFolder\\{app}"), None, true) { return; }
    }
    if click == Click::Desktop {
        message("Windows could not open the desktop app. Check that it is installed.");
    } else if let Some(url) = prefs.custom.get(id).map(|p| p.url.as_str()).or(target.and_then(|p| p.url)) {
        shell_open(url, None, false);
    }
}
