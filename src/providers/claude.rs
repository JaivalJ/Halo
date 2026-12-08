//! Claude plan limits. Reads the token Claude Code already saved (read-only;
//! never refreshes it, so it can't log Claude Code out).

use super::{config_dir, read_json, Limit, OpenTarget, Provider, Usage};
use crate::{http, timefmt};
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Claude;

const APP: &str = "Claude Code";
static BACKOFF: Mutex<Backoff> = Mutex::new(Backoff { retry: None, strikes: 0 });

fn login() -> Result<Value, String> {
    read_json(config_dir("CLAUDE_CONFIG_DIR", ".claude").join(".credentials.json"), APP)
}

fn expired(oauth: &Value) -> bool {
    oauth["expiresAt"].as_i64().is_some_and(|ms| ms / 1000 <= timefmt::now())
}

pub fn has_login() -> bool {
    login().is_ok_and(|creds| {
        let oauth = &creds["claudeAiOauth"];
        oauth["accessToken"].as_str().is_some_and(|token| !token.is_empty()) && !expired(oauth)
    })
}

pub fn current_browser_reading(usage: &Usage, now: i64) -> bool {
    usage.browser_notice(now).is_none()
        && !usage.limits.iter().any(|limit| limit.is_session() && limit.expired(now))
}

struct Backoff {
    retry: Option<Instant>,
    strikes: u32,
}

impl Backoff {
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.retry.and_then(|retry| retry.checked_duration_since(now)).filter(|wait| !wait.is_zero())
    }

    fn limited(&mut self, now: Instant, retry_after: Option<Duration>) -> Duration {
        let fallback = Duration::from_secs(15 * 60 * (1 << self.strikes.min(2)));
        let delay = fallback.max(retry_after.unwrap_or_default());
        self.strikes = self.strikes.saturating_add(1);
        self.retry = now.checked_add(delay);
        delay
    }
}

fn rate_limit_notice(delay: Duration) -> String {
    format!("Claude Code rate limited · retry in {}", timefmt::countdown(delay.as_secs() as i64))
}

impl Provider for Claude {
    fn id(&self) -> &'static str { "claude" }

    fn name(&self) -> &'static str {
        "Claude"
    }

    fn open(&self) -> OpenTarget {
        OpenTarget {
            app_id: Some("Claude_pzs8sxrjxfjjc!Claude"),
            url: Some("https://claude.ai"),
        }
    }

    fn fetch(&self) -> Result<Usage, String> {
        let creds = login()?;
        let oauth = &creds["claudeAiOauth"];
        let token = oauth["accessToken"].as_str().ok_or(format!("Not signed in to {APP}"))?;
        if expired(oauth) {
            return Err(format!("Login expired: open {APP}"));
        }

        if let Some(wait) = BACKOFF.lock().unwrap().wait(Instant::now()) {
            return Err(rate_limit_notice(wait));
        }
        let auth = format!("Bearer {token}");
        let reply = http::get(
            "api.anthropic.com",
            "/api/oauth/usage",
            &[("Authorization", &auth), ("anthropic-beta", "oauth-2025-04-20")],
        );
        let json = match reply {
            Ok(body) => {
                *BACKOFF.lock().unwrap() = Backoff { retry: None, strikes: 0 };
                body
            }
            Err(http::Error::RateLimited(after)) => {
                return Err(rate_limit_notice(BACKOFF.lock().unwrap().limited(Instant::now(), after)));
            }
            Err(http::Error::Status(401 | 403)) => return Err(format!("Login expired: open {APP}")),
            Err(http::Error::Status(code)) => return Err(format!("Claude Code returned HTTP {code}")),
            Err(http::Error::Network) => return Err("Could not reach Claude Code".into()),
        };
        let j: Value = serde_json::from_str(&json).map_err(|_| "Bad response from Claude Code")?;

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
        Ok(Usage::new(oauth["subscriptionType"].as_str().map(String::from), limits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honors_retry_after_and_backs_off_when_no_delay_is_given() {
        let now = Instant::now();
        let mut backoff = Backoff { retry: None, strikes: 0 };
        assert_eq!(backoff.limited(now, None), Duration::from_secs(900));
        assert_eq!(backoff.wait(now + Duration::from_secs(60)), Some(Duration::from_secs(840)));
        assert_eq!(backoff.limited(now, Some(Duration::from_secs(3300))), Duration::from_secs(3300));
        assert_eq!(backoff.limited(now, Some(Duration::ZERO)), Duration::from_secs(3600));
        assert_eq!(backoff.wait(now + Duration::from_secs(3601)), None);
    }

    #[test]
    fn a_cached_session_expires_at_its_reset_even_when_recent() {
        let mut usage = Usage::new(None, vec![
            Limit::percent("Session", 80.0, Some(1200)),
            Limit::percent("Weekly", 20.0, Some(2400)),
        ]);
        usage.sampled_at = Some(1100);
        assert!(current_browser_reading(&usage, 1199));
        assert!(!current_browser_reading(&usage, 1200));
        usage.limits.remove(0);
        assert!(current_browser_reading(&usage, 1200));
    }
}
