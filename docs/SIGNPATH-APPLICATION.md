# Halo SignPath Foundation application draft

## Project name

Halo

## Repository and license

Halo is open source under the MIT license. [GitHub repository](https://github.com/JaivalJ/Halo) · [MIT license](https://github.com/JaivalJ/Halo/blob/main/LICENSE)

## What the project does

Halo is an always-on-top Windows widget that shows how much usage remains on connected AI subscriptions and when those limits reset. People can connect a supported provider through a bundled Chrome extension, a local sign-in, a usage file, or a provider API. Halo can alert users before they reach a usage limit.

## What we want to sign

We want to Authenticode-sign `Halo.exe`, the Windows widget distributed in the release ZIP. GitHub Actions on GitHub-hosted runners builds the executable from this repository, submits it to SignPath for manual approval, and packages the signed executable with the unpacked Chrome extension after approval. The executable has product name `Halo`, and its file and product versions match the release’s Cargo version. [Windows build workflow](https://github.com/JaivalJ/Halo/blob/main/.github/workflows/portable.yml)

## Release history

Halo’s Windows downloads from v0.4.0 through v0.7.2 are already public on GitHub Releases. [Release history](https://github.com/JaivalJ/Halo/releases)

## Team and approval

I’m JaivalJ, the single maintainer and the project’s author, reviewer, and signing approver. I will use multi-factor authentication on both GitHub and SignPath and manually approve each release signing request.

## Privacy and uninstallation

Halo collects no telemetry. Halo’s background network requests go to providers the user connects, plus an optional daily check against `api.github.com` for the latest Halo release. Update checks are off by default and can be disabled in Settings. The Chrome extension delivers data to Halo locally. The installation prompt describes the changes Halo makes and links to the privacy policy. The Windows uninstaller can remove the app and its registration, with an option to delete local data. Users can remove the Chrome extension within Chrome. [Halo privacy policy](https://github.com/JaivalJ/Halo/blob/main/PRIVACY.md)
