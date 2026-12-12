# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(The product is a native Windows widget; this record covers its Settings surface, a local web page served by Halo.exe at a random `127.0.0.1` address and opened in the user's browser.)

## Users

Everyday AI subscribers on Windows who pay for one or more plans (ChatGPT, Claude, Gemini, Perplexity and similar) and are not developers. They open Settings rarely: once to set Halo up, then occasionally to add an app, fix a connection, or change how the widget looks. Developers who use Claude Code, Codex or paid APIs are a secondary audience; their options exist but must not crowd the subscriber path.

## Product Purpose

Halo is a small always-on-top widget that shows how much of each AI plan's usage limits remain and when they reset, so people don't hit a limit mid-task. Settings exists to get each AI connected and to arrange the widget. Success: a first-time user connects their AIs without reading the README, and a returning user can see at a glance what is connected and fix what isn't.

## Positioning

One glanceable widget for every AI plan, reading the numbers the providers themselves report, running entirely on the user's PC with no account and no telemetry.

## Operating Context

- Settings opens from the widget's right-click menu (Settings…) or on first launch, in the default browser (Chrome when installed). The local server stops after two minutes without requests; the page shows a banner when that happens.
- Most chat apps are read through Halo's Chrome extension, loaded unpacked in Developer mode once per Chrome profile. Claude and ChatGPT/Codex can also be read through their command-line sign-ins; developer APIs through pasted keys (encrypted by Windows); anything else through a local JSON usage file or as a shortcut only.
- Users switch between Settings, chrome://extensions and provider sites during setup.

## Capabilities and Constraints

- Tabs: Widget (preview, order, layout, hover card, pill summary, always on top, start with Windows, per-app options: usage source, click action, accent colour), App library (search, enable apps, add custom app), Connect apps (first-run welcome, Chrome extension setup, per-app connection methods, local usage file import, check connection).
- Vanilla HTML/CSS/JS with no build step and no network assets; files are embedded in Halo.exe via include_bytes. Element ids/classes used by `tests/settings.cjs` must keep working or the tests must be updated alongside.
- Terminology: "widget" (the pill and its hover card), "app" (an AI service), "Connect apps", "Shortcut only", "Chrome extension".
- Not decided: whether Settings gets a dark theme.

## Brand Commitments

Name "Halo". No visual element is fixed: the user confirmed the whole Settings look is open; content and functions carry over.

## Evidence on Hand

Provider logos in `assets/brands/` (Lobe Icons, MIT, plus published site icons). Real widget screenshot with sample data at `assets/screenshot.png`. No testimonials, user counts, or press; do not invent any.

## Product Principles

1. Plain words for subscribers first; developer detail is available but never in the way.
2. Always show state: what is connected, what is waiting, what is broken, and the one next step.
3. Local and private by default; say so where trust is asked for (extension, API keys).
4. Settings is visited rarely; every screen must make sense cold, without memory of the last visit.
