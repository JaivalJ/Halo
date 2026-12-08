# Halo for Windows

Halo is an always-on-top widget for the AI tools you use. The pill shows the remaining allowance. Hover for individual limits and reset times, drag to move it, and right-click to customize it. **Ctrl+Alt+U** shows or hides the widget.

## Install

1. Download the Windows ZIP from [GitHub Releases](https://github.com/JaivalJ/Halo/releases/latest) and choose **Extract All**. Keep the `extension` folder next to `Halo.exe`.
2. Open `Halo.exe`. On a fresh install, Halo opens **Connect apps** in your default browser. You can also find your app in the **App library** and click **Usage setup**. Choose one of the actions for that app to start tracking. Halo adds the app to the widget and applies the connection in the same step.
3. For browser usage, install the Halo extension once in each Chrome profile you use to sign in. Halo shows those steps when it has no extension check-in or browser reading yet. In Chrome, open `chrome://extensions`, enable **Developer mode**, choose **Load unpacked**, and select Halo’s `extension` folder. Then use the app’s **Open in Chrome** action and use **Check connection** to see when a reading arrives. For a supported CLI, use its sign-in action or reuse your existing sign-in.

When upgrading, quit Halo before replacing the app files. To update an existing Chrome extension, open the Extensions page and press **Reload** on Halo after replacing its files. Then refresh the provider tabs. Your Halo settings carry over when you open the new version.

`SHA256SUMS.txt` contains the checksum for verifying the Windows ZIP.

## Customize Halo

Right-click the widget and choose **Settings**. Halo opens the settings page in your default browser. It runs on your PC and stops serving the page after two minutes without requests. The desktop widget has no embedded browser.

- **Widget** shows the current order and a preview. Use the up and down arrows next to an app to reorder it.
- **App library** lets you search for and turn on apps. Each entry shows whether usage comes from Chrome, a CLI account, an API key, or a local file. Newly enabled apps appear at the end of the widget.
- **Display** controls the layout and hover card. Choose whether the pill highlights the weekly meter, the five-hour meter when available, or the lowest remaining allowance.
- Each app’s **Options** include its **Usage source**, **Click action**, and **Accent color**. The color applies to the widget’s usage accents and leaves the logo artwork intact. **Use default** restores the app’s standard color.
- **Usage source** in Options controls where Halo gets readings. **Automatic** uses Halo’s default source for that app. The Chrome extension reads usage from a signed-in tab. A website shortcut can display usage from a file you provide.
- **Click action** controls what opens when you click the widget. **Automatic** returns to an available finished Claude Code or Codex terminal session, or opens the supported Windows app and falls back to the website. Halo offers **Open Windows app** when it has a Windows launch target for that entry.
- **Save changes** applies layout, provider, and color changes to the running widget. The **Start with Windows** switch applies immediately.

## Automatic readings

- **Claude** uses a fresh Chrome reading first in Automatic, then tries the Claude Code account when that reading ages out or the five-hour window resets. If Anthropic rate limits the local source, Halo waits before retrying and honors longer provider retry delays. Claude’s browser adapter needs a session with one organization selected by the account response.
- **ChatGPT / Codex** shows the usage windows OpenAI reports, using the local Codex CLI account first and signed-in Chrome as a fallback. Under **Click action**, choose the desktop app, ChatGPT web, Codex web, or the Codex CLI. If both tiles were visible in an older version, Halo keeps the Codex tile’s order and settings.
- **Gemini** shows the five-hour and weekly meters Google reports for your plan. Open a signed-in Gemini chat or its Usage limits page to sync. Halo keeps the last readings across app restarts and flags them after an hour without a fresh browser sample.
- **Muse** gets usage and reply status through the Chrome extension.
- **Cursor** reads included usage and any separate model pools the signed-in dashboard returns.
- **Perplexity** and **Mistral Le Chat** show the remaining counts returned for each feature. In Perplexity’s **Click action**, choose the Microsoft Store desktop app, Comet, or the website. Usage readings come from your signed-in Perplexity account in Chrome while you work in your choice of app.
- **Kimi** reads membership credit usage from the signed-in [subscription page](https://www.kimi.com/membership/subscription?tab=quota). Keep the displayed usage meter visible while it syncs. Refresh that page for a new sample when the displayed reading stays unchanged. [Kimi membership help](https://www.kimi.com/en/help/membership/membership-account-query)
- **Grok** reads the free-tier allowance fields. Plans without those fields can use the shortcut or local-file mode.

Browser adapters sync from signed-in pages using the existing session. Account quotas can be shared between a service’s browser, desktop, and terminal products. Halo doesn’t estimate unreported caps. Some adapters use internal provider endpoints, so a service update can temporarily interrupt sync.

## Track a paid account or API balance

Find the provider under **Settings → App library → Usage setup**. Follow its key link, paste a provider key into Halo, then click **Connect with API key**. Windows encrypts the saved key for your account. Halo sends it only to the provider’s read-only usage endpoint. Existing keys supplied through Windows environment variables still work.

- **DeepSeek API** uses `DEEPSEEK_API_KEY` for its prepaid USD or CNY balance. The separate **DeepSeek** tile opens the chat product. [DeepSeek balance API](https://api-docs.deepseek.com/api/get-user-balance/)
- **Kimi Code** uses `KIMI_CODE_API_KEY` for reported five-hour, weekly, and membership credit pools. International is the default. Set `KIMI_CODE_REGION` to `cn` for a China-region key. [Kimi Code account types](https://www.kimi.com/en/help/kimi-code/faq) · [Quota schemas](https://github.com/steipete/CodexBar/blob/main/docs/kimi.md)
- **Poe** uses `POE_API_KEY` for available plan and add-on points. [Poe point balance API](https://creator.poe.com/api-reference/getCurrentBalance)
- **OpenRouter** uses `OPENROUTER_MANAGEMENT_KEY` for the purchased credit balance. Create a management key for the account you want to track. [OpenRouter credits API](https://openrouter.ai/docs/api/api-reference/credits/get-remaining-credits)
- **Z.ai Coding Plan** uses `ZAI_API_KEY` from its global Coding Plan. It shows five-hour, weekly, and MCP usage when reported. [Z.ai quota API](https://github.com/zai-org/zcode/blob/main/docs/coding-plan-quota-remaining-api.md)
- **MiniMax Token Plan** uses `MINIMAX_API_KEY` and shows the five-hour and weekly percentages reported by the current Token Plan endpoint. Set `MINIMAX_REGION` to `cn` for a China-region key. [MiniMax Token Plan response fields](https://github.com/steipete/CodexBar/blob/main/Tests/CodexBarTests/MiniMaxCurrentTokenPlanResponseTests.swift)
- **ElevenLabs** uses `ELEVENLABS_API_KEY` with subscription read access for included usage and its reset time. [ElevenLabs subscription API](https://elevenlabs.io/docs/api-reference/user/subscription/get/)

For services or plans without an automatic reading, Halo offers a shortcut and a local usage file.

## Use a local usage file or add your own AI

Every listed provider can use a local JSON reading. Choose **Local usage file** under the app’s **Options**, then write `%APPDATA%\Halo\usage\<id>.json`. Use the provider ID from `src/providers/catalog.rs`, or one of `claude`, `codex`, `gemini`, and `muse`. **Refresh now** in the widget’s right-click menu rereads it.

```json
{
  "plan": "Pro",
  "limits": [
    { "label": "Weekly", "used_percent": 25, "resets_at": 1797128520 },
    { "label": "Research", "remaining": 12 }
  ]
}
```

`resets_at` is optional and uses Unix seconds. Each limit takes `used_percent`, `remaining`, or `balance_minor` with `currency` set to `USD` or `CNY`. Balance values are integers in cents or fen.

Use **App library → Add custom app** to add a website shortcut. Custom apps also support a local usage file named after their generated ID. Previously configured custom apps from `providers.json` carry over.

## Data and build

Halo stores preferences and quota readings under `%APPDATA%\Halo`. API keys supplied in Usage setup are encrypted separately from preferences. Browser adapters send only the quota fields to the local widget. Login files and session values stay local except when Halo sends the relevant credentials to their issuing provider for the usage request. Halo has no telemetry server.

The widget keeps browser launches, API polling, and the temporary settings server in separate processes that exit when their work finishes. Browser updates refresh local readings without repeating API requests.

Build with stable Rust on Windows using `cargo build --release --locked`. To keep build files out of a synced checkout, set `CARGO_TARGET_DIR` before building. `tools/package.ps1` builds a portable ZIP with Halo and the companion extension. `cargo test --locked` and the Node fixtures in `tests` cover the settings, layouts, and browser-to-app data. After changing a logo PNG, run `python tools/make-brand-pixels.py` with Pillow installed to regenerate the desktop and Settings logos.

Protocol references for the browser adapters include the [Cursor current-period response](https://github.com/stablyai/orca/issues/31803) and [provider usage endpoint notes](https://github.com/finch-technology-enterprise/ai-usage-monitor-chrome#how-it-works). Gemini’s account windows are described in [Gemini Apps Help](https://support.google.com/gemini/answer/16275805).

Halo is available under the [MIT license](LICENSE). Provider logos identify the respective services and belong to their owners. Most logo assets come from [Lobe Icons](https://github.com/lobehub/lobe-icons). Muse uses [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Muse_icon.svg). Bolt, Cursor, Kimi Code, NotebookLM, OpenRouter, You.com, and Z.ai use their published site icons. The [LobeHub MIT notice](assets/brands/LICENSE-LobeHub.txt) accompanies the Windows ZIP.
