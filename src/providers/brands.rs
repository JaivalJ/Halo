use super::Icon;

macro_rules! brand {
    ($id:literal) => { ($id, include_bytes!(concat!("../../assets/brands/", $id, ".png"))) };
}

const BRANDS: &[(&str, &[u8])] = &[
    ("muse", include_bytes!("../../assets/muse-icon.png")),
    brand!("antigravity"),
    brand!("bolt"),
    brand!("chatgpt"),
    brand!("claude"),
    brand!("cline"),
    brand!("codex"),
    brand!("copilot"),
    brand!("cursor"),
    brand!("deepseek"),
    brand!("elevenlabs"),
    brand!("gemini"),
    brand!("github-copilot"),
    brand!("grok"),
    brand!("kimi"),
    brand!("kimi-code"),
    brand!("kiro"),
    brand!("le-chat"),
    brand!("lovable"),
    brand!("meta-ai"),
    brand!("midjourney"),
    brand!("minimax"),
    brand!("notebooklm"),
    brand!("ollama"),
    brand!("opencode"),
    brand!("openrouter"),
    brand!("perplexity"),
    brand!("poe"),
    brand!("qwen"),
    brand!("replit"),
    brand!("runway"),
    brand!("v0"),
    brand!("windsurf"),
    brand!("you"),
    brand!("zai"),
    brand!("luma"),
    brand!("stability"),
    brand!("fal"),
    brand!("vercel"),
    brand!("tavily"),
    brand!("firecrawl"),
    brand!("bfl"),
    brand!("elicit"),
    brand!("context7"),
    brand!("recraft"),
    brand!("ideogram"),
];

pub const NATIVE_SIZE: i32 = 32;
const BRAND_BYTES: usize = (NATIVE_SIZE * NATIVE_SIZE * 4) as usize;

#[repr(align(4))]
struct NativePixels([u8; BRAND_BYTES * BRANDS.len()]);

static NATIVE: NativePixels = NativePixels(*include_bytes!("../../assets/brand-pixels.bin"));

const INK_BYTES: usize = include_bytes!("../../assets/brand-pixels-ink.bin").len();
#[repr(align(4))]
struct InkPixels([u8; INK_BYTES]);
static INK: InkPixels = InkPixels(*include_bytes!("../../assets/brand-pixels-ink.bin"));

pub fn mono_index(index: usize) -> Option<usize> {
    usize::from(INK.0[index]).checked_sub(1)
}

pub fn monochrome_icon(id: &str, light: bool) -> Option<&'static [u8]> {
    let index = index(id)?;
    let mono = mono_index(index)?;
    if light {
        let offset = BRANDS.len().next_multiple_of(4) + mono * BRAND_BYTES;
        Some(&INK.0[offset..offset + BRAND_BYTES])
    } else {
        Some(&NATIVE.0[index * BRAND_BYTES..(index + 1) * BRAND_BYTES])
    }
}

pub fn index(id: &str) -> Option<usize> {
    let id = match id {
        "deepseek-api" => "deepseek",
        "codex" | "openai-api" => "chatgpt",
        "anthropic-api" => "claude",
        "runway-api" => "runway",
        "luma-api" => "luma",
        "stability-api" => "stability",
        "fal-api" => "fal",
        "vercel-ai-gateway" => "vercel",
        "tavily-api" => "tavily",
        "firecrawl-api" => "firecrawl",
        "xai-api" => "grok",
        "bfl-api" => "bfl",
        "openrouter-key" => "openrouter",
        "elicit-api" => "elicit",
        "context7-api" => "context7",
        "recraft-api" => "recraft",
        "ideogram-api" => "ideogram",
        _ => id,
    };
    BRANDS.iter().position(|(brand, _)| *brand == id)
}

pub fn icon(id: &str) -> Icon {
    index(id).map_or(Icon::Letter('•'), |index| {
        Icon::Image(&NATIVE.0[index * BRAND_BYTES..(index + 1) * BRAND_BYTES])
    })
}

pub fn accent(id: &str) -> u32 {
    let rgb = match id {
        "claude" | "anthropic-api" => 0xD97757,
        "codex" => 0x9A83FF,
        "muse" => 0x3B8BFF,
        "gemini" => 0x6695FF,
        "chatgpt" | "openai-api" => 0x36C89A,
        "perplexity" => 0x45BCD1,
        "copilot" => 0x779CFF,
        "grok" | "cursor" | "v0" | "runway" | "runway-api" | "elevenlabs" | "ollama" => 0xACB5C8,
        "luma-api" | "stability-api" => 0xBC93EB,
        "le-chat" => 0xFF9A39,
        "deepseek" | "deepseek-api" => 0x627DFF,
        "kimi" | "kimi-code" => 0x6C9CFF,
        "zai" => 0x9EAED0,
        "minimax" => 0xFF697E,
        "qwen" => 0x9B83FA,
        "meta-ai" => 0x668EFF,
        "notebooklm" => 0xACA0F4,
        "poe" => 0xAC8AFF,
        "you" => 0x9C87FD,
        "github-copilot" => 0x91A5EF,
        "antigravity" => 0x81A5FF,
        "windsurf" => 0x65C9BE,
        "kiro" => 0xA583F5,
        "opencode" => 0xA6A3F1,
        "cline" => 0x64C5DB,
        "replit" => 0xFF884D,
        "lovable" => 0xFF8AAC,
        "bolt" => 0x4DA6FF,
        "midjourney" => 0xA2ACC5,
        "openrouter" => 0x94AAFD,
        _ => 0x9CB4E8,
    };
    0xFF00_0000 | rgb
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_built_in_has_a_png_logo() {
        for provider in super::super::all() {
            let index = super::index(provider.id()).unwrap_or_else(|| panic!("No logo for {}", provider.id()));
            let bytes = super::BRANDS[index].1;
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "Invalid logo for {}", provider.id());
        }
    }

    #[test]
    fn only_white_logos_switch_artwork_and_keep_their_alpha() {
        use super::{monochrome_icon, BRANDS};
        let expected = ["luma", "stability", "fal", "tavily", "firecrawl", "bfl", "recraft", "ideogram"];
        let actual: Vec<_> = BRANDS.iter().filter_map(|&(id, _)| {
            let white = monochrome_icon(id, false)?;
            let ink = monochrome_icon(id, true).unwrap();
            assert_ne!(white, ink, "{id}");
            for (white, ink) in white.chunks_exact(4).zip(ink.chunks_exact(4)) {
                assert_eq!(white[3], ink[3], "{id}");
            }
            assert!(ink.chunks_exact(4).any(|p| p[3] >= 200 && p[..3].iter().all(|&channel| channel <= 0x3a)), "{id}");
            Some(id)
        }).collect();
        assert_eq!(actual, expected);
        assert!(monochrome_icon("codex", true).is_none());
    }
}
