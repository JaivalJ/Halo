# Halo for Windows

Halo is an always-on-top widget for the AI tools you use. The pill shows the remaining allowance. Hover for individual limits and reset times, drag to move it, and right-click to customize it. **Ctrl+Alt+U** shows or hides the widget.

## Install

1. Download the Windows ZIP from [GitHub Releases](https://github.com/JaivalJ/Halo/releases/latest) and extract the entire folder.
2. Open `Halo.exe`. Use **Start with Windows** in its right-click menu if you want it to launch at login.
3. For browser tracking, open `chrome://extensions`, enable **Developer mode**, choose **Load unpacked**, and select the packaged `extension` folder. Sign in on the provider’s site in that Chrome profile. After changing the extension files, reload the extension and refresh any open provider pages.

## Choose your tools

- **Show or hide AIs** adds or removes a provider from the pill. Enabling a provider adds it at the end.
- **Layout** switches between vertical, horizontal, and compact views. The hover card can show every visible provider or just the one under the mouse. The pill can highlight the weekly limit or the lowest percentage remaining.
- **Provider settings → Usage source** chooses the local CLI account, signed-in Chrome tab, local usage file, or shortcut mode where supported. Claude and Codex use a local CLI account first in Automatic. Their browser source is available independently of which app the icon opens.
- **Provider settings → Click action** sets browser, desktop app, CLI, automatic, or no action. Available choices depend on the provider. Automatic can also jump back to a finished Claude Code or Codex session when its hook is configured.

## Automatic readings

- **Claude** and **Codex** read the existing CLI login or the browser session. Claude’s browser adapter needs a session with one organization selected by the account response. The ChatGPT shortcut is a separate tile for the chat product.
- **Gemini** shows the five-hour and weekly meters. The Usage limits page can sync its visible meters directly.
- **Muse** gets usage and reply status through the Chrome extension.
- **Cursor** reads included usage and any separate model pools the signed-in dashboard returns.
- **Perplexity** and **Mistral Le Chat** show the remaining counts returned for each feature.
- **Grok** reads the free-tier allowance fields. Plans without those fields can use the shortcut or local-file mode.

Browser adapters sync from signed-in pages using the existing session. Account quotas can be shared between a service’s browser, desktop, and terminal products. Halo doesn’t estimate unreported caps. Some adapters use internal provider endpoints, so a service update can temporarily interrupt sync.

## Use a local usage file or add your own AI

Every listed provider can use a local JSON reading. Choose **Local usage file**, then write `%APPDATA%\Halo\usage\<id>.json`. Use the provider ID from `src/providers/catalog.rs`, or one of `claude`, `codex`, `gemini`, and `muse`. **Refresh now** rereads it.

```json
{
  "plan": "Pro",
  "limits": [
    { "label": "Weekly", "used_percent": 25, "resets_at": 1797128520 },
    { "label": "Research", "remaining": 12 }
  ]
}
```

`resets_at` is optional and uses Unix seconds. Use either `used_percent` or `remaining` for each limit.

For another service, use **Settings files → Edit custom AI list**. Add an entry to `providers.json` with a lowercase ID, name, and HTTP or HTTPS link. Save, then choose **Reload preferences** and enable it under **Show or hide AIs → Custom**. Custom providers support a browser shortcut and a local usage file named after the custom ID.

## Data and build

Halo stores preferences and quota readings under `%APPDATA%\Halo`. Browser adapters send only the quota fields to the local widget. Login files and session values stay local except when Halo sends the relevant credentials to their issuing provider for the usage request. Halo has no telemetry server.

Build with stable Rust on Windows using `cargo build --release --locked`. To keep build files out of a synced checkout, set `CARGO_TARGET_DIR` before building. `tools/package.ps1` builds a portable ZIP with Halo and the companion extension. `cargo test --locked` and the Node fixtures in `tests` cover the settings, layouts, and browser-to-app data.

Protocol references for the browser adapters include the [Cursor current-period response](https://github.com/stablyai/orca/issues/31803) and [provider usage endpoint notes](https://github.com/finch-technology-enterprise/ai-usage-monitor-chrome#how-it-works). Gemini’s account windows are described in [Gemini Apps Help](https://support.google.com/gemini/answer/16275805).

Halo is available under the [MIT license](LICENSE).
