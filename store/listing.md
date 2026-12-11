# Halo: Usage sync

**Category**  Productivity

**Short description**

Syncs supported AI usage meters to the Halo desktop widget.

## Detailed description

See your remaining AI usage and reset times in Halo, a Windows desktop widget. The extension uses your active Chrome sign-ins to read the usage meters that supported sites already make available to you. Halo can show readings from ChatGPT and Codex, Claude, Gemini, Cursor, Perplexity, Grok, Le Chat, Kimi, and Muse where the provider exposes them.

Install Halo on Windows from the project’s GitHub Releases page. Open **Connect apps** in Halo Settings to choose which readings to sync. Some readings need a signed-in tab or a specific usage page, which Settings will show you. [Download Halo for Windows](https://github.com/JaivalJ/Halo/releases/latest)

## Single purpose

Sync supported AI usage meters and their reset times from Chrome to the local Halo desktop widget. The Muse integration also updates the local widget when a reply is ready or has been seen.

## Permission justifications

- `nativeMessaging` sends quota values, plan names when available, reset times, extension connection status, and Muse reply-status events to the local `com.halo.muse` Windows host.
- `https://muse.ai/*` reads the signed-in Muse account’s usage and reset meters and detects whether a reply is ready or has been seen.
- `https://gemini.google.com/*` reads the five-hour and weekly meters on the signed-in Gemini usage page.
- `https://claude.ai/*` reads the signed-in Claude organization’s session and weekly usage and reset times.
- `https://chatgpt.com/*` reads Codex plan usage and reset times with the active ChatGPT session.
- `https://cursor.com/*` and `https://www.cursor.com/*` read the current billing cycle’s AI usage and included meters on either Cursor hostname.
- `https://perplexity.ai/*` and `https://www.perplexity.ai/*` read the signed-in account’s remaining search, research, and related quota counts on either Perplexity hostname.
- `https://grok.com/*` reads the remaining counts for Grok’s supported free-tier meters.
- `https://chat.mistral.ai/*` reads remaining Le Chat message and research allowances.
- `https://www.kimi.com/membership/subscription*` reads the membership credit meter on Kimi’s subscription page.
- `http://127.0.0.1/*` lets the local Halo Settings page check whether this Chrome profile has the extension and read its version.

## Data usage

Halo’s developer collects and sells no user data. The extension sends supported usage numbers and related fields only to the local Halo app. It sends Muse reply status and a short reply excerpt used as a label only to that app. Provider requests go to the signed-in site they came from. The extension has no analytics or telemetry. [Halo privacy policy](https://github.com/JaivalJ/Halo/blob/main/PRIVACY.md)

## Listing screenshots

Provide at least one 1280 × 800 screenshot for the listing. The project owner will capture the widget and the Chrome setup flow. [Chrome Web Store listing requirements](https://developer.chrome.com/docs/webstore/cws-dashboard-listing)
