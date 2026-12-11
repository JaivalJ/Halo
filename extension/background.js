// Hands messages to the Halo app (registered as a Chrome native messaging host).
const webProviders = new Map([
  ["https://claude.ai", "claude"],
  ["https://chatgpt.com", "codex"],
  ["https://cursor.com", "cursor"],
  ["https://www.cursor.com", "cursor"],
  ["https://www.perplexity.ai", "perplexity"],
  ["https://perplexity.ai", "perplexity"],
  ["https://grok.com", "grok"],
  ["https://chat.mistral.ai", "le-chat"],
  ["https://www.kimi.com", "kimi"],
]);
const syncProviders = new Map([...webProviders, ["https://gemini.google.com", "gemini"], ["https://muse.ai", "muse"]]);
const syncDetails = new Set(["http_status", "invalid_response", "request_failed", "authentication", "ambiguous_session"]);

function checkHaloConnection() {
  chrome.runtime.sendNativeMessage("com.halo.muse", {
    action: "connection-check", version: chrome.runtime.getManifest().version,
  }, () => { void chrome.runtime.lastError; });
}

chrome.runtime.onInstalled?.addListener(checkHaloConnection);
chrome.runtime.onStartup?.addListener(checkHaloConnection);

// The local settings page checks the extension running in this profile.
chrome.runtime.onMessageExternal.addListener((msg, sender, respond) => {
  if (msg?.type !== "halo-settings-check" || sender.frameId !== 0 || !sender.url) return;
  const page = new URL(sender.url);
  if (page.protocol !== "http:" || page.hostname !== "127.0.0.1" || !page.port
      || page.origin !== sender.origin || !/^\/[0-9a-f]{32}\/$/.test(page.pathname)) return;
  respond({ installed: true, version: chrome.runtime.getManifest().version });
});

// Chrome wakes this worker only when a message arrives and puts it back to sleep right after.
chrome.runtime.onMessage.addListener((msg, sender, respond) => {
  if (!msg) return;
  let out = null;
  const provider = webProviders.get(sender.origin);
  const syncProvider = syncProviders.get(sender.origin);
  if (syncProvider && sender.frameId === 0 && msg.type === "sync-error"
      && ["signed_out", "unreadable"].includes(msg.error)) {
    out = { provider: syncProvider, error: msg.error, detail: syncDetails.has(msg.detail) ? msg.detail : null };
  } else if (syncProvider && sender.frameId === 0 && msg.type === "usage-enabled") {
    out = { action: "usage-enabled", provider: syncProvider };
  } else if (provider && sender.frameId === 0 && msg.type === "web-usage") {
    out = { action: "web-usage", provider, plan: msg.plan, limits: msg.limits };
  }
  if (sender.origin === "https://muse.ai" && sender.frameId === 0) {
    if (msg.type === "muse-usage" && msg.usage) {
      out = {
        plan: msg.usage.plan,
        weekly_used_percent: msg.usage.weekly_used_percent,
        weekly_resets_at: msg.usage.weekly_resets_at,
        extra_used_percent: msg.usage.extra_used_percent,
        extra_left: msg.usage.extra_left,
      };
    }
    if (msg.type === "muse-chat") out = { chat_event: msg.chat_event, label: msg.label };
  }
  if (sender.origin === "https://gemini.google.com" && sender.frameId === 0 && msg.type === "gemini-usage") {
    out = { provider: "gemini", five_hour: msg.usage?.five_hour, weekly: msg.usage?.weekly };
  }
  if (!out) return;
  chrome.runtime.sendNativeMessage("com.halo.muse", out, reply => {
    respond({ ok: !chrome.runtime.lastError && reply?.ok === true });
  });
  return true;
});
