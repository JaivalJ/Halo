use super::{OpenTarget, Provider, Usage};

pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub url: &'static str,
    pub app: Option<&'static str>,
}

macro_rules! entry {
    ($id:literal, $name:literal, $group:literal, $url:literal $(, $app:literal)?) => {
        Entry { id: $id, name: $name, group: $group, url: $url, app: entry!(@app $($app)?) }
    };
    (@app) => { None };
    (@app $app:literal) => { Some($app) };
}

pub const SERVICES: &[Entry] = &[
    entry!("chatgpt", "ChatGPT", "Chat and research", "https://chatgpt.com/", "OpenAI.Codex_2p2nqsd0c76g0!App"),
    entry!("perplexity", "Perplexity", "Chat and research", "https://www.perplexity.ai/", "Comet"),
    entry!("copilot", "Microsoft Copilot", "Chat and research", "https://copilot.microsoft.com/", "Microsoft.Copilot_8wekyb3d8bbwe!App"),
    entry!("grok", "Grok", "Chat and research", "https://grok.com/"),
    entry!("le-chat", "Mistral Le Chat", "Chat and research", "https://chat.mistral.ai/"),
    entry!("deepseek", "DeepSeek", "Chat and research", "https://chat.deepseek.com/"),
    entry!("deepseek-api", "DeepSeek API", "APIs and models", "https://platform.deepseek.com/usage"),
    entry!("kimi", "Kimi", "Chat and research", "https://www.kimi.com/membership/subscription?tab=quota"),
    entry!("kimi-code", "Kimi Code", "Coding", "https://www.kimi.com/code"),
    entry!("zai", "Z.ai Coding Plan", "Coding", "https://z.ai/manage-apikey/subscription"),
    entry!("minimax", "MiniMax Token Plan", "Coding", "https://platform.minimax.io/console/usage"),
    entry!("qwen", "Qwen", "Chat and research", "https://chat.qwen.ai/"),
    entry!("meta-ai", "Meta AI", "Chat and research", "https://www.meta.ai/"),
    entry!("notebooklm", "NotebookLM", "Chat and research", "https://notebooklm.google.com/"),
    entry!("poe", "Poe", "Chat and research", "https://poe.com/"),
    entry!("you", "You.com", "Chat and research", "https://you.com/"),
    entry!("cursor", "Cursor", "Coding", "https://cursor.com/dashboard/usage", "Anysphere.Cursor"),
    entry!("github-copilot", "GitHub Copilot", "Coding", "https://github.com/copilot"),
    entry!("antigravity", "Google Antigravity", "Coding", "https://antigravity.google/", "Google.Antigravity"),
    entry!("windsurf", "Windsurf", "Coding", "https://windsurf.com/"),
    entry!("kiro", "Kiro", "Coding", "https://kiro.dev/"),
    entry!("opencode", "OpenCode", "Coding", "https://opencode.ai/"),
    entry!("cline", "Cline", "Coding", "https://cline.bot/"),
    entry!("replit", "Replit", "Coding", "https://replit.com/"),
    entry!("lovable", "Lovable", "Build and create", "https://lovable.dev/"),
    entry!("bolt", "Bolt", "Build and create", "https://bolt.new/"),
    entry!("v0", "v0", "Build and create", "https://v0.app/"),
    entry!("midjourney", "Midjourney", "Build and create", "https://www.midjourney.com/"),
    entry!("runway", "Runway", "Build and create", "https://app.runwayml.com/"),
    entry!("elevenlabs", "ElevenLabs", "Build and create", "https://elevenlabs.io/"),
    entry!("openrouter", "OpenRouter", "APIs and models", "https://openrouter.ai/settings/credits"),
    entry!("ollama", "Ollama", "Coding", "https://ollama.com/"),
];

pub fn group(id: &str) -> &'static str {
    if id == "codex" { return "Coding"; }
    SERVICES.iter().find(|entry| entry.id == id).map_or("Chat and research", |entry| entry.group)
}

pub fn command(id: &str) -> Option<&'static str> {
    match id {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "cursor" => Some("agent"),
        "kiro" => Some("kiro-cli chat"),
        "opencode" => Some("opencode"),
        "kimi-code" => Some("kimi"),
        "ollama" => Some("ollama"),
        _ => None,
    }
}

pub struct CatalogProvider(pub &'static Entry);

impl Provider for CatalogProvider {
    fn id(&self) -> &'static str { self.0.id }
    fn name(&self) -> &'static str { self.0.name }
    fn open(&self) -> OpenTarget {
        OpenTarget { app_id: self.0.app, url: Some(self.0.url) }
    }
    fn fetch(&self) -> Result<Usage, String> {
        if super::accounts::supports(self.id()) {
            super::accounts::fetch(self.id())
        } else {
            super::cached::web(self.id())
        }
    }
}
