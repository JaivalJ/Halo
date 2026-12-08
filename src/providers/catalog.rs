use super::{Icon, OpenTarget, Provider, Usage};

pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub url: &'static str,
    pub app: Option<&'static str>,
    pub mark: char,
}

macro_rules! entry {
    ($id:literal, $name:literal, $group:literal, $url:literal, $mark:literal $(, $app:literal)?) => {
        Entry { id: $id, name: $name, group: $group, url: $url, mark: $mark, app: entry!(@app $($app)?) }
    };
    (@app) => { None };
    (@app $app:literal) => { Some($app) };
}

pub const SERVICES: &[Entry] = &[
    entry!("chatgpt", "ChatGPT", "Chat and research", "https://chatgpt.com/", 'O', "OpenAI.Codex_2p2nqsd0c76g0!App"),
    entry!("perplexity", "Perplexity", "Chat and research", "https://www.perplexity.ai/", 'P', "Comet"),
    entry!("copilot", "Microsoft Copilot", "Chat and research", "https://copilot.microsoft.com/", 'C', "Microsoft.Copilot_8wekyb3d8bbwe!App"),
    entry!("grok", "Grok", "Chat and research", "https://grok.com/", 'G'),
    entry!("le-chat", "Mistral Le Chat", "Chat and research", "https://chat.mistral.ai/", 'M'),
    entry!("deepseek", "DeepSeek", "Chat and research", "https://chat.deepseek.com/", 'D'),
    entry!("deepseek-api", "DeepSeek API", "APIs and models", "https://platform.deepseek.com/usage", 'D'),
    entry!("kimi", "Kimi", "Chat and research", "https://www.kimi.com/membership/subscription?tab=quota", 'K'),
    entry!("kimi-code", "Kimi Code", "Coding", "https://www.kimi.com/code", 'K'),
    entry!("zai", "Z.ai Coding Plan", "Coding", "https://z.ai/manage-apikey/subscription", 'Z'),
    entry!("minimax", "MiniMax Token Plan", "Coding", "https://platform.minimax.io/console/usage", 'M'),
    entry!("qwen", "Qwen", "Chat and research", "https://chat.qwen.ai/", 'Q'),
    entry!("meta-ai", "Meta AI", "Chat and research", "https://www.meta.ai/", 'M'),
    entry!("notebooklm", "NotebookLM", "Chat and research", "https://notebooklm.google.com/", 'N'),
    entry!("poe", "Poe", "Chat and research", "https://poe.com/", 'P'),
    entry!("you", "You.com", "Chat and research", "https://you.com/", 'Y'),
    entry!("cursor", "Cursor", "Coding", "https://cursor.com/dashboard/usage", 'C', "Anysphere.Cursor"),
    entry!("github-copilot", "GitHub Copilot", "Coding", "https://github.com/copilot", 'G'),
    entry!("antigravity", "Google Antigravity", "Coding", "https://antigravity.google/", 'A', "Google.Antigravity"),
    entry!("windsurf", "Windsurf", "Coding", "https://windsurf.com/", 'W'),
    entry!("kiro", "Kiro", "Coding", "https://kiro.dev/", 'K'),
    entry!("opencode", "OpenCode", "Coding", "https://opencode.ai/", 'O'),
    entry!("cline", "Cline", "Coding", "https://cline.bot/", 'C'),
    entry!("replit", "Replit", "Coding", "https://replit.com/", 'R'),
    entry!("lovable", "Lovable", "Build and create", "https://lovable.dev/", 'L'),
    entry!("bolt", "Bolt", "Build and create", "https://bolt.new/", 'B'),
    entry!("v0", "v0", "Build and create", "https://v0.app/", 'v'),
    entry!("midjourney", "Midjourney", "Build and create", "https://www.midjourney.com/", 'M'),
    entry!("runway", "Runway", "Build and create", "https://app.runwayml.com/", 'R'),
    entry!("elevenlabs", "ElevenLabs", "Build and create", "https://elevenlabs.io/", 'E'),
    entry!("openrouter", "OpenRouter", "APIs and models", "https://openrouter.ai/settings/credits", 'O'),
    entry!("ollama", "Ollama", "Coding", "https://ollama.com/", 'O'),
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
    fn color(&self) -> u32 { 0xFF9C_B4E8 }
    fn icon(&self) -> Icon { Icon::Letter(self.0.mark) }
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
