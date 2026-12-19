use crate::wide;
use std::{io, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS}, System::Registry::*};

const KEY: &str = r"Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments";
const VALUE: &str = "Muse.Root.exe";
const ARGUMENT: &str = "--remote-debugging-port=9333";

pub fn enabled() -> bool {
    read(KEY, VALUE).is_some_and(|value| value.split_ascii_whitespace().any(|arg| arg == ARGUMENT))
}

pub fn set_enabled(on: bool) -> io::Result<()> {
    set(KEY, VALUE, on)
}

fn read(path: &str, name: &str) -> Option<String> {
    let path = wide(path);
    let name = wide(name);
    let mut size = 0;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut size)
            != ERROR_SUCCESS || size > 64 * 1024 { return None; }
        let mut value = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), value.as_mut_ptr().cast(), &mut size)
            != ERROR_SUCCESS { return None; }
        let end = value.iter().position(|&ch| ch == 0).unwrap_or(value.len());
        String::from_utf16(&value[..end]).ok()
    }
}

fn set(path: &str, name: &str, on: bool) -> io::Result<()> {
    let path = wide(path);
    let name = wide(name);
    let code = unsafe {
        if on {
            let mut key = null_mut();
            let code = RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut key, null_mut());
            if code != ERROR_SUCCESS { return Err(io::Error::from_raw_os_error(code as i32)); }
            let value = wide(ARGUMENT);
            let code = RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
            RegCloseKey(key);
            code
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr())
        }
    };
    if code == ERROR_SUCCESS || !on && matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) { Ok(()) }
    else { Err(io::Error::from_raw_os_error(code as i32)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enables_and_removes_only_the_named_value() {
        let path = format!(r"Software\HaloMusePolicyTest-{}", std::process::id());
        set(&path, "Other.exe", true).unwrap();
        set(&path, VALUE, true).unwrap();
        assert_eq!(read(&path, VALUE).as_deref(), Some(ARGUMENT));
        set(&path, VALUE, false).unwrap();
        set(&path, VALUE, false).unwrap();
        assert_eq!(read(&path, VALUE), None);
        assert_eq!(read(&path, "Other.exe").as_deref(), Some(ARGUMENT));
        set(&path, "Other.exe", false).unwrap();
        assert_eq!(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&path).as_ptr()) }, ERROR_SUCCESS);
    }
}
