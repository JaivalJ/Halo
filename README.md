# Halo for Windows

Halo is a small, always-on-top Windows widget that shows how much usage you have left on your AI subscriptions and when your limits reset. See your remaining allowance for ChatGPT, Claude, Gemini, Perplexity, Cursor, and more before you hit a limit mid-task. Halo runs on your PC, requires no Halo account, and collects no telemetry.

<p align="center"><img src="assets/screenshot.png" width="400" alt="The Halo widget showing ChatGPT, Claude, Gemini and Perplexity, with the hover card listing each app's limits and reset times"></p>

## What you need

- Windows 10 or 11.
- Google Chrome for usage tracking on most chat apps.
- Claude Code or the Codex command-line tool if you want to track those accounts through a terminal sign-in. Both are optional.

## Get started (about 5 minutes)

1. Download the Windows ZIP from [Releases](https://github.com/JaivalJ/Halo/releases/latest). Right-click the ZIP and choose **Extract All**. Keep the `extension` folder next to `Halo.exe`.

   Halo isn’t code-signed, so Windows SmartScreen may warn you the first time you open it. Choose **More info**, then **Run anyway**. To check the download, compare it with `SHA256SUMS.txt` from the same release.
2. Open `Halo.exe`. On first launch, the widget appears at the edge of your screen and Halo Settings opens to **Connect apps** in your default browser.
3. Add the Halo extension to Chrome. Most chat apps (Gemini, Perplexity, Cursor and others) can only be read this way, so do it once even if you mainly use a terminal.
   1. Type `chrome://extensions` in Chrome’s address bar.
   2. Turn on **Developer mode** (top right).
   3. Choose **Load unpacked** (top left) and select the `extension` folder from the Halo download.
   4. Go back to Halo Settings and refresh the page.

   The extension reads the usage numbers from AI sites you’re already signed in to and passes them to Halo on your PC. It only talks to those sites, the same way your open tab does. If you use more than one Chrome profile, load it in the profile where you’re signed in to your AIs.
4. In **Connect apps**, pick an app and follow its connection steps. For Chrome, choose the app’s open button, such as **Open Gemini in Chrome**, and sign in. Choose **Show extension install steps** if you need help adding the extension. Once you’re signed in, return to **Connect apps** and select **Check connection**. Choosing a connection adds the app to the widget if needed.

   | App | How Halo reads it | What you do |
   | --- | --- | --- |
   | ChatGPT / Codex | Codex command-line sign-in or Chrome | Use your existing Codex sign-in, open the Codex sign-in from Halo, or open Codex usage in Chrome and sign in. |
   | Claude | Claude Code sign-in or Chrome | Use your existing Claude Code sign-in, open the Claude Code sign-in from Halo, or sign in to Claude in Chrome and open its usage settings. |
   | Gemini | Chrome | Open a signed-in Gemini chat or the Gemini usage page. |
   | Perplexity | Chrome | Open Perplexity and sign in. |
   | Cursor | Chrome | Sign in to Cursor and open the usage dashboard. |
   | Grok | Chrome | Open Grok and sign in. Halo reads the free-tier limits Grok reports. |
   | Mistral Le Chat | Chrome | Open Le Chat and sign in. |
   | Kimi | Chrome | Sign in to Kimi and open the subscription page with the usage meter visible. |
   | Muse | Chrome | Open Muse and sign in. |
   | Developer APIs | API key | Pick the API tracker, follow its key link, and paste your provider key. |
   | Apps marked **Shortcut only** | Optional local usage file | Add a shortcut to open the app from the widget, or import usage if you can export it. |

5. Hover over the widget. After a reading arrives, you’ll see the app’s limits and a label such as “Updated 3m ago”. If Halo is waiting for a Chrome reading, open the app’s page in Chrome and leave it visible until the first reading arrives.

## Using the widget

- Hover for usage details and reset times. Standard layouts also show how long ago each tile was updated.
- Click an app’s tile to open it. Drag the widget to move it.
- Right-click the widget for **Settings**, **Refresh now**, or **Hide**. **Refresh now** checks all enabled apps.
- Press `Ctrl+Alt+U` to show or hide the widget.
- In **Settings**, open **Widget** to find **Always on top** and **Start with Windows**.
- Readings turn grey after 24 hours without a new sample. An expired limit can show “awaiting refresh” sooner.

## Troubleshooting

### An app says “Not signed in”. What should I do?

Sign in to the account you want to track. If you chose Chrome, use the profile with the Halo extension and open the app’s page. If you chose Claude Code or Codex, finish signing in through that tool on this PC. Return to **Connect apps** and select **Check connection**.

### Why does Halo say the extension was not detected?

Open `chrome://extensions` in the Chrome profile you use for your AI accounts. Make sure **Developer mode** is on and the Halo extension is loaded and enabled. Halo checks the profile that opened its settings page. If Settings opened in Edge, copy the address from Edge and open it in that Chrome profile. Then select **Check connection**.

### Why did my readings stop updating?

Open the provider’s page in Chrome, check that you’re still signed in, and refresh the tab. Then right-click the widget and choose **Refresh now**. The extension needs a signed-in provider page to get a new reading. Providers sometimes change their sites or the usage endpoints Halo reads. Sync can stop until the extension is updated.

### Why did the settings page stop responding?

The local settings server stops after two minutes without requests. Right-click the widget and choose **Settings** to reopen it.

### Where did my widget go?

Press `Ctrl+Alt+U` to show it again.

### How do I update Halo?

Right-click the widget and choose **Exit**. Replace the app files with the new release, including the contents of the `extension` folder. In `chrome://extensions`, choose **Reload** on the Halo extension, then refresh your provider tabs. Open the new `Halo.exe`. Your settings carry over.

**Connect apps** warns you if Chrome is still running an older Halo extension. Select **Copy address**, paste it into your Chrome profile’s address bar, then click **Reload** on Halo.

## Privacy

Halo stores preferences and usage readings on your PC in `%APPDATA%\Halo`. Windows encrypts API keys you save in Halo for your Windows account, separately from your preferences. The extension sends usage fields to the local widget. It also sends local reply-status updates for Muse. Your sign-in files and session data stay on your PC. Halo sends the credentials needed for a usage request only to the provider that issued them. Halo has no telemetry server.

## Advanced

### Developer API tracking

In **Connect apps**, choose the API tracker you want. You can also browse **Developer APIs** in **App library**. Follow the key link, paste your key, and choose **Connect with API key**. You can also supply an existing key through a Windows environment variable.

Developer accounts have their own billing or credits. ChatGPT / Codex, Claude, Grok, DeepSeek, and Runway link to separate developer trackers in **Connect apps** so you can display both readings. Halo sends the key only to the provider’s read-only usage endpoint and makes no inference requests.

| Provider | Key / env var | Shows | Docs link |
| --- | --- | --- | --- |
| OpenAI API | Organization Admin API key, `OPENAI_ADMIN_KEY` | Month-to-date API spend | [OpenAI Costs API](https://developers.openai.com/api/reference/resources/admin/subresources/organization/subresources/usage/methods/costs) |
| Anthropic API | Claude Console organization Admin API key, `ANTHROPIC_ADMIN_KEY` | Month-to-date organization spend. Usage can take several hours to appear. | [Claude Usage and Cost Analytics API](https://platform.claude.com/docs/en/manage-claude/usage-cost-analytics-api) |
| Ideogram API | Key owned by an organization admin, `IDEOGRAM_API_KEY` | Month-to-date API spend | [Ideogram usage and spend](https://developer.ideogram.ai/api-reference/account/usage) |
| OpenRouter API Key | Regular model key, `OPENROUTER_API_KEY` | That key’s reported budget and monthly spend | [OpenRouter current key API](https://openrouter.ai/docs/api/api-reference/api-keys/get-current-api-key) |
| Vercel AI Gateway | AI Gateway key, `AI_GATEWAY_API_KEY` | Team gateway credit balance and lifetime spend | [Vercel AI Gateway REST API](https://vercel.com/docs/ai-gateway/sdks-and-apis/rest-api#check-credit-balance) |
| DeepSeek API | `DEEPSEEK_API_KEY` | Prepaid USD or CNY balance. The separate DeepSeek tile opens the chat product. | [DeepSeek balance API](https://api-docs.deepseek.com/api/get-user-balance/) |
| Kimi Code | `KIMI_CODE_API_KEY`. International by default. Set `KIMI_CODE_REGION` to `cn` for a China-region key. | Reported five-hour, weekly, and membership credit pools | [Kimi Code account types](https://www.kimi.com/en/help/kimi-code/faq), [Quota schemas](https://github.com/steipete/CodexBar/blob/main/docs/kimi.md) |
| Poe | `POE_API_KEY` | Available plan and add-on points | [Poe point balance API](https://creator.poe.com/api-reference/getCurrentBalance) |
| OpenRouter | Management key for the account you want to track, `OPENROUTER_MANAGEMENT_KEY` | Purchased credit balance | [OpenRouter credits API](https://openrouter.ai/docs/api/api-reference/credits/get-remaining-credits) |
| Z.ai Coding Plan | Global Coding Plan key, `ZAI_API_KEY` | Five-hour, weekly, and MCP usage when reported | [Z.ai quota API](https://github.com/zai-org/zcode/blob/main/docs/coding-plan-quota-remaining-api.md) |
| MiniMax Token Plan | `MINIMAX_API_KEY`. Set `MINIMAX_REGION` to `cn` for a China-region key. | Reported five-hour and weekly Token Plan percentages | [MiniMax Token Plan response fields](https://github.com/steipete/CodexBar/blob/main/Tests/CodexBarTests/MiniMaxCurrentTokenPlanResponseTests.swift) |
| ElevenLabs | Key with subscription read access, `ELEVENLABS_API_KEY` | Included usage and reset time | [ElevenLabs subscription API](https://elevenlabs.io/docs/api-reference/user/subscription/get/) |
| xAI API | Management API key (`XAI_MANAGEMENT_API_KEY`) and team ID (`XAI_TEAM_ID`) | Prepaid credit balance | [xAI billing management API](https://docs.x.ai/developers/rest-api-reference/management/billing) |
| Runway API | `RUNWAYML_API_SECRET` | Developer organization’s credit balance | [Runway developer API](https://docs.dev.runwayml.com/api/) |
| Luma Dream Machine API | `LUMAAI_API_KEY` | Developer credit balance | [Dream Machine credits API](https://docs.lumalabs.ai/reference/getcredits) |
| Stability AI API | `STABILITY_API_KEY` | Available credits | [Stability AI balance](https://prod-nlb.stability.ai/docs#tag/v1user) |
| Black Forest Labs API | `BFL_API_KEY` | Available credits | [Black Forest Labs credits](https://docs.bfl.ml/api-reference/get-the-users-credits) |
| Recraft API | `RECRAFT_API_TOKEN` | Available credits | [Recraft endpoints](https://www.recraft.ai/docs/api-reference/endpoints) |
| fal API | Readonly or Billing key, `FAL_BILLING_KEY` | Account credit balance | [fal Account Billing](https://fal.ai/docs/platform-apis/v1/account/billing) |
| Tavily API | `TAVILY_API_KEY` | Included plan credit usage | [Tavily usage](https://docs.tavily.com/documentation/api-reference/endpoint/usage) |
| Firecrawl API | `FIRECRAWL_API_KEY` | Remaining team credits | [Firecrawl credits](https://docs.firecrawl.dev/api-reference/endpoint/credit-usage) |
| Elicit API | `ELICIT_API_KEY` | Research plan usage and reported extra spend | [Elicit API](https://docs.elicit.com/) |
| Context7 API | `CONTEXT7_API_KEY` | Included monthly request usage and applicable extra spend | [Context7 usage](https://context7.com/docs/api-reference/usage/get-api-usage) |

### Local usage files and custom apps

Every listed or custom app can use a local JSON reading. In **Connect apps**, pick the app, open **Use a local usage file**, select your file, and choose **Import reading**. For ongoing updates, have a script or exporter write to the path shown in Halo and choose **Use the script’s file**. **Refresh now** in the widget’s right-click menu rereads the file.

```json
{
  "plan": "Pro",
  "limits": [
    { "label": "Weekly", "used_percent": 25, "resets_at": 1797128520 },
    { "label": "Research", "remaining": 12 },
    { "label": "This month", "currency": "USD", "spend_minor": 199 }
  ]
}
```

`resets_at` is optional and uses Unix seconds. Each limit takes one of `used_percent`, `remaining` (a whole count), `credits` (which can be fractional), `balance_minor`, or `spend_minor`. For balance or spend, set `currency` to `USD` or `CNY` and give the amount in cents or fen.

In **App library**, choose **Add custom app** to add a website shortcut. A custom app can read a usage file named after its generated ID. Previously configured custom apps from `providers.json` carry over.

Some developer platforms, including the Perplexity API and Gemini API, only show usage in their own dashboards, and Halo has no built-in connection for them. You can still display their exported readings with a local usage file.

### Automatic readings and click actions

In an app’s **Options**, **Usage source** controls how Halo reads its limits. **Automatic** uses Halo’s default source for that app. You can choose a specific source where available, follow a local usage file, or use the tile as a shortcut. Browser, desktop, and terminal versions of an app can share an account allowance. Halo shows the limits the provider reports.

- Claude uses a fresh Chrome reading first. It tries the Claude Code account when the browser reading ages out or the five-hour window resets. If Anthropic rate limits Claude Code usage requests, Halo waits and honors any longer retry delay from Anthropic. Chrome sync needs an account response that lists exactly one Claude organization.
- ChatGPT / Codex shows the usage windows OpenAI reports. **Automatic** tries the Codex CLI account first, then falls back to signed-in Chrome. If you had separate ChatGPT and Codex tiles, Halo keeps the Codex tile’s order and settings.
- Gemini shows the five-hour and weekly meters Google reports for your plan. [Gemini Apps Help](https://support.google.com/gemini/answer/16275805)
- Muse sends usage and reply status through the Chrome extension.
- Cursor shows included usage and any separate model pools returned by your signed-in dashboard.
- Perplexity and Mistral Le Chat show the remaining counts the provider returns for each feature. Perplexity reads usage from Chrome while you work in the desktop app, Comet, or the browser.
- Kimi reads membership credit usage from the signed-in subscription page. Keep the meter visible while it syncs. Refresh the page for a new sample if the displayed reading stays the same. [Kimi subscription page](https://www.kimi.com/membership/subscription?tab=quota), [Kimi membership help](https://www.kimi.com/en/help/membership/membership-account-query)
- Grok reads free-tier limits. For plans without those fields, use a shortcut or a local usage file.

**Click action** controls what opens when you click a tile. With **Automatic**, Claude Code and Codex can return to an available finished terminal session. Otherwise, Halo tries the supported Windows app and falls back to the website. **Open Windows app** is available where Halo has a Windows launch target. ChatGPT / Codex lets you choose the desktop app, ChatGPT on the web, Codex on the web, or the Codex CLI. For Perplexity, choose the Microsoft Store desktop app, Comet, or the website. Its automatic order is the desktop app, Comet, then the website.

### Widget settings

- **Widget** shows a preview and the current app order. Use the arrows to reorder apps. Under **Display**, set the layout, the hover card, and which limit the widget shows first. Choose the weekly limit, the five-hour limit when available, or the lowest remaining allowance.
- **App library** lets you search for apps, see how Halo can read them, and switch them on. Newly enabled apps appear at the end of the widget.
- An app’s **Options** let you change its **Accent color**. The logo artwork stays the same. **Use default** restores the standard color.
- Choose **Save changes** to apply layout, provider, and color changes. **Start with Windows** applies immediately.

## Build from source

Build with stable Rust on Windows using `cargo build --release --locked`. Set `CARGO_TARGET_DIR` before building to keep build files out of a synced checkout. `tools/package.ps1` builds the portable ZIP with Halo and the Chrome extension.

Run `cargo test --locked` and the Node fixtures in `tests` to check settings, layouts, and browser-to-app data. After changing a logo PNG, run `python tools/make-brand-pixels.py` with Pillow installed to regenerate the desktop and settings logos.

The desktop widget has no embedded browser. Browser launches, API requests, and the temporary settings server run in separate processes that exit when their work finishes. Chrome updates refresh local readings without repeating API requests.

Browser adapter protocol references include the Cursor usage response and notes on provider usage endpoints. [Cursor current-period response](https://github.com/stablyai/orca/issues/31803), [Provider usage endpoint notes](https://github.com/finch-technology-enterprise/ai-usage-monitor-chrome#how-it-works)

## License and credits

Halo is available under the [MIT license](LICENSE). Provider logos identify their services and belong to their owners. Most logos come from [Lobe Icons](https://github.com/lobehub/lobe-icons). Muse uses an icon from [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Muse_icon.svg). Bolt, Context7, Cursor, Elicit, Kimi Code, NotebookLM, OpenRouter, Vercel, You.com, and Z.ai use their published site icons. The [LobeHub MIT notice](assets/brands/LICENSE-LobeHub.txt) accompanies the Windows ZIP.
