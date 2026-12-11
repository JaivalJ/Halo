//! Small local JSON files shared between the widget and its worker processes.

use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

pub fn read(path: &Path) -> Value {
    fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn write(path: &Path, data: &Value) -> io::Result<()> {
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let saved = fs::write(&temporary, data.to_string()).and_then(|()| fs::rename(&temporary, path));
    if saved.is_err() { let _ = fs::remove_file(&temporary); }
    saved
}

pub fn lock_file(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(path.with_extension("lock"))
}
