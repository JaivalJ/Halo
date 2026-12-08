//! Claude plan limits. Reads the token Claude Code already saved (read-only;
//! never refreshes it, so it can't log Claude Code out).

use super::{config_dir, get_json, read_json, Icon, Limit, OpenTarget, Provider, Usage};
use crate::timefmt;

pub struct Claude;

const APP: &str = "Claude Code";

impl Provider for Claude {
    fn id(&self) -> &'static str { "claude" }

    fn name(&self) -> &'static str {
        "Claude"
    }

    fn color(&self) -> u32 {
        0xFFD9_7757
    }

    fn icon(&self) -> Icon {
        Icon::Claude
    }

    fn open(&self) -> OpenTarget {
        OpenTarget {
            app_id: Some("Claude_pzs8sxrjxfjjc!Claude"),
            url: Some("https://claude.ai"),
        }
    }

    fn fetch(&self) -> Result<Usage, String> {
        let creds = read_json(config_dir("CLAUDE_CONFIG_DIR", ".claude").join(".credentials.json"), APP)?;
        let oauth = &creds["claudeAiOauth"];
        let token = oauth["accessToken"].as_str().ok_or(format!("Not signed in to {APP}"))?;
        if oauth["expiresAt"].as_i64().is_some_and(|ms| ms / 1000 <= timefmt::now()) {
            return Err(format!("Login expired: open {APP}"));
        }

        let auth = format!("Bearer {token}");
        let j = get_json(
            "api.anthropic.com",
            "/api/oauth/usage",
            &[("Authorization", &auth), ("anthropic-beta", "oauth-2025-04-20")],
            APP,
        )?;

        let windows = [
            ("five_hour", "Session"),
            ("seven_day", "Weekly"),
            ("seven_day_opus", "Weekly Opus"),
            ("seven_day_sonnet", "Weekly Sonnet"),
        ];
        let limits: Vec<Limit> = windows
            .iter()
            .filter_map(|(key, label)| {
                let w = &j[key];
                Some(Limit::percent(*label, w["utilization"].as_f64()?, w["resets_at"].as_str().and_then(timefmt::parse_iso)))
            })
            .collect();

        if limits.is_empty() {
            return Err("No usage data".into());
        }
        Ok(Usage {
            plan: oauth["subscriptionType"].as_str().map(String::from),
            limits,
        })
    }
}
