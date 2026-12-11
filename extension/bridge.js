// Relays messages from page.js (which runs in the page) to the extension's background worker:
// plan usage numbers, and "Atlas finished a reply" / "you looked at Muse" events.
const museOrigin = "https://muse.ai";
let museDisconnected = false;

async function forwardMuseMessage(e) {
  if (museDisconnected || e.source !== window || e.origin !== museOrigin) return;
  try {
    const d = e.data;
    if (!d) return;
    let message;
    if (d.__halo === "muse") {
      message = { type: "muse-usage", usage: d.usage };
    } else if (d.__halo === "muse-sync-error") {
      message = { type: "sync-error", error: d.error, detail: d.detail };
    } else if (d.__halo === "muse-chat" && (d.chat_event === "done" || d.chat_event === "seen")) {
      message = { type: "muse-chat", chat_event: d.chat_event, label: String(d.label || "").slice(0, 200) };
    }
    if (!message) return;
    if (chrome.runtime?.id) {
      await chrome.runtime.sendMessage(message);
      return;
    }
  } catch (error) {
    if (!/extension context invalidated/i.test(error?.message ?? "")) {
      console.warn("Halo could not forward a Muse update.", error);
      return;
    }
  }

  // Reloading the extension disconnects scripts still running in old tabs.
  if (museDisconnected) return;
  museDisconnected = true;
  window.removeEventListener("message", forwardMuseMessage);
  window.postMessage({ __halo: "muse-disconnect" }, museOrigin);
}

window.addEventListener("message", forwardMuseMessage);
