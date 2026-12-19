//! Minimal HTTPS GET on top of WinHTTP (built into Windows: OS TLS, system proxy).

use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::process::Stdio;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Networking::WinHttp::*;

const MAX_REQUEST: u64 = 64 * 1024;
const MAX_BODY: usize = 1024 * 1024;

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
    let request = serde_json::json!({"host": host, "path": path, "headers": headers});
    let mut child = crate::launch::worker("--http-get").map_err(|_| Error::Network)?
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|_| Error::Network)?;
    let sent = child.stdin.take().is_some_and(|mut pipe| serde_json::to_writer(&mut pipe, &request).is_ok());
    let output = child.wait_with_output().map_err(|_| Error::Network)?;
    if !sent || !output.status.success() { return Err(Error::Network); }
    let mut response = output.stdout;
    let status = u16::from_le_bytes(response.get(..2).ok_or(Error::Network)?.try_into().unwrap());
    match status {
        0 => Err(Error::Network),
        200 => {
            response.drain(..2);
            String::from_utf8(response).map_err(|_| Error::Network)
        }
        429 => {
            let retry = response.get(2..10).and_then(|data| data.try_into().ok())
                .map(u64::from_le_bytes).map(Duration::from_secs);
            Err(Error::RateLimited(retry))
        }
        other => Err(Error::Status(other)),
    }
}

fn worker_request() -> Result<String, Error> {
    let mut request = Vec::new();
    io::stdin().take(MAX_REQUEST + 1).read_to_end(&mut request).map_err(|_| Error::Network)?;
    if request.len() > MAX_REQUEST as usize { return Err(Error::Network); }
    let data: serde_json::Value = serde_json::from_slice(&request).map_err(|_| Error::Network)?;
    let host = data["host"].as_str().ok_or(Error::Network)?;
    let path = data["path"].as_str().ok_or(Error::Network)?;
    if !matches!((host, path), ("api.anthropic.com", "/api/oauth/usage") | ("chatgpt.com", "/backend-api/wham/usage"))
        && !crate::providers::accounts::serves(host, path) {
        return Err(Error::Network);
    }
    let headers: Option<Vec<_>> = data["headers"].as_array().ok_or(Error::Network)?.iter().map(|header| {
        let name = header[0].as_str()?;
        let value = header[1].as_str()?;
        if matches!(name, "Authorization" | "anthropic-beta" | "anthropic-version" | "ChatGPT-Account-Id"
            | "Accept" | "xi-api-key" | "x-api-key" | "Api-Key" | "x-key" | "X-Runway-Version")
            && value.is_ascii() && !value.chars().any(char::is_control) {
            Some((name, value))
        } else {
            None
        }
    }).collect();
    direct_get(host, path, &headers.ok_or(Error::Network)?)
}

pub fn run_worker() {
    let mut output = io::stdout().lock();
    let _ = match worker_request() {
        Ok(body) => output.write_all(&200_u16.to_le_bytes()).and_then(|_| output.write_all(body.as_bytes())),
        Err(Error::Status(status)) => output.write_all(&status.to_le_bytes()),
        Err(Error::RateLimited(delay)) => output.write_all(&429_u16.to_le_bytes()).and_then(|_| {
            if let Some(delay) = delay { return output.write_all(&delay.as_secs().to_le_bytes()); }
            Ok(())
        }),
        Err(Error::Network) => output.write_all(&0_u16.to_le_bytes()),
    };
    let _ = output.flush();
}

pub fn latest_release() -> Result<String, Error> {
    const HEADERS: &[(&str, &str)] = &[("Accept", "application/vnd.github+json")];
    match std::env::var("HALO_UPDATE_ENDPOINT") {
        Ok(url) => {
            // The override is for local fixtures and may never contact another server.
            let (port, path) = url.strip_prefix("http://127.0.0.1:")
                .and_then(|rest| rest.split_once('/')).ok_or(Error::Network)?;
            let port = port.parse::<u16>().ok().filter(|port| *port > 0).ok_or(Error::Network)?;
            if path.chars().any(char::is_control) { return Err(Error::Network); }
            request_get("127.0.0.1", &format!("/{path}"), HEADERS, port, 0)
        }
        Err(std::env::VarError::NotPresent) => direct_get("api.github.com", "/repos/JaivalJ/Halo/releases/latest", HEADERS),
        Err(_) => Err(Error::Network),
    }
}

fn direct_get(host: &str, path: &str, headers: &[(&str, &str)]) -> Result<String, Error> {
    request_get(host, path, headers, INTERNET_DEFAULT_HTTPS_PORT as u16, WINHTTP_FLAG_SECURE)
}

fn request_get(host: &str, path: &str, headers: &[(&str, &str)], port: u16, flags: u32) -> Result<String, Error> {
    read_get(request(host, port, path, flags, [10_000, 10_000, 15_000, 15_000])?, headers)
}

struct Request {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

fn request(host: &str, port: u16, path: &str, flags: u32, timeouts: [i32; 4]) -> Result<Request, Error> {
    unsafe {
        let proxy = if flags == 0 { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY };
        let session = check(WinHttpOpen(
            wide("halo/0.1").as_ptr(),
            proxy,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, timeouts[0], timeouts[1], timeouts[2], timeouts[3]))?;

        let conn = check(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let req = check(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            flags,
        ))?;
        let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        ok(WinHttpSetOption(
            req.0, WINHTTP_OPTION_REDIRECT_POLICY,
            &redirect_policy as *const u32 as *const c_void,
            std::mem::size_of_val(&redirect_policy) as u32,
        ))?;

        Ok(Request { request: req, _connection: conn, _session: session })
    }
}

fn read_get(request: Request, headers: &[(&str, &str)]) -> Result<String, Error> {
    let req = &request.request;
    unsafe {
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
            if avail as usize > MAX_BODY - start { return Err(Error::Network); }
            body.resize(start + avail as usize, 0u8);
            let mut read: u32 = 0;
            ok(WinHttpReadData(req.0, body[start..].as_mut_ptr() as *mut c_void, avail, &mut read))?;
            body.truncate(start + read as usize);
        }

        String::from_utf8(body).map_err(|_| Error::Network)
    }
}

pub fn loopback_get(port: u16, path: &str) -> Result<String, Error> {
    read_get(request("127.0.0.1", port, path, 0, [1500; 4])?, &[])
}

pub struct WebSocket {
    socket: Handle,
    _request: Request,
    message: Vec<u8>,
}

impl WebSocket {
    pub fn connect(port: u16, path: &str) -> Result<Self, Error> {
        let request = request("127.0.0.1", port, path, 0, [1500; 4])?;
        let req = request.request.0;
        unsafe {
            ok(WinHttpSetOption(req, WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, null(), 0))?;
            ok(WinHttpSendRequest(req, null(), 0, null(), 0, 0, 0))?;
            ok(WinHttpReceiveResponse(req, null_mut()))?;
            let timeout = 300_000u32;
            ok(WinHttpSetOption(req, WINHTTP_OPTION_RECEIVE_TIMEOUT, (&timeout as *const u32).cast(), 4))?;
            let socket = check(WinHttpWebSocketCompleteUpgrade(req, 0))?;
            Ok(Self { socket, _request: request, message: Vec::new() })
        }
    }

    pub fn send(&self, value: &serde_json::Value) -> Result<(), Error> {
        let bytes = value.to_string();
        let code = unsafe { WinHttpWebSocketSend(self.socket.0, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
            bytes.as_ptr().cast(), bytes.len() as u32) };
        if code == 0 { Ok(()) } else { Err(Error::Network) }
    }

    pub fn evaluate(&self, id: u64, context: &str, expression: &str) -> Result<(), Error> {
        self.send(&serde_json::json!({"id":id, "method":"Runtime.evaluate",
            "params":{"uniqueContextId":context, "expression":expression, "returnByValue":true}}))
    }

    pub fn receive(&mut self) -> Result<Option<serde_json::Value>, Error> {
        let mut buffer = [0u8; 4096];
        loop {
            let mut read = 0;
            let mut kind = 0;
            let code = unsafe { WinHttpWebSocketReceive(self.socket.0, buffer.as_mut_ptr().cast(),
                buffer.len() as u32, &mut read, &mut kind) };
            if code == ERROR_WINHTTP_TIMEOUT { return Ok(None); }
            if code != 0 || self.message.len() + read as usize > 64 * 1024 {
                return Err(Error::Network);
            }
            match kind {
                WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE | WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE => {
                    self.message.extend_from_slice(&buffer[..read as usize]);
                    if kind == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE {
                        let message = serde_json::from_slice(&self.message).map_err(|_| Error::Network);
                        self.message.clear();
                        return message.map(Some);
                    }
                }
                _ => return Err(Error::Network),
            }
        }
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
