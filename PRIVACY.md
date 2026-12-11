# Halo privacy policy

This policy covers the Halo Windows widget and the Halo usage sync extension for Chrome. Halo works without a Halo account. The developer collects, sells, or shares no user data and operates no telemetry or analytics service.

## What Halo reads

The Chrome extension reads usage information from supported AI sites where you are signed in. Depending on the site, that includes usage counts, percentages, plan names, and reset times. The extension uses Chrome’s active session to request this information from the same provider. For Muse it also reads whether a reply is ready or has been seen. Halo can use a short excerpt from the beginning of a Muse reply as a label in the widget. The extension sends these fields and its connection status to the Halo app on your PC using Chrome native messaging. It also tells the local Halo Settings page whether the extension is installed and which version it is running.

The Windows widget reads the usage sources you select. These can include desktop or command-line sign-ins, local activity events, usage files you choose, or a supported provider’s API. Provider credentials stay on your PC except when Halo uses them to authenticate a request to the provider that issued them. The extension does not send cookies, tokens, or API keys to the widget.

## Where Halo stores data

Halo stores preferences, cached usage readings, and local activity state under `%APPDATA%\Halo`. If you save API keys in Halo, Windows encrypts them for your Windows account. Chrome manages its own sign-in data in your browser profile.

Disconnect a provider in Halo Settings or remove the extension from `chrome://extensions` to stop browser sync. The Windows uninstaller can also delete the Halo profile, including saved readings and API keys.

## Contact

For privacy questions or requests, open a [GitHub issue for Halo](https://github.com/JaivalJ/Halo/issues). Keep credentials and account data out of public reports.
