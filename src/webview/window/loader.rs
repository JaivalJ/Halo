use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{PCWSTR, PWSTR, Result};

#[cfg(target_env = "msvc")]
pub(super) struct Loader;

#[cfg(target_env = "msvc")]
impl Loader {
    pub(super) fn load() -> Option<Self> { Some(Self) }

    pub(super) unsafe fn runtime_version(&self, version: *mut PWSTR) -> Result<()> {
        GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), version)
    }

    pub(super) unsafe fn environment(&self, profile: PCWSTR, handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Result<()> {
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), profile, None, handler)
    }
}

#[cfg(target_env = "gnu")]
pub(super) use gnu::Loader;

#[cfg(target_env = "gnu")]
mod gnu {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows::core::{HRESULT, Interface};
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    type GetVersion = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
    type CreateEnvironment = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

    pub(crate) struct Loader {
        library: HMODULE,
        get_version: GetVersion,
        create_environment: CreateEnvironment,
    }

    impl Loader {
        pub(crate) fn load() -> Option<Self> {
            let path = std::env::current_exe().ok()?.with_file_name("WebView2Loader.dll");
            let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // GNU uses the SDK's shared loader. Keep it out of the widget's import table.
            unsafe {
                let library = LoadLibraryExW(path.as_ptr(), null_mut(),
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
                if library.is_null() { return None; }
                let version = GetProcAddress(library, c"GetAvailableCoreWebView2BrowserVersionString".as_ptr().cast());
                let create = GetProcAddress(library, c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast());
                match (version, create) {
                    (Some(version), Some(create)) => Some(Self {
                        library,
                        get_version: std::mem::transmute::<_, GetVersion>(version),
                        create_environment: std::mem::transmute::<_, CreateEnvironment>(create),
                    }),
                    _ => { FreeLibrary(library); None }
                }
            }
        }

        pub(crate) unsafe fn runtime_version(&self, version: *mut PWSTR) -> Result<()> {
            (self.get_version)(PCWSTR::null(), version).ok()
        }

        pub(crate) unsafe fn environment(&self, profile: PCWSTR, handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Result<()> {
            (self.create_environment)(PCWSTR::null(), profile, null_mut(), handler.as_raw()).ok()
        }
    }

    impl Drop for Loader {
        fn drop(&mut self) { unsafe { FreeLibrary(self.library); } }
    }
}
