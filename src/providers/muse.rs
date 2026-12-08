//! Muse (Meta) usage, shown as the user's Muse agent "Atlas".
//!
//! Muse has no login file or public API, so a small Chrome extension (in `extension/`)
//! reads the numbers while you're signed in to muse.ai and hands them to this app,
//! which saves them to %APPDATA%\Halo\muse.json. This provider just reads that file.

use super::{Icon, Limit, OpenTarget, Provider, Usage};
use crate::timefmt;
use serde_json::Value;
use std::path::PathBuf;

pub struct Muse;

pub fn data_file() -> PathBuf {
    super::browser_data_file("muse.json")
}

impl Provider for Muse {
    fn id(&self) -> &'static str { "muse" }

    fn name(&self) -> &'static str {
        "Muse"
    }

    fn color(&self) -> u32 {
        0xFF3B_8BFF
    }

    fn icon(&self) -> Icon {
        Icon::Letter('M')
    }

    fn open(&self) -> OpenTarget {
        OpenTarget {
            app_id: Some("Chrome._crx_hichoggbhebcgfpkjmohpcflhh"),
            url: Some("https://muse.ai"),
        }
    }

    fn fetch(&self) -> Result<Usage, String> {
        let raw = std::fs::read_to_string(data_file()).map_err(|_| "Waiting for Chrome extension".to_string())?;
        let j: Value = serde_json::from_str(&raw).map_err(|_| "Bad data from extension".to_string())?;

        let mut limits = Vec::new();
        if let Some(used) = j["weekly_used_percent"].as_f64() {
            limits.push(Limit::percent("Weekly", used, j["weekly_resets_at"].as_i64()));
        }
        if let Some(used) = j["extra_used_percent"].as_f64() {
            let label = match j["extra_left"].as_str() {
                Some(left) => format!("Extra tokens  ·  {left} left"),
                None => "Extra tokens".into(),
            };
            limits.push(Limit::percent(label, used, None));
        }
        if limits.is_empty() {
            return Err("No usage data yet".into());
        }

        // The extension syncs every few minutes; flag it if Chrome hasn't sent anything in a while.
        if let Some(t) = j["updated_at"].as_i64() {
            let age = timefmt::now() - t;
            if age > 60 * 60 {
                return Err(format!("Last synced {} ago: open Muse", timefmt::countdown(age)));
            }
        }

        Ok(Usage {
            plan: j["plan"].as_str().map(String::from),
            limits,
        })
    }
}
