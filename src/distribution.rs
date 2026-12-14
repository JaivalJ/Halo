//! Per-user installation and removal for the Windows bundle.

use crate::{launch, native_host, wide, RUN_KEY, RUN_VALUE};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::windows::{ffi::OsStringExt, fs::MetadataExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::{Registry::*, Threading::*};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_UNINSTALL: u32 = WM_APP + 16;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE_NAME: &str = "Halo.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Halo";
const EXTRACT_FIRST: &str = "Extract the ZIP first (right-click → Extract All), then open Halo.exe from the extracted folder.";
const UNINSTALLED: &str = "Halo is uninstalled. To remove the Chrome extension, open chrome://extensions and click Remove on Halo.";
const PORTABLE_REMOVAL: &str = "To remove this portable copy of Halo, close Halo and delete its folder yourself.";
const INSTALL_CHANGES: &str = concat!(
    "Halo copies its files to %LOCALAPPDATA%\\Programs\\Halo, adds a Start menu shortcut and an Installed apps entry, ",
    "and updates the Start with Windows entry if you enabled it.\n\n",
    "Both choices add a Chrome registry entry for your Windows account so the Halo extension can send readings to the widget. ",
    "Halo checks for updates only if you turn that on in Settings.\n\n",
    "Privacy policy\nhttps://github.com/JaivalJ/Halo/blob/main/PRIVACY.md",
);

struct Locations {
    install: PathBuf,
    shortcut: PathBuf,
    profile: PathBuf,
    webview: PathBuf,
}

impl Locations {
    fn new(local: &Path, roaming: &Path) -> Self {
        Self {
            install: local.join(r"Programs\Halo"),
            shortcut: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Halo.lnk"),
            profile: roaming.join("Halo"),
            webview: crate::webview::data_folder(local),
        }
    }

    fn current() -> io::Result<Self> {
        Ok(Self::new(&absolute_env("LOCALAPPDATA")?, &absolute_env("APPDATA")?))
    }

    fn pending_file(&self) -> PathBuf {
        self.install.with_file_name(".halo-uninstalling")
    }

    fn portable_choice(&self, exe: &Path) -> PathBuf {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        exe.hash(&mut hash);
        self.profile.join("portable").join(format!("{:016x}", hash.finish()))
    }

    fn uninstall_pending(&self) -> bool {
        fs::metadata(self.pending_file()).and_then(|m| m.modified()).ok()
            .and_then(|time| time.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(60))
    }
}

pub(crate) fn absolute_env(name: &str) -> io::Result<PathBuf> {
    env::var_os(name).map(PathBuf::from).filter(|path| {
        path.is_absolute() && path.parent().is_some()
            && !path.components().any(|part| part == std::path::Component::ParentDir)
    }).ok_or_else(|| io::Error::other(format!("Windows did not provide a valid {name} folder.")))
}

#[derive(Debug, PartialEq, Eq)]
enum LaunchLocation { Installed, Portable, Zip, Extracted }

fn launch_location(dir: &Path, installed: &Path, temp: &Path, extension_present: bool, portable: bool) -> LaunchLocation {
    if dir.as_os_str().eq_ignore_ascii_case(installed.as_os_str()) {
        LaunchLocation::Installed
    } else if !extension_present || dir.strip_prefix(temp).is_ok_and(|path| path.components().any(|part| {
        part.as_os_str().to_string_lossy().to_ascii_lowercase().contains(".zip")
    })) {
        LaunchLocation::Zip
    } else if portable {
        LaunchLocation::Portable
    } else {
        LaunchLocation::Extracted
    }
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn same_path(a: &Path, b: &Path) -> bool {
    let (a, b) = (resolved(a), resolved(b));
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn release_version(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let version = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some(version)
}

/// True when this invocation should exit before starting the widget.
pub fn handle_launch(open_settings: bool) -> bool {
    if env::var("HALO_NO_INSTALL_PROMPT").as_deref() == Ok("1") { return false; }
    let result = (|| {
        let locations = Locations::current()?;
        let exe = env::current_exe()?;
        let dir = exe.parent().unwrap();
        if locations.uninstall_pending() {
            launch::message("Halo is being uninstalled. Try again in a moment.");
            return Ok(true);
        }
        let marker = dir.join("portable");
        let saved_choice = locations.portable_choice(&resolved(&exe));
        let managed = dir.ancestors().any(|path| {
            path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("JaivalJ.Halo_"))
                && path.parent().and_then(Path::file_name).is_some_and(|name| name.eq_ignore_ascii_case("Packages"))
        });
        let location = launch_location(&resolved(dir), &resolved(&locations.install), &resolved(&env::temp_dir()),
            dir.join("extension/manifest.json").is_file(), marker.is_file() || saved_choice.is_file() || managed);
        match location {
            LaunchLocation::Installed | LaunchLocation::Portable => return Ok(false),
            LaunchLocation::Zip => { launch::message(EXTRACT_FIRST); return Ok(true); }
            LaunchLocation::Extracted => {}
        }

        let Some(_gate) = DistributionLock::acquire()? else { return Ok(true) };
        if locations.uninstall_pending() { return Ok(true); }
        let installed = locations.install.join(EXE_NAME);
        let prompt = if installed.is_file() {
            let installed_version = read_registry(UNINSTALL_KEY, Some("DisplayVersion"))
                .as_deref().and_then(release_version);
            if installed_version.zip(release_version(VERSION)).is_some_and(|(a, b)| a < b) {
                format!("Update the installed Halo to v{VERSION}?\n\n{INSTALL_CHANGES}")
            } else {
                return start(&installed, open_settings).map(|()| true);
            }
        } else {
            format!("Install Halo for this Windows account?\n\n{INSTALL_CHANGES}")
        };
        match install_choice(&prompt, installed.is_file()) {
            IDYES => install(&locations, &exe, open_settings).map(|()| true),
            IDNO => {
                fs::write(marker, []).or_else(|_| {
                    // Some extracted bundles are in read-only folders. Keep the choice per path.
                    fs::create_dir_all(saved_choice.parent().unwrap())?;
                    fs::write(saved_choice, [])
                })?;
                Ok(false)
            }
            _ => Ok(true),
        }
    })();
    match result {
        Ok(exit) => exit,
        Err(error) => {
            launch::message(&format!("Halo could not finish setting up. {error}"));
            true
        }
    }
}

fn install_choice(text: &str, update: bool) -> i32 {
    thread_local! { static LABEL: std::cell::Cell<&'static str> = const { std::cell::Cell::new("Install") }; }
    unsafe extern "system" fn rename_buttons(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HCBT_ACTIVATE as i32 {
            let hwnd = wp as HWND;
            LABEL.with(|label| { SetDlgItemTextW(hwnd, IDYES, wide(label.get()).as_ptr()); });
            SetDlgItemTextW(hwnd, IDNO, wide("Keep portable").as_ptr());
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
    LABEL.with(|label| label.set(if update { "Update" } else { "Install" }));
    unsafe {
        let hook = SetWindowsHookExW(WH_CBT, Some(rename_buttons), null_mut(), GetCurrentThreadId());
        let choice = MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Halo").as_ptr(), MB_YESNO | MB_ICONWARNING);
        if !hook.is_null() { UnhookWindowsHookEx(hook); }
        choice
    }
}

struct DistributionLock(HANDLE);

impl DistributionLock {
    fn acquire() -> io::Result<Option<Self>> {
        unsafe {
            let lock = CreateMutexW(null(), 1, wide("Halo.Distribution").as_ptr());
            if lock.is_null() { return Err(io::Error::last_os_error()); }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(lock);
                return Ok(None);
            }
            Ok(Some(Self(lock)))
        }
    }
}

impl Drop for DistributionLock {
    fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } }
}

fn start(exe: &Path, open_settings: bool) -> io::Result<()> {
    let mut command = Command::new(exe);
    command.current_dir(exe.parent().unwrap());
    if open_settings { command.arg("--settings"); }
    command.spawn().map(drop)
}

pub(crate) fn check_directory(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => Ok(()),
        Ok(_) => Err(io::Error::other(format!("Windows cannot manage this folder: {}", path.display()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn copy_directory(source: &Path, dest: &Path) -> io::Result<u64> {
    check_directory(source)?;
    fs::create_dir(dest)?;
    let mut bytes = 0;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        let metadata = fs::symlink_metadata(entry.path())?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other("The Halo bundle contains a linked file or folder."));
        }
        bytes += if metadata.is_dir() { copy_directory(&entry.path(), &target)? } else { fs::copy(entry.path(), target)? };
    }
    Ok(bytes)
}

fn copy_bundle(source_exe: &Path, bundle: &Path) -> io::Result<u64> {
    let source = source_exe.parent().unwrap();
    let extension = source.join("extension");
    check_directory(&extension)?;
    if !extension.join("manifest.json").is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound,
            "Keep the Halo Chrome extension folder (including manifest.json) beside Halo.exe and try again."));
    }
    let mut size = fs::copy(source_exe, bundle.join(EXE_NAME))?;
    for file in ["README.md", "LICENSE", "WebView2Loader.dll"] {
        let path = source.join(file);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => {
                size += fs::copy(path, bundle.join(file))?;
            }
            Ok(_) => return Err(io::Error::other(format!("The Halo bundle contains an invalid {file}."))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    size += copy_directory(&extension, &bundle.join("extension"))?;
    let licenses = source.join("licenses");
    match fs::symlink_metadata(&licenses) {
        Ok(_) => size += copy_directory(&licenses, &bundle.join("licenses"))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    Ok(size)
}

fn install(locations: &Locations, source_exe: &Path, open_settings: bool) -> io::Result<()> {
    let programs = locations.install.parent().unwrap();
    check_directory(programs)?;
    check_directory(&locations.install)?;
    fs::create_dir_all(programs)?;
    let stage = programs.join(format!(".halo-install-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let bundle = stage.join("bundle");
    let previous = stage.join("previous");
    let existed = locations.install.is_dir();
    let old_version = read_registry(UNINSTALL_KEY, Some("DisplayVersion"));
    let old_startup = read_registry(RUN_KEY, Some(RUN_VALUE));
    let result = (|| {
        fs::create_dir(&bundle)?;
        let size = copy_bundle(source_exe, &bundle)?;

        let stopped = match Widget::find()? { Some(widget) => { widget.stop()?; true } None => false };
        // If the swap fails after the widget was closed, relaunch the old install so Halo is not left closed.
        let restart_old = || if stopped && existed { let _ = start(&locations.install.join(EXE_NAME), false); };
        if existed {
            if let Err(error) = move_previous(&locations.install, &previous) {
                restart_old();
                return Err(error);
            }
        }
        if let Err(error) = fs::rename(&bundle, &locations.install) {
            if existed { fs::rename(&previous, &locations.install)?; restart_old(); }
            return Err(error);
        }

        let installed = locations.install.join(EXE_NAME);
        let result = (|| {
            register_install(locations, &installed, size)?;
            if old_startup.is_some() {
                RegistryKey::create(RUN_KEY)?.string(RUN_VALUE, &format!("\"{}\"", installed.display()))?;
            }
            start(&installed, open_settings)
        })();
        if let Err(error) = result {
            fs::rename(&locations.install, &bundle)?;
            if existed {
                fs::rename(&previous, &locations.install)?;
                if let Some(version) = old_version {
                    let _ = RegistryKey::create(UNINSTALL_KEY).and_then(|key| key.string("DisplayVersion", &version));
                }
            } else {
                let _ = delete_registry_key(UNINSTALL_KEY);
                let _ = fs::remove_file(&locations.shortcut);
            }
            if let Some(command) = old_startup {
                let _ = RegistryKey::create(RUN_KEY).and_then(|key| key.string(RUN_VALUE, &command));
            }
            return Err(error);
        }
        Ok(())
    })();
    // Keep the previous bundle if Windows blocked a restore.
    if result.is_ok() || !previous.exists() { let _ = fs::remove_dir_all(&stage); }
    result
}

fn move_previous(install: &Path, backup: &Path) -> io::Result<()> {
    // The settings server can still be exiting just after WM_CLOSE shuts down the widget.
    for _ in 0..10 {
        match fs::rename(install, backup) {
            Err(error) if matches!(error.raw_os_error().map(|code| code as u32), Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)) => {
                std::thread::sleep(Duration::from_millis(150));
            }
            result => return result,
        }
    }
    fs::rename(install, backup)
}

fn register_install(locations: &Locations, installed: &Path, size: u64) -> io::Result<()> {
    fs::create_dir_all(locations.shortcut.parent().unwrap())?;
    let powershell = absolute_env("SystemRoot")?.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let created = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", concat!(
            "$ErrorActionPreference = 'Stop'; ",
            "$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:HALO_SHORTCUT); ",
            "$link.TargetPath = $env:HALO_INSTALLED_EXE; ",
            "$link.WorkingDirectory = [IO.Path]::GetDirectoryName($link.TargetPath); $link.Save()",
        )])
        .env("HALO_SHORTCUT", &locations.shortcut).env("HALO_INSTALLED_EXE", installed)
        .creation_flags(CREATE_NO_WINDOW).status()?;
    if !created.success() { return Err(io::Error::other("Windows could not create the Start menu shortcut.")); }

    let key = RegistryKey::create(UNINSTALL_KEY)?;
    let command = format!("\"{}\"", installed.display());
    key.string("DisplayName", "Halo")?;
    key.string("Publisher", "JaivalJ")?;
    key.string("DisplayIcon", &command)?;
    key.string("InstallLocation", &locations.install.to_string_lossy())?;
    key.string("UninstallString", &format!("{command} --uninstall"))?;
    key.dword("NoModify", 1)?;
    key.dword("NoRepair", 1)?;
    key.dword("EstimatedSize", size.div_ceil(1024).min(u64::from(u32::MAX)) as u32)?;
    key.string("DisplayVersion", VERSION)
}

struct Widget { window: HWND, process: HANDLE }

impl Widget {
    fn find() -> io::Result<Option<Self>> {
        unsafe {
            let window = FindWindowW(wide("HaloPill").as_ptr(), null());
            if window.is_null() { return Ok(None); }
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() { return Err(io::Error::last_os_error()); }
            Ok(Some(Self { window, process }))
        }
    }

    fn exe(&self) -> io::Result<PathBuf> {
        let mut path = vec![0; 32768];
        let mut len = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(self.process, 0, path.as_mut_ptr(), &mut len) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OsString::from_wide(&path[..len as usize]).into())
    }

    fn stop(&self) -> io::Result<()> {
        unsafe {
            PostMessageW(self.window, WM_CLOSE, 0, 0);
            if WaitForSingleObject(self.process, 5000) == WAIT_OBJECT_0 { return Ok(()); }
        }
        Err(io::Error::other("Close the running Halo widget and try again."))
    }
}

impl Drop for Widget {
    fn drop(&mut self) { unsafe { CloseHandle(self.process); } }
}

#[derive(Debug, PartialEq, Eq)]
struct UninstallPlan {
    run_value: Option<(&'static str, &'static str)>,
    registry_keys: Vec<&'static str>,
    shortcut: Option<PathBuf>,
    profile: Option<PathBuf>,
    webview: Option<PathBuf>,
    install: Option<PathBuf>,
}

fn uninstall_plan(locations: &Locations, installed: bool, owns_run: bool, owns_host: bool, purge: bool) -> UninstallPlan {
    let mut registry_keys = Vec::new();
    if installed || owns_host { registry_keys.push(native_host::REGISTRY_KEY); }
    if installed { registry_keys.push(UNINSTALL_KEY); }
    UninstallPlan {
        run_value: owns_run.then_some((RUN_KEY, RUN_VALUE)),
        registry_keys,
        shortcut: installed.then(|| locations.shortcut.clone()),
        profile: purge.then(|| locations.profile.clone()),
        webview: purge.then(|| locations.webview.clone()),
        install: installed.then(|| locations.install.clone()),
    }
}

pub fn uninstall(window: Option<HWND>) {
    if let Err(error) = uninstall_current(window) {
        launch::message(&format!("Halo could not be uninstalled. {error}"));
    }
}

fn uninstall_current(window: Option<HWND>) -> io::Result<()> {
    let locations = Locations::current()?;
    let exe = env::current_exe()?;
    let installed = same_path(&exe, &locations.install.join(EXE_NAME));
    let widget = if window.is_none() { Widget::find()? } else { None };
    if let Some(widget) = &widget {
        if same_path(&exe, &widget.exe()?) {
            if unsafe { PostMessageW(widget.window, WM_UNINSTALL, 0, 0) } == 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(());
        }
        if !installed {
            launch::message(PORTABLE_REMOVAL);
            return Ok(());
        }
    }

    let Some(_gate) = DistributionLock::acquire()? else { return Ok(()) };
    if locations.uninstall_pending() { return Ok(()); }
    if installed {
        check_directory(locations.install.parent().unwrap())?;
        check_directory(&locations.install)?;
    }
    let owner = window.unwrap_or(null_mut());
    let confirm = |text: &str| unsafe {
        MessageBoxW(owner, wide(text).as_ptr(), wide("Halo").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND) == IDYES
    };
    if !confirm("Uninstall Halo? This removes Halo from this PC.") { return Ok(()); }
    let purge = confirm("Also delete Halo settings, saved readings, API keys, and Halo sign-in sessions?");
    let _webview = crate::webview::SessionLock::acquire_all().map_err(|error| {
        if error.kind() == io::ErrorKind::WouldBlock {
            io::Error::other("Close the Halo sign-in window or wait for the usage check, then try again.")
        } else { error }
    })?;
    if purge {
        check_directory(&locations.profile)?;
        check_directory(locations.webview.parent().unwrap())?;
        check_directory(&locations.webview)?;
    }

    let owns_run = read_registry(RUN_KEY, Some(RUN_VALUE)).as_deref().is_some_and(|command| {
        run_executable(command).is_some_and(|target| same_path(target, &exe))
    });
    let owns_host = read_registry(native_host::REGISTRY_KEY, None)
        .and_then(|manifest| fs::read(manifest).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|manifest| manifest["path"].as_str().is_some_and(|path| same_path(Path::new(path), &exe)));
    let plan = uninstall_plan(&locations, installed, owns_run, owns_host, purge);

    if let Some(widget) = widget { widget.stop()?; }
    if window.is_some() { crate::settings_web::close(); }
    let pending = plan.install.as_ref().map(|_| locations.pending_file());
    if let Some(path) = &pending {
        // Block a simultaneous launch while Windows releases the executable and removes its folder.
        remove_missing(fs::remove_file(path))?;
        fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    }
    if let Err(error) = execute_uninstall(&plan, pending.as_deref()) {
        if let Some(path) = pending { let _ = fs::remove_file(path); }
        return Err(error);
    }
    if let Some(window) = window { unsafe { PostMessageW(window, WM_CLOSE, 0, 0); } }
    Ok(())
}

fn run_executable(command: &str) -> Option<&Path> {
    let command = command.trim();
    let exe = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"')?.0
    } else {
        command
    };
    Some(Path::new(exe)).filter(|path| path.is_absolute())
}

fn execute_uninstall(plan: &UninstallPlan, pending: Option<&Path>) -> io::Result<()> {
    if let Some((key, value)) = plan.run_value {
        status(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(value).as_ptr()) }, true)?;
    }
    for key in &plan.registry_keys { delete_registry_key(key)?; }
    if let Some(path) = &plan.shortcut { remove_missing(fs::remove_file(path))?; }

    let system = absolute_env("SystemRoot")?.join("System32");
    let mut command = Command::new(system.join("cmd.exe"));
    // Delayed expansion substitutes paths after cmd parses shell metacharacters.
    command.current_dir(&system).creation_flags(CREATE_NO_WINDOW).args(["/d", "/v:on", "/c"])
        .raw_arg(concat!(
            r#".\PING.EXE -n 2 127.0.0.1 >nul"#,
            r#" & (if defined HALO_REMOVE_DIR for /L %i in (1,1,6) do @if exist "!HALO_REMOVE_DIR!" (rd /s /q "!HALO_REMOVE_DIR!" 2>nul & if exist "!HALO_REMOVE_DIR!" .\PING.EXE -n 2 127.0.0.1 >nul))"#,
            r#" & (if defined HALO_REMOVE_PROFILE if exist "!HALO_REMOVE_PROFILE!" rd /s /q "!HALO_REMOVE_PROFILE!" 2>nul)"#,
            r#" & (if defined HALO_REMOVE_WEBVIEW for /L %i in (1,1,6) do @if exist "!HALO_REMOVE_WEBVIEW!" (rd /s /q "!HALO_REMOVE_WEBVIEW!" 2>nul & if exist "!HALO_REMOVE_WEBVIEW!" .\PING.EXE -n 2 127.0.0.1 >nul))"#,
            r#" & (if defined HALO_REMOVE_DIR if exist "!HALO_REMOVE_DIR!" set "HALO_UNINSTALL_FAILED=1")"#,
            r#" & (if defined HALO_REMOVE_PROFILE if exist "!HALO_REMOVE_PROFILE!" set "HALO_UNINSTALL_FAILED=1")"#,
            r#" & (if defined HALO_REMOVE_WEBVIEW if exist "!HALO_REMOVE_WEBVIEW!" set "HALO_UNINSTALL_FAILED=1")"#,
            r#" & (if defined HALO_PENDING del /q "!HALO_PENDING!" 2>nul)"#,
            r#" & .\WindowsPowerShell\v1.0\powershell.exe -NoProfile -NonInteractive -Command "Add-Type -AssemblyName System.Windows.Forms; $message = $env:HALO_REMOVAL_MESSAGE; if ($env:HALO_UNINSTALL_FAILED) { $message = 'Halo could not remove all files. Close Halo and try again.' }; [void][System.Windows.Forms.MessageBox]::Show($message, 'Halo')""#,
        ));
    for (name, path) in [("HALO_REMOVE_DIR", plan.install.as_deref()), ("HALO_REMOVE_PROFILE", plan.profile.as_deref()),
        ("HALO_REMOVE_WEBVIEW", plan.webview.as_deref()), ("HALO_PENDING", pending)] {
        if let Some(path) = path { command.env(name, path); } else { command.env_remove(name); }
    }
    let message = if plan.install.is_some() { UNINSTALLED.to_owned() } else {
        format!("{PORTABLE_REMOVAL}\n\nTo remove the Chrome extension, open chrome://extensions and click Remove on Halo.")
    };
    command.env_remove("HALO_UNINSTALL_FAILED").env("HALO_REMOVAL_MESSAGE", message).spawn().map(drop)
}

fn remove_missing(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
}

fn status(code: WIN32_ERROR, missing_ok: bool) -> io::Result<()> {
    if code == ERROR_SUCCESS || (missing_ok && matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

fn delete_registry_key(path: &str) -> io::Result<()> {
    status(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(path).as_ptr()) }, true)
}

fn read_registry(path: &str, name: Option<&str>) -> Option<String> {
    let path = wide(path);
    let name = name.map(wide);
    let name = name.as_ref().map_or(null(), |name| name.as_ptr());
    let mut length = 0;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name, RRF_RT_REG_SZ, null_mut(), null_mut(), &mut length) != ERROR_SUCCESS {
            return None;
        }
        let mut value = vec![0u16; (length as usize).div_ceil(2)];
        if RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name, RRF_RT_REG_SZ, null_mut(), value.as_mut_ptr().cast(), &mut length) != ERROR_SUCCESS {
            return None;
        }
        let end = value.iter().position(|&ch| ch == 0).unwrap_or(value.len());
        String::from_utf16(&value[..end]).ok()
    }
}

struct RegistryKey(HKEY);

impl RegistryKey {
    fn create(path: &str) -> io::Result<Self> {
        let mut key = null_mut();
        status(unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, null_mut(), 0,
            KEY_SET_VALUE, null_mut(), &mut key, null_mut()) }, false)?;
        Ok(Self(key))
    }

    fn string(&self, name: &str, value: &str) -> io::Result<()> {
        let value = wide(value);
        status(unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) }, false)
    }

    fn dword(&self, name: &str, value: u32) -> io::Result<()> {
        let value = value.to_le_bytes();
        status(unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, REG_DWORD, value.as_ptr(), 4) }, false)
    }
}

impl Drop for RegistryKey {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_installed_portable_extracted_and_zip_launches() {
        let install = Path::new(r"C:\Local\Programs\Halo");
        let temp = Path::new(r"C:\Local\Temp");
        let extracted = Path::new(r"C:\Downloads\Halo");
        let zip = Path::new(r"C:\Local\Temp\Temp1_Halo-0.8.0-windows-x64.ZIP\Halo");
        assert_eq!(launch_location(install, install, temp, true, false), LaunchLocation::Installed);
        assert_eq!(launch_location(extracted, install, temp, true, true), LaunchLocation::Portable);
        assert_eq!(launch_location(extracted, install, temp, true, false), LaunchLocation::Extracted);
        assert_eq!(launch_location(extracted, install, temp, false, false), LaunchLocation::Zip);
        assert_eq!(launch_location(zip, install, temp, true, false), LaunchLocation::Zip);
        assert_eq!(launch_location(&temp.join("qa/Halo"), install, temp, true, false), LaunchLocation::Extracted);
    }

    #[test]
    fn install_bundle_requires_extension_and_copies_a_loader_without_optional_notices() {
        let root = env::temp_dir().join(format!("halo-install-test-{}", std::process::id()));
        let source = root.join("source");
        let bundle = root.join("bundle");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&bundle).unwrap();
        let exe = source.join(EXE_NAME);
        fs::write(&exe, b"exe").unwrap();
        fs::write(source.join("WebView2Loader.dll"), b"loader").unwrap();
        let error = copy_bundle(&exe, &bundle).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("extension folder"));

        fs::create_dir(source.join("extension")).unwrap();
        fs::write(source.join("extension/manifest.json"), b"{}").unwrap();
        assert_eq!(copy_bundle(&exe, &bundle).unwrap(), 11);
        assert_eq!(fs::read(bundle.join("WebView2Loader.dll")).unwrap(), b"loader");
        assert!(bundle.join("extension/manifest.json").is_file());
        for optional in ["README.md", "LICENSE", "licenses"] {
            assert!(!bundle.join(optional).exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uninstall_targets_only_the_fixed_install_and_owned_portable_integration() {
        let locations = Locations::new(Path::new(r"C:\Local"), Path::new(r"C:\Roaming"));
        assert_eq!(uninstall_plan(&locations, true, true, false, false), UninstallPlan {
            run_value: Some((RUN_KEY, RUN_VALUE)),
            registry_keys: vec![native_host::REGISTRY_KEY, UNINSTALL_KEY],
            shortcut: Some(PathBuf::from(r"C:\Roaming\Microsoft\Windows\Start Menu\Programs\Halo.lnk")),
            profile: None, webview: None,
            install: Some(PathBuf::from(r"C:\Local\Programs\Halo")),
        });
        let purge = uninstall_plan(&locations, true, false, false, true);
        assert_eq!(purge.run_value, None);
        assert_eq!(purge.profile, Some(PathBuf::from(r"C:\Roaming\Halo")));
        assert_eq!(purge.webview, Some(PathBuf::from(r"C:\Local\Halo\WebView2")));
        assert_eq!(uninstall_plan(&locations, false, false, false, false), UninstallPlan {
            run_value: None, registry_keys: vec![], shortcut: None, profile: None, webview: None, install: None,
        });
        let portable = uninstall_plan(&locations, false, true, true, true);
        assert_eq!(portable.registry_keys, vec![native_host::REGISTRY_KEY]);
        assert_eq!(portable.run_value, Some((RUN_KEY, RUN_VALUE)));
        assert_eq!(portable.profile, Some(locations.profile));
        assert_eq!(portable.webview, Some(locations.webview));
        assert_eq!(portable.install, None);
    }

    #[test]
    fn reads_halo_run_commands_and_compares_numeric_release_versions() {
        let exe = Path::new(r"C:\Local\Programs\Halo\Halo.exe");
        assert_eq!(run_executable(r#""C:\Local\Programs\Halo\Halo.exe" --settings"#), Some(exe));
        assert_eq!(run_executable(r"C:\Local\Programs\Halo\Halo.exe"), Some(exe));
        assert_eq!(run_executable("Halo.exe"), None);
        assert!(release_version("0.7.10") < release_version("0.8.0"));
        assert!(release_version("0.10.0") > release_version("0.8.0"));
    }
}
