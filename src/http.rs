//! Minimal HTTPS GET on top of WinHTTP (built into Windows: OS TLS, system proxy).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Networking::WinHttp::*;

pub enum Error {
    Status(u16),
    RateLimited(Option<Duration>),
    Network,
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn check(h: *mut c_void) -> Result<Handle, Error> {
    if h.is_null() { Err(Error::Network) } else { Ok(Handle(h)) }
}

fn ok(b: i32) -> Result<(), Error> {
    if b == 0 { Err(Error::Network) } else { Ok(()) }
}

pub fn get(host: &str, path: &str, headers: &[(&str, &str)]) -> Result<String, Error> {
    unsafe {
        let session = check(WinHttpOpen(
            wide("halo/0.1").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000);

        let conn = check(WinHttpConnect(session.0, wide(host).as_ptr(), INTERNET_DEFAULT_HTTPS_PORT as _, 0))?;
        let req = check(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        ok(WinHttpSetOption(
            req.0, WINHTTP_OPTION_REDIRECT_POLICY,
            &redirect_policy as *const u32 as *const c_void,
            std::mem::size_of_val(&redirect_policy) as u32,
        ))?;

        let header_text: String = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
        let header_w = wide(&header_text);
        ok(WinHttpSendRequest(req.0, header_w.as_ptr(), u32::MAX, null(), 0, 0, 0))?;
        ok(WinHttpReceiveResponse(req.0, null_mut()))?;

        let mut status: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        ok(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut u32 as *mut c_void,
            &mut size,
            null_mut(),
        ))?;
        if status == 429 {
            return Err(Error::RateLimited(retry_after(req.0)));
        }
        if !(200..300).contains(&status) {
            return Err(Error::Status(status as u16));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            ok(WinHttpQueryDataAvailable(req.0, &mut avail))?;
            if avail == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + avail as usize, 0u8);
            let mut read: u32 = 0;
            ok(WinHttpReadData(req.0, body[start..].as_mut_ptr() as *mut c_void, avail, &mut read))?;
            body.truncate(start + read as usize);
        }

        String::from_utf8(body).map_err(|_| Error::Network)
    }
}

unsafe fn retry_after(request: *mut c_void) -> Option<Duration> {
    let mut text = [0u16; 96];
    let mut size = std::mem::size_of_val(&text) as u32;
    if WinHttpQueryHeaders(request, WINHTTP_QUERY_RETRY_AFTER, null(), text.as_mut_ptr().cast(), &mut size, null_mut()) == 0 {
        return None;
    }
    let end = text.iter().position(|&ch| ch == 0).unwrap_or(text.len());
    if let Ok(seconds) = String::from_utf16_lossy(&text[..end]).trim().parse::<u32>() {
        return Some(Duration::from_secs(u64::from(seconds)));
    }
    let mut when: SYSTEMTIME = std::mem::zeroed();
    if WinHttpTimeToSystemTime(text.as_ptr(), &mut when) == 0 {
        return None;
    }
    let iso = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        when.wYear, when.wMonth, when.wDay, when.wHour, when.wMinute, when.wSecond);
    let after = crate::timefmt::parse_iso(&iso)?.saturating_sub(crate::timefmt::now()).max(0);
    Some(Duration::from_secs(after as u64))
}
