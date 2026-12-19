use crate::{pill_windows, providers};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const DEFAULT_PILL_COLOR: u32 = 0xFF0B_0B0D;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Layout { #[default] Vertical, Horizontal, Compact }
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Detail { #[default] All, Hovered }
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Click { #[default] Automatic, Browser, Chat, Desktop, PerplexityApp, Cli, None }
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Source { #[default] Automatic, Local, Browser, MuseApp, Webview, Api, File, Shortcut }

macro_rules! settings_values {
    ($type:ident, $($item:ident = $key:literal),+ $(,)?) => {
        impl $type {
            pub const fn key(self) -> &'static str {
                match self { $(Self::$item => $key),+ }
            }

            fn read(v: Option<&str>) -> Self {
                match v { $(Some($key) => Self::$item,)+ _ => Self::default() }
            }
        }
    };
}
settings_values!(Layout, Vertical = "vertical", Horizontal = "horizontal", Compact = "compact");
settings_values!(Detail, All = "all", Hovered = "hovered");
settings_values!(Click, Automatic = "automatic", Browser = "browser", Chat = "chat", Desktop = "desktop",
    PerplexityApp = "perplexity-app", Cli = "cli", None = "none");
settings_values!(Source, Automatic = "automatic", Local = "local", Browser = "browser", MuseApp = "muse-app", Webview = "webview",
    Api = "api", File = "file", Shortcut = "shortcut");

#[derive(Clone, Default, Eq, PartialEq)]
pub struct ProviderSettings {
    pub click: Click,
    pub source: Source,
    pub color: Option<u32>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct CustomProvider {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Preferences {
    pub visible: Vec<String>,
    pub layout: Layout,
    pub detail: Detail,
    pub pill_windows: Vec<String>,
    pub pill_color: u32,
    pub alerts: Vec<u8>,
    pub custom_alerts: Vec<u8>,
    pub check_for_updates: bool,
    pub topmost: bool,
    pub providers: BTreeMap<String, ProviderSettings>,
    pub custom: BTreeMap<String, CustomProvider>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            visible: ["codex", "claude", "gemini"].map(str::to_string).to_vec(),
            layout: Layout::Vertical,
            detail: Detail::All,
            pill_windows: vec!["weekly".into()],
            pill_color: DEFAULT_PILL_COLOR,
            alerts: vec![90],
            custom_alerts: vec![],
            check_for_updates: false,
            topmost: true,
            providers: BTreeMap::new(),
            custom: BTreeMap::new(),
        }
    }
}

impl Preferences {
    pub fn path() -> std::path::PathBuf {
        providers::browser_data_file("preferences.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        let value = std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        let custom = std::fs::read_to_string(providers::browser_data_file("providers.json")).ok()
            .and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        Self::parse(value, custom)
    }

    pub fn parse(value: Value, legacy_custom: Value) -> Self {
        let mut result = Self::default();
        result.layout = Layout::read(value["layout"].as_str());
        result.detail = Detail::read(value["detail"].as_str());
        result.pill_windows = read_pill_windows(&value);
        result.pill_color = value["pill_color"].as_str().and_then(parse_color).unwrap_or(DEFAULT_PILL_COLOR);
        (result.alerts, result.custom_alerts) = read_alerts(&value);
        result.check_for_updates = value["check_for_updates"].as_bool().unwrap_or(false);
        result.topmost = value["topmost"].as_bool().unwrap_or(true);
        if let Some(definitions) = value.get("custom").unwrap_or(&legacy_custom).as_object() {
            for (id, entry) in definitions {
                if id.is_empty() || id.len() > 30 || id == "chatgpt" || providers::is_builtin(id) ||
                    !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') { continue; }
                let Some(name) = entry["name"].as_str().map(str::trim).filter(|n| {
                    !n.is_empty() && n.chars().count() <= 38 && !n.chars().any(char::is_control)
                }) else { continue };
                let Some(url) = entry["url"].as_str().filter(|url| {
                    let address = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
                    address.is_some_and(|value| !value.is_empty() && !value.starts_with('/'))
                        && !url.chars().any(|c| c.is_whitespace() || c == '\\' || c == '"')
                }) else { continue };
                result.custom.insert(id.clone(), CustomProvider { name: name.to_string(), url: url.to_string() });
            }
        }
        let mut migrate_chat = false;
        if let Some(list) = value["visible"].as_array() {
            let has_codex = list.iter().any(|id| id.as_str() == Some("codex"));
            migrate_chat = !has_codex && list.iter().any(|id| id.as_str() == Some("chatgpt"));
            result.visible.clear();
            for id in list.iter().filter_map(Value::as_str) {
                let id = if id == "chatgpt" && migrate_chat { "codex" } else { id };
                if (providers::is_builtin(id) || result.custom.contains_key(id)) && !result.enabled(id) {
                    result.visible.push(id.to_string());
                }
            }
        } else if value.is_object() {
            // Older preference files could omit the app list.
            result.visible = ["claude", "codex", "muse", "gemini"].map(str::to_string).to_vec();
        }
        if let Some(entries) = value["providers"].as_object() {
            for (id, entry) in entries {
                if migrate_chat && id == "codex" { continue; }
                let legacy_chat = migrate_chat && id == "chatgpt";
                let id = if legacy_chat { "codex" } else { id };
                if !providers::is_builtin(id) && !result.custom.contains_key(id) { continue; }
                let source = Source::read(entry["source"].as_str());
                let click = match Click::read(entry["click"].as_str()) {
                    Click::Browser if legacy_chat => Click::Chat,
                    Click::Chat if id != "codex" => Click::Automatic,
                    Click::PerplexityApp if id != "perplexity" => Click::Automatic,
                    click => click,
                };
                let color = entry["color"].as_str().and_then(parse_color);
                result.providers.insert(id.to_owned(), ProviderSettings {
                    click,
                    source: if sources(id).contains(&source) { source } else { Source::Automatic },
                    color,
                });
            }
        }
        result
    }

    pub fn provider(&self, id: &str) -> ProviderSettings {
        self.providers.get(id).cloned().unwrap_or_default()
    }

    pub fn enabled(&self, id: &str) -> bool {
        self.visible.iter().any(|item| item == id)
    }

    pub fn to_json(&self) -> Value {
        let providers: serde_json::Map<_, _> = self.providers.iter().map(|(id, p)| {
            (id.clone(), json!({ "click": p.click.key(), "source": p.source.key(), "color": p.color.map(color_hex) }))
        }).collect();
        let custom: serde_json::Map<_, _> = self.custom.iter().map(|(id, p)| {
            (id.clone(), json!({ "name": p.name, "url": p.url }))
        }).collect();
        json!({
            "visible": self.visible,
            "layout": self.layout.key(),
            "detail": self.detail.key(),
            "pill_windows": self.pill_windows,
            "pill_color": color_hex(self.pill_color),
            "alerts": self.alerts,
            "custom_alerts": self.custom_alerts,
            "check_for_updates": self.check_for_updates,
            "topmost": self.topmost,
            "providers": providers,
            "custom": custom,
        })
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec_pretty(&self.to_json())?)?;
        std::fs::rename(&temporary, &path)
    }
}

fn read_pill_windows(value: &Value) -> Vec<String> {
    let Some(windows) = value["pill_windows"].as_array() else {
        return vec![match value["summary"].as_str() {
            Some("session") => "session",
            Some("tightest") => pill_windows::CLOSEST,
            _ => "weekly",
        }.into()];
    };
    let mut windows: Vec<_> = windows.iter().filter_map(Value::as_str)
        .filter(|key| key.chars().count() <= 48 && !key.chars().any(char::is_control))
        .map(pill_windows::key).filter(|key| !key.is_empty()).collect();
    windows.sort_unstable_by(|a, b| {
        let order = |key: &str| (key == pill_windows::CLOSEST, pill_windows::minutes(key).unwrap_or(u64::MAX));
        order(a).cmp(&order(b)).then_with(|| a.cmp(b))
    });
    windows.dedup();
    windows
}

const BUILTIN_ALERTS: [u8; 2] = [80, 90];
const MAX_CUSTOM_ALERTS: usize = 6;

fn read_alerts(value: &Value) -> (Vec<u8>, Vec<u8>) {
    fn thresholds(value: &Value) -> impl Iterator<Item = u8> + '_ {
        value.as_array().into_iter().flatten().filter_map(Value::as_u64)
            .filter(|n| (1..=99).contains(n)).map(|n| n as u8)
    }
    let mut active: Vec<_> = if value["alerts"].is_array() {
        thresholds(&value["alerts"]).collect()
    } else {
        match value["alerts"].as_str() {
            Some("off") => vec![],
            Some("80") => vec![80],
            _ => vec![90],
        }
    };
    let mut custom = Vec::new();
    for threshold in active.iter().copied().chain(thresholds(&value["custom_alerts"])) {
        if !BUILTIN_ALERTS.contains(&threshold) && !custom.contains(&threshold) {
            custom.push(threshold);
        }
        if custom.len() == MAX_CUSTOM_ALERTS { break; }
    }
    active.retain(|n| BUILTIN_ALERTS.contains(n) || custom.contains(n));
    active.sort_unstable();
    active.dedup();
    custom.sort_unstable();
    (active, custom)
}

pub fn color_hex(color: u32) -> String {
    format!("#{:06X}", color & 0x00FF_FFFF)
}

fn parse_color(s: &str) -> Option<u32> {
    let rgb = s.strip_prefix('#').filter(|rgb| rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()))?;
    u32::from_str_radix(rgb, 16).ok().map(|color| color | 0xFF00_0000)
}

pub fn sources(id: &str) -> &'static [Source] {
    use Source::*;
    match id {
        "claude" | "codex" => &[Automatic, Local, Browser, File, Shortcut],
        "muse" => &[Automatic, MuseApp, Browser, File, Shortcut],
        "gemini" => &[Automatic, Browser, File, Shortcut],
        _ if crate::webview::supports(id) => &[Automatic, Webview, Browser, File, Shortcut],
        _ if providers::has_web_usage(id) => &[Automatic, Browser, File, Shortcut],
        _ if providers::accounts::supports(id) => &[Automatic, Api, File, Shortcut],
        _ => &[Automatic, File, Shortcut],
    }
}

pub fn allows_browser(id: &str, prefs: &Preferences) -> bool {
    prefs.enabled(id) && sources(id).contains(&Source::Browser)
        && matches!(effective_source(id, prefs.provider(id).source), Source::Automatic | Source::Browser)
}

pub fn allows_muse_app(prefs: &Preferences) -> bool {
    prefs.enabled("muse") && matches!(prefs.provider("muse").source, Source::Automatic | Source::MuseApp)
}

pub fn effective_source(id: &str, source: Source) -> Source {
    if source == Source::Automatic && crate::webview::automatic_ready(id) { Source::Webview } else { source }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_source_round_trips_for_supported_providers() {
        let supported = ["perplexity", "grok", "le-chat", "cursor"];
        let ids = supported.into_iter().chain(["claude", "kimi"]).collect::<Vec<_>>();
        let providers: serde_json::Map<_, _> = ids.iter()
            .map(|id| (id.to_string(), json!({"source": "webview"}))).collect();
        let prefs = Preferences::parse(json!({"visible": ids, "providers": providers}), Value::Null);
        for id in supported {
            assert_eq!(prefs.provider(id).source, Source::Webview);
            assert!(!allows_browser(id, &prefs));
        }
        assert_eq!(prefs.provider("claude").source, Source::Automatic);
        assert_eq!(prefs.provider("kimi").source, Source::Automatic);
        assert!(Preferences::parse(prefs.to_json(), Value::Null) == prefs);
    }

    #[test]
    fn legacy_alerts_and_update_preferences_round_trip() {
        let legacy = Preferences::parse(json!({"visible": ["gemini"]}), Value::Null);
        assert_eq!(legacy.alerts, [90]);
        assert!(!legacy.check_for_updates);
        for (old, expected) in [("off", vec![]), ("80", vec![80]), ("90", vec![90])] {
            let saved = Preferences::parse(json!({"visible": ["gemini"], "alerts": old, "check_for_updates": true}), Value::Null);
            assert_eq!(saved.alerts, expected);
            assert!(saved.check_for_updates);
            assert!(Preferences::parse(saved.to_json(), Value::Null) == saved);
        }
    }

    #[test]
    fn validates_thresholds_and_keeps_unchecked_custom_options() {
        let prefs = Preferences::parse(json!({
            "alerts": [90, 48, 90, 0, 100, 50.5, "80"],
            "custom_alerts": [65, 65, 80, 99, 1, 2, 3, 4]
        }), Value::Null);
        assert_eq!(prefs.alerts, [48, 90]);
        assert_eq!(prefs.custom_alerts, [1, 2, 3, 48, 65, 99]);
        assert!(Preferences::parse(prefs.to_json(), Value::Null) == prefs);
    }

    #[test]
    fn migrates_summary_and_preserves_ordered_or_empty_window_lists() {
        for (old, expected) in [("weekly", "weekly"), ("session", "session"), ("tightest", "closest")] {
            let prefs = Preferences::parse(json!({"summary": old}), Value::Null);
            assert_eq!(prefs.pill_windows, [expected]);
            assert!(prefs.to_json().get("summary").is_none());
            assert!(Preferences::parse(prefs.to_json(), Value::Null) == prefs);
        }
        let prefs = Preferences::parse(json!({
            "summary": "weekly", "pill_windows": ["Weekly", "2 days", "5-hour", "Session", "24h", "closest"]
        }), Value::Null);
        assert_eq!(prefs.pill_windows, ["session", "daily", "2d", "weekly", "closest"]);
        let empty = Preferences::parse(json!({"summary": "weekly", "pill_windows": []}), Value::Null);
        assert!(empty.pill_windows.is_empty());
        assert!(Preferences::parse(empty.to_json(), Value::Null) == empty);
    }

    #[test]
    fn pill_color_defaults_for_legacy_and_invalid_files_and_round_trips() {
        for value in [json!({"summary": "weekly"}), json!({"pill_color": 123}),
            json!({"pill_color": "#123"}), json!({"pill_color": "#AA112233"}), json!({"pill_color": "#X11233"})] {
            assert_eq!(Preferences::parse(value, Value::Null).pill_color, DEFAULT_PILL_COLOR);
        }
        let prefs = Preferences::parse(json!({"pill_color": "#a5B2c0"}), Value::Null);
        assert_eq!(prefs.pill_color, 0xFFA5_B2C0);
        assert_eq!(prefs.to_json()["pill_color"], "#A5B2C0");
        assert!(Preferences::parse(prefs.to_json(), Value::Null) == prefs);
    }

    #[test]
    fn defaults_to_chat_assistants_and_preserves_existing_selections() {
        let defaults = Preferences::parse(Value::Null, Value::Null);
        assert_eq!(defaults.visible, ["codex", "claude", "gemini"]);
        let legacy = Preferences::parse(json!({"layout": "horizontal"}), Value::Null);
        assert_eq!(legacy.visible, ["claude", "codex", "muse", "gemini"]);
        let empty = Preferences::parse(json!({"visible": []}), Value::Null);
        assert!(empty.visible.is_empty());
        assert!(!allows_browser("gemini", &empty));
    }

    #[test]
    fn validates_custom_urls_and_provider_sources() {
        let custom = json!({
            "local": {"name": "Local Chat", "url": "http://127.0.0.1:8080/"},
            "invalid": {"name": "Unsafe", "url": "file:///C:/Windows/System32/cmd.exe"},
            "cursor": {"name": "Collision", "url": "https://example.org/"}
        });
        let settings = json!({
            "visible":["local", "cursor", "cursor", "invalid"],
            "layout": "horizontal",
            "providers": {"cursor":{"source":"browser","click":"cli"}, "local":{"source":"browser"}}
        });
        let prefs = Preferences::parse(settings, custom);
        assert_eq!(prefs.visible, ["local", "cursor"]);
        assert_eq!(prefs.layout, Layout::Horizontal);
        assert_eq!(prefs.provider("cursor").click, Click::Cli);
        assert_eq!(prefs.provider("local").source, Source::Automatic);
        assert!(allows_browser("cursor", &prefs));
        assert!(!allows_browser("local", &prefs));
    }

    #[test]
    fn settings_round_trip_preserves_hidden_apps_and_custom_colors() {
        let legacy = json!({"mine":{"name":"My local app","url":"http://localhost:9000/"}});
        let input = json!({
            "visible":["muse","mine"], "topmost":false, "layout":"compact",
            "providers":{"muse":{"click":"browser","color":"#18c79c"},
                "mine":{"color":"#ff220000"},"cursor":{"source":"browser","color":"#9988cc"}}
        });
        let saved = Preferences::parse(input, legacy);
        assert_eq!(saved.provider("muse").color, Some(0xFF18_C79C));
        assert_eq!(saved.provider("mine").color, None);
        assert!(!saved.enabled("cursor"));
        assert!(Preferences::parse(saved.to_json(), Value::Null) == saved);
    }

    #[test]
    fn combines_legacy_tiles_and_keeps_the_visible_tiles_settings() {
        let choices = json!({
            "chatgpt": {"click":"browser", "source":"file", "color":"#309878"},
            "codex": {"click":"cli", "source":"local", "color":"#9a83ff"}
        });
        let both = Preferences::parse(json!({
            "visible": ["chatgpt", "claude", "codex", "gemini"],
            "providers": choices
        }), Value::Null);
        assert_eq!(both.visible, ["claude", "codex", "gemini"]);
        assert_eq!(both.provider("codex").click, Click::Cli);
        assert_eq!(both.provider("codex").source, Source::Local);

        let chat = Preferences::parse(json!({
            "visible": ["muse", "chatgpt", "claude"],
            "providers": choices
        }), Value::Null);
        assert_eq!(chat.visible, ["muse", "codex", "claude"]);
        assert_eq!(chat.provider("codex").click, Click::Chat);
        assert_eq!(chat.provider("codex").source, Source::File);
        assert_eq!(chat.provider("codex").color, Some(0xFF30_9878));
        assert!(!chat.providers.contains_key("chatgpt"));
        assert!(Preferences::parse(chat.to_json(), Value::Null) == chat);
    }
}
