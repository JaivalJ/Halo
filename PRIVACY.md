# Halo privacy policy

This policy covers the Halo Windows widget and its bundled Chrome extension. Halo requires no Halo account and collects no telemetry. The developer receives no usage readings or account data.

## What Halo reads

The Chrome extension reads usage information from connected AI sites where you are signed in. It sends usage counts, percentages, plan names, reset times, and sync status only to the Halo app on your PC. For Muse it can also send reply status and a short excerpt from the start of a reply for the widget label. The extension uses Chrome’s existing sign-in with the provider and keeps cookies, tokens, and API keys in the browser. It tells the local Halo Settings page which extension version is running.

The Windows widget reads the usage sources you select. These can include local activity events, usage files you choose, or a supported provider’s API. For Claude and ChatGPT / Codex, Halo can read the existing Claude Code and file-based Codex sign-ins in place. Halo uses them only to request plan usage from Anthropic and OpenAI, respectively.

If you choose **Sign in inside Halo** for Perplexity, Grok, Mistral Le Chat, or Cursor, Microsoft Edge WebView2 stores that provider’s session and site cookies in a dedicated profile under `%LOCALAPPDATA%\Halo\WebView2\<provider>`. WebView2 sends the session cookies to the provider when it checks sign-in and reads usage. Halo keeps the resulting usage limits, any reported plan name and reset times, and sync status on your PC. Your Edge, Chrome, and other apps’ profiles are separate.

If you turn on **Read usage from the Muse app**, Halo uses Muse?s existing sign-in to read usage, reply status, and a short reply excerpt. Halo connects to the app?s WebView2 debug port at `127.0.0.1:9333`. The port allows other programs on this PC to control the Muse window. The switch adds or removes the `Muse.Root.exe` value in your Windows account?s WebView2 `AdditionalBrowserArguments` policy. Restart Muse after changing the setting.

## Network requests

Halo sends usage requests only to providers you connect. When a provider needs credentials, Halo sends them only to the provider that issued them. If you turn on update checks in the **Widget** tab, Halo checks `api.github.com` at most once a day for the latest Halo release. That check sends no usage readings or provider credentials. Update checks are off by default and you can turn them off in the same tab.

## Where Halo stores data

Halo stores preferences, cached usage readings, and local activity state under `%APPDATA%\Halo`. If you save API keys in Halo, Windows encrypts them for your Windows account. Chrome manages its own sign-in data in your browser profile.

On each start, including in portable mode, Halo registers itself as a Chrome native messaging host in your Windows account’s registry. That entry points to a local manifest that lets Chrome deliver readings from the Halo extension to `Halo.exe`.

## Stop sync or delete data

Disconnect a provider in Halo Settings to stop Halo’s usage requests. **Sign out** for an inside-Halo connection deletes that provider’s WebView2 session and its cached readings. Turn off **Read usage from the Muse app** and restart Muse to close its debug port. Do this before uninstalling if you enabled the setting. Remove the extension at `chrome://extensions` to stop all extension sync. Uninstall from Windows **Installed apps** or the **Widget** tab in Halo Settings, and choose to delete Halo’s local data to remove preferences, saved readings, saved API keys, and the WebView2 folder. Use the **Widget** tab for portable copies, then delete the extracted folder.

## Contact

Keep credentials and account data out of public reports when you ask a privacy question. [Open a Halo issue on GitHub](https://github.com/JaivalJ/Halo/issues)
