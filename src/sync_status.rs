//! Browser sync failures live alongside the last successful reading.

use crate::{providers, snapshot, timefmt};
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Unreadable,
    SignedOut,
    MuseAppSignedOut,
}

impl Error {
    pub fn parse(value: &Value) -> Option<Self> {
        match value.as_str()? {
            "unreadable" => Some(Self::Unreadable),
            "signed_out" => Some(Self::SignedOut),
            _ => None,
        }
    }

    pub fn message(self, app: &str) -> String {
        match self {
            Self::Unreadable => format!("Couldn't read {app}'s usage. The site may have changed; check for a Halo update."),
            Self::SignedOut => format!("Sign in to {app} in Chrome to update."),
            Self::MuseAppSignedOut => "Sign in to the Muse app to update.".into(),
        }
    }

    pub fn for_muse_app(self) -> Self {
        if self == Self::SignedOut { Self::MuseAppSignedOut } else { self }
    }

    pub fn webview_message(self, app: &str) -> String {
        match self {
            Self::SignedOut => format!("Sign in to {app} inside Halo to update."),
            _ => self.message(app),
        }
    }
}

pub fn path(id: &str) -> PathBuf {
    match id {
        "gemini" => providers::gemini::data_file(),
        "muse" => providers::muse::data_file(),
        _ => providers::cached::web_path(id),
    }
}

pub fn current(id: &str) -> Option<Error> {
    Error::parse(&snapshot::read(&path(id))["sync_error"]["error"])
}

pub fn failure(message: &Value) -> Option<Value> {
    Error::parse(&message["error"])?;
    // Only fixed codes are stored. Never persist text from an endpoint or page.
    let detail = message["detail"].as_str().filter(|detail| matches!(*detail,
        "http_status" | "invalid_response" | "request_failed" | "authentication" | "ambiguous_session"
    ));
    Some(json!({"error": message["error"], "detail": detail, "at": timefmt::now()}))
}

pub fn save(path: &Path, update: Value, failed: bool) -> io::Result<()> {
    // Serialize native hosts so a failure preserves the newest successful sample.
    let lock = snapshot::lock_file(path)?;
    lock.lock()?;
    let data = if failed {
        let mut data = snapshot::read(path);
        if !data.is_object() { data = json!({}); }
        data["sync_error"] = update;
        data
    } else {
        update
    };
    snapshot::write(path, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_preserves_usage_and_success_clears_it() {
        let file = std::env::temp_dir().join(format!("halo-sync-status-{}.json", std::process::id()));
        let sample = json!({"updated_at": 25, "weekly": {"used_percent": 88}});
        save(&file, sample.clone(), false).unwrap();
        let unreadable = failure(&json!({"error": "unreadable", "detail": "private response text"})).unwrap();
        assert!(unreadable["detail"].is_null());
        assert!(unreadable["at"].as_i64().unwrap() > 0);
        save(&file, unreadable, true).unwrap();
        let data = snapshot::read(&file);
        assert_eq!(data["weekly"], sample["weekly"]);
        assert_eq!(data["updated_at"], sample["updated_at"]);
        assert_eq!(Error::parse(&data["sync_error"]["error"]), Some(Error::Unreadable));
        let signed_out = failure(&json!({"error": "signed_out", "detail": "authentication"})).unwrap();
        save(&file, signed_out, true).unwrap();
        assert_eq!(Error::parse(&snapshot::read(&file)["sync_error"]["error"]), Some(Error::SignedOut));
        save(&file, sample.clone(), false).unwrap();
        assert_eq!(snapshot::read(&file), sample);
        std::fs::remove_file(file.with_extension("lock")).unwrap();
        std::fs::remove_file(file).unwrap();
    }
}
