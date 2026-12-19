# Halo for Windows

Halo is a small, always-on-top Windows widget that shows how much usage you have left on your AI subscriptions and when your limits reset. See your remaining allowance for ChatGPT, Claude, Gemini, Perplexity, Cursor, and more before you hit a limit mid-task. Halo runs on your PC, requires no Halo account, and collects no telemetry.

<p align="center"><img src="assets/screenshot.png" width="400" alt="The Halo widget showing ChatGPT, Claude, Gemini and Perplexity, with the hover card listing each app's limits and reset times"></p>

## What you need

- Windows 10 or 11.
- Google Chrome for apps you connect through the extension.
- The Microsoft Edge WebView2 Runtime for apps you connect inside Halo.
- Claude Code or the Codex command-line tool if you want to track those accounts through a terminal sign-in. Both are optional.

## Get started (about 5 minutes)

1. Download the Windows ZIP from [Releases](https://github.com/JaivalJ/Halo/releases/latest). Right-click the ZIP and choose **Extract All**. Keep the extracted files and folders together.

   Halo isn’t code-signed, so Windows SmartScreen may warn you the first time you open it. Choose **More info**, then **Run anyway**. To check the download, compare it with `SHA256SUMS.txt` from the same release.
2. Open `Halo.exe` and choose **Install** (recommended) or **Keep portable**. Install copies Halo and its bundled extension to your Windows user folder, adds a Start menu shortcut and an Installed apps entry, and keeps your start-with-Windows setting if you enabled it. Keep portable runs the app from the folder you extracted. Both choices register Halo with Chrome so the extension can send readings to the widget. When Halo opens, the widget appears at the edge of your screen and Settings opens to **Set up** in your default browser.
3. If an app you want to track uses Chrome, add the Halo extension once in that Chrome profile. Gemini and Kimi use the extension. Muse can also connect directly to its Windows app.
   1. Type `chrome://extensions` in Chrome’s address bar.
   2. Turn on **Developer mode** (top right).
   3. Choose **Load unpacked** (top left) and select the `extension` folder shown in **Set up**. If you kept Halo portable, use the folder next to the `Halo.exe` you opened.
   4. Go back to Halo Settings and refresh the page.

   The extension reads the usage numbers from AI sites you’re already signed in to and passes them to Halo on your PC. It only talks to those sites, the same way your open tab does. If you use more than one Chrome profile, load it in the profile where you’re signed in to your AIs.
4. In **Set up**, pick an app and follow its connection steps. For Chrome, open the provider’s page and sign in. Go back to **Set up** to check the connection. Choosing a connection adds the app to the widget if needed.

   | App | How Halo reads it | What you do |
   | --- | --- | --- |
   | ChatGPT / Codex | Existing file-based Codex sign-in first, Chrome as fallback | Use the sign-in saved by Codex desktop or CLI. For Chrome, open Codex usage and sign in. |
   | Claude | Existing Claude Code sign-in first, Chrome as fallback | Use your existing Claude Code sign-in. For Chrome, sign in to Claude and open its usage settings. |
   | Gemini | Chrome | Open a signed-in Gemini chat or the Gemini usage page. |
   | Perplexity | Inside Halo or Chrome | Sign in to Perplexity. |
   | Cursor | Inside Halo or Chrome | Sign in to Cursor. If using Chrome, open the usage dashboard. |
   | Grok | Inside Halo or Chrome | Sign in to Grok. Halo reads the free-tier limits Grok reports. |
   | Mistral Le Chat | Inside Halo or Chrome | Sign in to Le Chat. |
   | Kimi | Chrome | Sign in to Kimi and open the subscription page with the usage meter visible. |
   | Muse | Muse Windows app or Chrome | In Halo?s Muse setup, turn on **Read usage from the Muse app**, then restart Muse and sign in. For Chrome, open Muse and sign in. |
   | Developer APIs | API key | Pick the API tracker, follow its key link, and paste your provider key. |
   | Shortcut apps | Optional local usage file | Add a shortcut to open the app from the widget, or import usage if you can export it. |

5. Hover over the widget. After a reading arrives, you’ll see the app’s limits and a label such as “Updated 3m ago”. If Halo is waiting for a Chrome reading, open the app’s page in Chrome and leave it visible until the first reading arrives.

WinGet support is coming soon.

### Sign in inside Halo

In **Set up**, choose Perplexity, Grok, Mistral Le Chat, or Cursor and click **Sign in inside Halo**. If the pass shows Chrome first, choose **Sign in inside Halo instead**. Sign in in the window that opens. Halo adds the app to your widget after it receives its first usage reading. If you normally sign in with Google, use email where available or connect through Chrome.

This connection uses the Microsoft Edge WebView2 Runtime. If it’s missing, use the download link shown on the app’s pass. Halo keeps a separate session and its readings on this PC under `%LOCALAPPDATA%\Halo\WebView2\<provider>`. Use **Check usage** for a fresh reading or **Sign out** to delete that app’s Halo session and saved readings. With **Automatic**, Halo can use your signed-in Chrome tab after you sign out inside Halo.

### Uninstall

Open Windows **Installed apps**, find **Halo**, and uninstall it, or right-click the widget, open **Settings**, and uninstall Halo from **Widget**. You can also choose to delete your settings, saved readings, saved API keys, and sessions inside Halo. For a portable copy, use the **Widget** option to clear its Windows registration, then delete the extracted folder.

Open `chrome://extensions` and remove the Halo extension from each Chrome profile where you loaded it.

## Using the widget

- Hover for usage details and reset times. Standard layouts also show how long ago each tile was updated.
- Click an app’s tile to open it. Drag the widget to move it.
- Right-click the widget for **Settings**, **Refresh now**, or **Hide**. **Refresh now** checks all enabled apps.
- Press `Ctrl+Alt+U` to show or hide the widget.
- In **Settings**, open **Widget** to control whether Halo stays on top or starts with Windows.
- Halo alerts you when you’re running low on usage. By default, it alerts at 90% used, once per limit’s reset window. Choose alert thresholds in **Widget**.
- Sync messages tell you when an app needs you to sign in again or Halo can’t read its usage. Check the affected app in **Set up**.
- You can enable an update check in **Widget**. It’s off by default. When enabled, Halo checks GitHub at most once a day and shows available updates in **Set up**.
- Readings turn grey after 24 hours without a new sample. An expired limit can show “awaiting refresh” sooner.

## Troubleshooting

### An app says “Not signed in”. What should I do?

Sign in to the account you want to track. If you chose Chrome, use the profile with the Halo extension and open the app’s page. If you chose **Sign in inside Halo**, reopen it from the app’s pass. If you chose Claude Code or Codex, finish signing in through that tool on this PC. Return to **Set up** to check the connection.

### Why does Halo say the extension was not detected?

Open `chrome://extensions` in the Chrome profile you use for your AI accounts. Make sure **Developer mode** is on and the Halo extension is loaded and enabled. Halo checks the profile that opened its settings page. If Settings opened in Edge, copy the address from Edge and open it in that Chrome profile. Then check the connection in **Set up**.

### Why did my readings stop updating?

Open the provider’s page in Chrome, check that you’re still signed in, and refresh the tab. Then right-click the widget and choose **Refresh now**. The extension needs a signed-in provider page to get a new reading. Providers sometimes change their sites or the usage endpoints Halo reads. Sync can stop until the extension is updated.

### Why did the settings page stop responding?

The local settings server stops after two minutes without requests. Right-click the widget and choose **Settings** to reopen it.

### Where did my widget go?

Press `Ctrl+Alt+U` to show it again.

### How do I update Halo?

Right-click the widget and choose **Exit**. Download and extract the new ZIP. If you installed Halo, open the new `Halo.exe` and choose **Update**. For a portable copy, replace the files in your portable folder, including `extension`, and open `Halo.exe` there. Your settings carry over.

**Set up** warns you if Chrome is still running an older Halo extension. Open `chrome://extensions` in your Chrome profile, choose **Reload** on Halo, and refresh your provider tabs.

## Privacy

Halo stores preferences and usage readings on your PC in `%APPDATA%\Halo`. Windows encrypts saved API keys for your Windows account. The extension sends usage and sync status to the local widget. Muse usage readings from either source can include reply status and a short excerpt used as a widget label. Halo makes usage requests only to the providers you connect. The optional update check contacts `api.github.com` and is off by default. Halo collects no telemetry.

Halo can reuse your local Claude Code and Codex sign-ins to request account usage from Anthropic and OpenAI, respectively. Halo reads these sign-ins in place. **Sign in inside Halo** stores its own WebView2 sessions on this PC.

Each time Halo starts, including when you run it as a portable app, it registers itself in your Windows account’s registry so the Chrome extension can reach the local widget. [Privacy policy](https://github.com/JaivalJ/Halo/blob/main/PRIVACY.md)

## Advanced

### Developer API tracking

In **Set up**, choose the API tracker you want. You can also browse API trackers in **Apps**. Follow the key link and enter your provider key. You can also supply an existing key through a Windows environment variable.

Developer accounts have their own billing or credits. ChatGPT / Codex, Claude, Grok, DeepSeek, and Runway link to separate developer trackers in **Set up** so you can display both readings. Halo sends the key only to the provider’s read-only usage endpoint and makes no inference requests.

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

Every listed or custom app can use a local JSON reading. In **Set up**, pick the app and import your file. For ongoing updates, have a script or exporter write to the file path shown in Halo and use that file as the app’s usage source. **Refresh now** in the widget’s right-click menu rereads the file.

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

In **Apps**, add a custom app for a website shortcut. A custom app can read a usage file named after its generated ID. Previously configured custom apps from `providers.json` carry over.

Some developer platforms, including the Perplexity API and Gemini API, only show usage in their own dashboards, and Halo has no built-in connection for them. You can still display their exported readings with a local usage file.

### Automatic readings and click actions

In **Apps**, you can let Halo select the source for an app’s usage, choose a specific source where available, follow a local usage file, or use the tile as a shortcut. Browser, desktop, and terminal versions of an app can share an account allowance. Halo shows the limits the provider reports.

- Claude uses the existing Claude Code sign-in first, then falls back to Chrome. If Anthropic rate limits Claude Code usage requests, Halo waits and honors any longer retry delay from Anthropic. Chrome sync needs an account response that lists exactly one Claude organization.
- ChatGPT / Codex shows the usage windows OpenAI reports. By default, Halo uses the sign-in saved by Codex desktop or CLI first, then falls back to Chrome. If you had separate ChatGPT and Codex tiles, Halo keeps the Codex tile’s order and settings.
- Gemini shows the five-hour and weekly meters Google reports for your plan. [Gemini Apps Help](https://support.google.com/gemini/answer/16275805)
- Muse sends usage and reply status from its Windows app or the Chrome extension. **Automatic** prefers a current reading from the connected Windows app and falls back to Chrome. Click the Muse icon to open the Store app when installed or the website otherwise.
- **Read usage from the Muse app** opens a local WebView2 debug port. While it?s on, other programs on this PC can control the Muse window. Turn the setting off and restart Muse to close the port. If the first reading is pending, open Muse Settings once to load usage.
- Cursor shows included usage and any separate model pools returned by your signed-in dashboard.
- Perplexity and Mistral Le Chat show the remaining counts the provider returns for each feature. You can read Perplexity usage while you work in the desktop app, Comet, or the browser.
- Kimi reads membership credit usage from the signed-in subscription page. Keep the meter visible while it syncs. Refresh the page for a new sample if the displayed reading stays the same. [Kimi subscription page](https://www.kimi.com/membership/subscription?tab=quota), [Kimi membership help](https://www.kimi.com/en/help/membership/membership-account-query)
- Grok reads free-tier limits. For plans without those fields, use a shortcut or a local usage file.

You can also choose what opens when you click a tile. By default, Claude Code and Codex can return to an available finished terminal session. Otherwise, Halo tries the supported Windows app and falls back to the website. ChatGPT / Codex lets you choose the desktop app, ChatGPT on the web, Codex on the web, or the Codex CLI. For Perplexity, choose the Microsoft Store desktop app, Comet, or the website. Its automatic order is the desktop app, Comet, then the website.

### Widget settings

- **Widget** shows a preview and lets you reorder apps, change the layout and hover card, and choose a pill colour from the presets or the colour picker. Halo adjusts text and white-only logos to suit the background.
- Under **Usage shown on the pill**, choose **Show** to select the windows you want to see together. The choices include 5-hour, Weekly, and any other limits your visible apps report. **Closest to its limit** adds the meter with the highest percentage used. An app without a selected window shows its first available reading. Clear every checkbox for an icons-only pill. Hover to see all readings.
- Under **Alerts**, choose **Show** to tick 80%, 90%, or add custom thresholds from 1% to 99%. Clear every checkbox to turn alerts off. Halo alerts once per selected threshold during each limit’s reset window. When one reading crosses several thresholds, the notification names the highest.
- **Apps** lets you find apps, see how Halo can read them, switch them on, and change their accent colors. Newly enabled apps appear at the end of the widget.

## Build from source

Build with stable Rust on Windows using `cargo build --release --locked`. Set `CARGO_TARGET_DIR` before building to keep build files out of a synced checkout. `tools/package.ps1` builds the portable ZIP with Halo and the Chrome extension. On x64 GNU it also includes the matching `WebView2Loader.dll`. MSVC links the loader into Halo.

Run `cargo test --locked` and the Node fixtures in `tests` to check settings, layouts, and browser-to-app data. After changing a logo PNG, run `python tools/make-brand-pixels.py` with Pillow installed. It derives the widget and Settings atlases from the provider artwork in `assets/brands` and the Muse icon, with ink variants for white-only artwork.

Halo runs WebView2 sign-in and usage checks in separate worker processes. Browser launches, API requests, and the temporary settings server also run separately from the desktop widget. Chrome updates refresh local readings without repeating API requests.

Browser adapter protocol references include the Cursor usage response and notes on provider usage endpoints. [Cursor current-period response](https://github.com/stablyai/orca/issues/31803), [Provider usage endpoint notes](https://github.com/finch-technology-enterprise/ai-usage-monitor-chrome#how-it-works)

## Code signing policy

Free code signing provided by SignPath.io, certificate by SignPath Foundation. (Our application is pending. Until it's approved, releases are unsigned; check the SHA-256 checksum listed on each release.)

- Committers and reviewers: JaivalJ
- Approvers: JaivalJ

[Privacy policy](https://github.com/JaivalJ/Halo/blob/main/PRIVACY.md)

## License and credits

Halo is available under the [MIT license](LICENSE). Provider logos identify their services and belong to their owners. Most logos come from [Lobe Icons](https://github.com/lobehub/lobe-icons). Muse uses an icon from [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Muse_icon.svg). Bolt, Context7, Cursor, Elicit, Kimi Code, NotebookLM, OpenRouter, Vercel, You.com, and Z.ai use their published site icons. The [LobeHub MIT notice](assets/brands/LICENSE-LobeHub.txt) accompanies the Windows ZIP.
