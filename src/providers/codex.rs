//! Codex (ChatGPT plan) limits. Reads the file-based Codex sign-in (read-only).

use super::{config_dir, get_json, read_json, Limit, OpenTarget, Provider, Usage};
use serde_json::Value;

pub struct Codex;

const APP: &str = "Codex";
pub const DESKTOP_APP_ID: &str = "OpenAI.Codex_2p2nqsd0c76g0!App";
pub const CHAT_URL: &str = "https://chatgpt.com/";

fn login() -> Result<Value, String> {
    read_json(config_dir("CODEX_HOME", ".codex").join("auth.json"), APP)
}

pub fn has_login() -> bool {
    login().is_ok_and(|creds| creds["tokens"]["access_token"].as_str().is_some_and(|token| !token.is_empty()))
}

impl Provider for Codex {
    fn id(&self) -> &'static str { "codex" }

    fn name(&self) -> &'static str {
        "ChatGPT / Codex"
    }

    fn open(&self) -> OpenTarget {
        OpenTarget {
            app_id: Some(DESKTOP_APP_ID),
            url: Some("https://chatgpt.com/codex"),
        }
    }

    fn fetch(&self) -> Result<Usage, String> {
        let creds = login()?;
        let tokens = &creds["tokens"];
        let token = tokens["access_token"].as_str().filter(|token| !token.is_empty())
            .ok_or_else(|| format!("Not signed in to {APP}"))?;

        let auth = format!("Bearer {token}");
        let mut headers = vec![("Authorization", auth.as_str())];
        if let Some(account) = tokens["account_id"].as_str() {
            headers.push(("ChatGPT-Account-Id", account));
        }
        let j = get_json("chatgpt.com", "/backend-api/wham/usage", &headers, APP)?;

        let limits: Vec<Limit> = ["primary_window", "secondary_window"]
            .iter()
            .filter_map(|key| {
                let w = &j["rate_limit"][key];
                Some(Limit::percent(window_label(w["limit_window_seconds"].as_i64()?), w["used_percent"].as_f64()?, w["reset_at"].as_i64()))
            })
            .collect();

        if limits.is_empty() {
            return Err("No usage data".into());
        }
        Ok(Usage::new(j["plan_type"].as_str().map(String::from), limits))
    }
}

/// 18000 -> "Session", 604800 -> "Weekly", anything else -> "3h" / "2d".
fn window_label(secs: i64) -> String {
    if secs == 5 * 3600 {
        "Session".into()
    } else if secs == 7 * 86400 {
        "Weekly".into()
    } else if secs >= 86400 {
        format!("{}d", (secs + 43200) / 86400)
    } else {
        format!("{}h", (secs + 1800) / 3600)
    }
}
