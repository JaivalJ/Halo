# Ringlet

A ChromeOS widget that shows how much of your AI plans you've used and when they reset. Based on the idea and usage readers of [Halo for Windows](https://github.com/JaivalJ/Halo) (MIT).

## Install

1. Download this repository and keep the `chromeos` folder somewhere permanent.
2. Open `chrome://extensions` and turn on **Developer mode**.
3. Choose **Load unpacked** and pick the `chromeos` folder.
4. Settings opens. Press **Connect** next to each AI you use and allow its site.

## Use

- **Toolbar icon:** a ring for the limit closest to full. Click it, or press Alt+Shift+U, for details.
- **Float, then Keep on top:** a small window above your other windows. Make it short to see only the rings.
- **Side panel:** the same details docked beside your tabs.
- **Pill on every page:** optional, in Settings. Drag it to either edge.
- The mark on each bar is where steady use would put you right now.

Readings refresh every 5 minutes, and when you visit a connected site. If an app says to open it, visit it once while signed in.

## Privacy

There is no server, account or telemetry. Requests go only to the providers you connect. Readings, settings and any API keys stay in this Chrome profile's extension storage, which Chrome does not separately encrypt.

## Limits

Most AI sites have no official usage API for this, so Ringlet reads the same data their own pages use. A site change can break a reading until `readers.js` is updated.

Provider logos belong to their owners. Most come from Lobe Icons (see `brands/LICENSE-LobeHub.txt`).
