//! Each AI service is one `Provider`. To add a new one (Gemini, Copilot, ...):
//! create a file in this folder that implements `Provider`, then add it to `all()`.

pub mod claude;
pub mod accounts;
pub mod cached;
pub mod brands;
pub mod catalog;
pub mod codex;
pub mod gemini;
pub mod muse;

use crate::http;
use serde_json::Value;
use std::path::PathBuf;

#[derive(PartialEq)]
pub struct Limit {
    /// Short label shown in the widget, e.g. "5h", "7d".
    pub label: String,
    pub reading: Reading,
    /// Maximum for a count or credit meter, when reported by the source.
    pub max: Option<f64>,
    /// Unix seconds when this window resets.
    pub resets_at: Option<i64>,
}

#[derive(PartialEq)]
pub enum Reading {
    PercentUsed(f64),
    CountLeft(u64),
    Credits(f64),
    Balance(Currency, i64),
    Spend(Currency, i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Currency {
    Usd,
    Cny,
}

impl Currency {
    pub fn code(self) -> &'static str {
        match self { Self::Usd => "USD", Self::Cny => "CNY" }
    }

    pub fn symbol(self) -> char {
        match self { Self::Usd => '$', Self::Cny => '¥' }
    }
}

impl Limit {
    pub fn percent(label: impl Into<String>, used_percent: f64, resets_at: Option<i64>) -> Self {
        Self { label: label.into(), reading: Reading::PercentUsed(used_percent), max: None, resets_at }
    }

    pub fn is_session(&self) -> bool {
        matches!(self.label.as_str(), "Session" | "5-hour")
    }

    pub fn expired(&self, now: i64) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }

    pub fn used_percent(&self) -> Option<f64> {
        let used = match self.reading {
            Reading::PercentUsed(used) => used,
            Reading::CountLeft(left) => (1.0 - left as f64 / self.max?) * 100.0,
            Reading::Credits(left) => (1.0 - left / self.max?) * 100.0,
            Reading::Balance(..) | Reading::Spend(..) => return None,
        };
        used.is_finite().then(|| used.clamp(0.0, 100.0))
    }
}

pub struct Usage {
    pub plan: Option<String>,
    pub limits: Vec<Limit>,
    pub sampled_at: Option<i64>,
}

impl Usage {
    pub fn new(plan: Option<String>, limits: Vec<Limit>) -> Self {
        Self { plan, limits, sampled_at: None }
    }
}

/// Glyph drawn inside the provider's ring.
#[derive(Clone, Copy)]
pub enum Icon {
    /// Premultiplied pixels for a built-in logo.
    Image(&'static [u8]),
    /// Fallback for new providers: a single character.
    Letter(char),
}

pub trait Provider {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// Brand color, 0xAARRGGBB.
    fn color(&self) -> u32 { brands::accent(self.id()) }
    fn icon(&self) -> Icon { brands::icon(self.id()) }
    /// What clicking the icon opens: an installed app's ID (from `Get-StartApps`),
    /// and a website used if the app isn't installed.
    fn open(&self) -> OpenTarget {
        OpenTarget { app_id: None, url: None }
    }
    fn fetch(&self) -> Result<Usage, String>;
}

#[derive(Clone, Copy)]
pub struct OpenTarget {
    pub app_id: Option<&'static str>,
    pub url: Option<&'static str>,
}

/// Providers shown in the widget, top to bottom.
pub fn all() -> Vec<Box<dyn Provider>> {
    let mut providers: Vec<Box<dyn Provider>> = vec![
        Box::new(claude::Claude),
        Box::new(codex::Codex),
        Box::new(muse::Muse),
        Box::new(gemini::Gemini),
    ];
    providers.extend(catalog::SERVICES.iter().map(|entry| Box::new(catalog::CatalogProvider(entry)) as Box<dyn Provider>));
    providers
}

pub fn is_builtin(id: &str) -> bool {
    matches!(id, "claude" | "codex" | "muse" | "gemini")
        || catalog::SERVICES.iter().any(|entry| entry.id == id)
}

pub fn usage_from(provider: &dyn Provider, source: crate::preferences::Source) -> Result<Usage, String> {
    usage_from_with_web(provider, source, cached::web)
}

fn usage_from_with_web(
    provider: &dyn Provider, source: crate::preferences::Source,
    browser: impl FnOnce(&str) -> Result<Usage, String>,
) -> Result<Usage, String> {
    use crate::preferences::Source;
    match source {
        Source::Automatic if prefers_local(provider.id()) => provider.fetch().or_else(|local| {
            browser(provider.id()).map_err(|_| local)
        }),
        Source::Local => provider.fetch(),
        Source::Api => accounts::fetch(provider.id()),
        Source::Browser if provider.id() == "muse" => muse::usage(Source::Browser),
        Source::Browser if provider.id() == "gemini" => provider.fetch(),
        Source::MuseApp => muse::usage(Source::MuseApp),
        Source::Browser => browser(provider.id()),
        Source::Webview => crate::webview::usage(provider.id()),
        Source::File => cached::file(provider.id()),
        Source::Shortcut => Ok(Usage::new(None, vec![])),
        Source::Automatic if has_automatic_usage(provider.id()) => provider.fetch(),
        Source::Automatic => Ok(Usage::new(None, vec![])),
    }
}

pub fn prefers_local(id: &str) -> bool {
    matches!(id, "claude" | "codex")
}

pub fn has_automatic_usage(id: &str) -> bool {
    matches!(id, "claude" | "codex" | "muse" | "gemini") || has_web_usage(id) || accounts::supports(id)
}

pub fn has_web_usage(id: &str) -> bool {
    matches!(id, "claude" | "codex" | "cursor" | "perplexity" | "grok" | "le-chat" | "kimi")
}

pub fn browser_data_file(file_name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Halo")
        .join(file_name)
}

/// Config dir from an override env var, else %USERPROFILE%\<default_sub>.
pub fn config_dir(env_var: &str, default_sub: &str) -> PathBuf {
    if let Some(p) = std::env::var_os(env_var).filter(|path| !path.is_empty()) {
        return PathBuf::from(p);
    }
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(default_sub)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Source;

    struct Account(&'static str, bool);

    impl Provider for Account {
        fn id(&self) -> &'static str { self.0 }
        fn name(&self) -> &'static str { self.0 }
        fn fetch(&self) -> Result<Usage, String> {
            if self.1 { Ok(Usage::new(None, vec![Limit::percent("Weekly", 20.0, None)])) }
            else { Err("Local usage unavailable".into()) }
        }
    }

    #[test]
    fn automatic_prefers_local_accounts_even_when_chrome_has_a_fresh_reading() {
        for id in ["claude", "codex"] {
            let browser = |provider_id: &str| {
                assert_eq!(provider_id, id);
                let mut reading = Usage::new(None, vec![Limit::percent("Weekly", 50.0, None)]);
                reading.sampled_at = Some(crate::timefmt::now());
                Ok(reading)
            };
            let local = usage_from_with_web(&Account(id, true), Source::Automatic, browser).unwrap();
            assert!(local.sampled_at.is_none());
            let fallback = usage_from_with_web(&Account(id, false), Source::Automatic, browser).unwrap();
            assert!(fallback.sampled_at.is_some());
            let explicit = usage_from_with_web(&Account(id, true), Source::Browser, browser).unwrap();
            assert!(explicit.sampled_at.is_some());
            let failed = usage_from_with_web(&Account(id, false), Source::Automatic, |_| Err("No Chrome reading".into()));
            assert_eq!(failed.err().as_deref(), Some("Local usage unavailable"));
        }
    }

    #[test]
    fn empty_config_override_uses_the_default_directory() {
        const TEST_OVERRIDE: &str = "HALO_TEST_EMPTY_ACCOUNT_DIRECTORY";
        std::env::set_var(TEST_OVERRIDE, "");
        let actual = super::config_dir(TEST_OVERRIDE, ".codex");
        std::env::remove_var(TEST_OVERRIDE);
        assert_eq!(actual, super::config_dir(TEST_OVERRIDE, ".codex"));
    }
}

pub fn read_json(path: PathBuf, app: &str) -> Result<Value, String> {
    let raw = std::fs::read_to_string(&path).map_err(|_| format!("Not signed in to {app}"))?;
    serde_json::from_str(&raw).map_err(|_| format!("Can't read {app} login"))
}

/// HTTPS GET returning parsed JSON, with errors turned into short widget messages.
pub fn get_json(host: &str, path: &str, headers: &[(&str, &str)], app: &str) -> Result<Value, String> {
    let body = http::get(host, path, headers).map_err(|e| match e {
        http::Error::Status(401 | 403) => format!("Login expired: open {app}"),
        http::Error::RateLimited(_) => "Rate limited, retrying later".into(),
        http::Error::Status(code) => format!("Error {code}"),
        http::Error::Network => "Offline".into(),
    })?;
    serde_json::from_str(&body).map_err(|_| "Bad response".into())
}
