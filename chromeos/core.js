// Catalog, formatting and limit maths shared by every Ringlet page and the service worker.
(() => {
  const web = (id, name, color, site, open, extra = {}) => ({
    id, name, color, open, kind: "web", icon: id, base: site[0], origins: site.map(s => s + "/*"), ...extra,
  });
  const api = (id, name, color, icon, host, open, hint) => ({
    id, name, color, icon, open, hint, kind: "api", base: host, origins: [host + "/*"],
  });

  const CATALOG = [
    web("claude", "Claude", "#d97757", ["https://claude.ai"], "https://claude.ai/settings/usage"),
    web("chatgpt", "ChatGPT / Codex", "#8f78f5", ["https://chatgpt.com"], "https://chatgpt.com/codex/settings/usage"),
    web("gemini", "Gemini", "#5a8bf5", ["https://gemini.google.com"], "https://gemini.google.com/usage"),
    web("perplexity", "Perplexity", "#2fa9bf", ["https://www.perplexity.ai", "https://perplexity.ai"], "https://www.perplexity.ai/"),
    web("cursor", "Cursor", "#8b95aa", ["https://cursor.com", "https://www.cursor.com"], "https://cursor.com/dashboard/usage"),
    web("grok", "Grok", "#8b95aa", ["https://grok.com"], "https://grok.com/", { note: "Free-plan limits only" }),
    web("le-chat", "Mistral Le Chat", "#f08a24", ["https://chat.mistral.ai"], "https://chat.mistral.ai/"),
    web("kimi", "Kimi", "#5c8cf5", ["https://www.kimi.com"], "https://www.kimi.com/membership/subscription?tab=quota",
      { tabOnly: true, note: "Reads the subscription page while it’s open" }),
    api("openai-api", "OpenAI API", "#1fae83", "chatgpt", "https://api.openai.com",
      "https://platform.openai.com/settings/organization/admin-keys", "Organization Admin key. Shows this month’s spend."),
    api("anthropic-api", "Anthropic API", "#d97757", "claude", "https://api.anthropic.com",
      "https://platform.claude.com/settings/admin-keys", "Organization Admin key. Shows this month’s spend."),
    api("openrouter", "OpenRouter", "#7f97f2", "openrouter", "https://openrouter.ai",
      "https://openrouter.ai/settings/management-keys", "Management key. Shows your credit balance."),
    api("deepseek", "DeepSeek API", "#627dff", "deepseek", "https://api.deepseek.com",
      "https://platform.deepseek.com/api_keys", "Shows your prepaid balance."),
    api("elevenlabs", "ElevenLabs", "#8b95aa", "elevenlabs", "https://api.elevenlabs.io",
      "https://elevenlabs.io/app/settings/api-keys", "Key with User Read access. Shows credits used."),
  ];

  const DEFAULTS = { order: [], options: {}, custom: {}, alerts: [80, 90], show: "used", focus: "tightest", pill: false };
  const STALE = 24 * 3600;
  const now = () => Math.floor(Date.now() / 1000);

  function find(id, prefs) {
    const custom = prefs?.custom?.[id];
    if (custom) return { id, name: custom.name, color: custom.color, open: custom.url, kind: "shortcut", icon: null, origins: [] };
    return CATALOG.find(app => app.id === id);
  }

  function percent(limit) {
    if (Number.isFinite(limit.used)) return Math.min(100, Math.max(0, limit.used));
    if (Number.isFinite(limit.remaining) && limit.max > 0) {
      return Math.min(100, Math.max(0, (1 - limit.remaining / limit.max) * 100));
    }
    return null;
  }

  const expired = (limit, at = now()) => Boolean(limit.resets) && limit.resets <= at;

  function countdown(seconds) {
    const s = Math.max(0, seconds);
    const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60);
    if (d) return h ? `${d}d ${h}h` : `${d}d`;
    if (h) return m ? `${h}h ${m}m` : `${h}h`;
    return m ? `${m}m` : "under 1m";
  }

  function ago(at, t = now()) {
    const s = t - at;
    return s < 60 ? "just now" : s < 3600 ? `${Math.floor(s / 60)}m ago` : s < 86400 ? `${Math.floor(s / 3600)}h ago` : `${Math.floor(s / 86400)}d ago`;
  }

  function value(limit, show = "used", long = true) {
    const used = percent(limit);
    if (Number.isFinite(limit.used)) {
      const shown = show === "left" ? 100 - used : used;
      return `${Math.round(shown)}%${long ? (show === "left" ? " left" : " used") : ""}`;
    }
    if (Number.isFinite(limit.remaining)) return limit.remaining.toLocaleString() + (long ? " left" : "");
    if (Number.isFinite(limit.amount)) {
      return new Intl.NumberFormat(undefined, {
        style: "currency", currency: limit.currency, maximumFractionDigits: long || Math.abs(limit.amount) < 100 ? 2 : 0,
      }).format(limit.amount);
    }
    return "–";
  }

  // Compare use with time elapsed in the window. Needs a known window length and reset time.
  function pace(limit, sampledAt, t = now()) {
    if (!limit.window || !limit.resets || !Number.isFinite(limit.used) || expired(limit, t)) return null;
    const start = limit.resets - limit.window;
    const elapsed = sampledAt - start;
    if (elapsed <= 0 || elapsed > limit.window) return null;
    const out = { mark: Math.min(100, Math.max(0, (t - start) / limit.window * 100)), runsOut: null };
    // Very early readings swing too much to project from.
    if (elapsed >= limit.window * 0.1 && limit.used > 0 && limit.used < 100) {
      const at = start + elapsed * 100 / limit.used;
      if (at < limit.resets && at > t) out.runsOut = Math.round(at);
    }
    return out;
  }

  // The one limit a small tile shows.
  function headline(app, focus = "tightest", t = now()) {
    const live = (app.limits ?? []).filter(limit => !expired(limit, t));
    if (!live.length) return null;
    const wanted = { session: "5-hour", weekly: "Weekly" }[focus];
    const match = wanted && live.find(limit => limit.label === wanted);
    if (match) return match;
    const measured = live.filter(limit => percent(limit) !== null);
    if (measured.length) return measured.reduce((a, b) => percent(b) > percent(a) ? b : a);
    return live[0];
  }

  const level = used => used === null ? "ok" : used >= 90 ? "high" : used >= 75 ? "warn" : "ok";

  const ERRORS = {
    signed_out: name => `Sign in to ${name}`,
    open_tab: name => `Open ${name} to get a reading`,
    choose_account: () => "Choose an account in Settings",
    bad_key: () => "Check the API key in Settings",
    no_access: () => "Reconnect in Settings",
    rate_limited: () => "Rate limited, trying again later",
    offline: name => `Couldn’t reach ${name}`,
    unreadable: name => `${name} sent a reading Ringlet can’t read`,
  };
  const errorText = (error, name) => (ERRORS[error] ?? ERRORS.unreadable)(name);

  // Which alerts are due. Each threshold fires once per reset window; meters without a reset
  // time fire again after they drop back under the threshold.
  function alerts(apps, thresholds, fired, t = now()) {
    const keep = {}, due = [];
    for (const [key, entry] of Object.entries(fired)) if (entry.resets ? entry.resets > t : true) keep[key] = entry;
    for (const app of apps) {
      if (!app.at || t - app.at >= STALE) continue;
      for (const limit of app.limits ?? []) {
        const used = percent(limit);
        if (used === null || expired(limit, t)) continue;
        const crossed = [];
        for (const threshold of thresholds) {
          const key = `${app.id}|${limit.label}|${threshold}`;
          const previous = keep[key];
          // Providers can shift a reset by a few seconds between readings.
          const same = previous && Math.abs((previous.resets ?? 0) - (limit.resets ?? 0)) < 600;
          if (used < threshold) { if (previous && !limit.resets) delete keep[key]; continue; }
          if (same) continue;
          keep[key] = { resets: limit.resets ?? null };
          crossed.push(threshold);
        }
        if (crossed.length) due.push({ app, limit, threshold: Math.max(...crossed) });
      }
    }
    return { due, fired: keep };
  }

  globalThis.Ringlet = { CATALOG, DEFAULTS, STALE, now, find, percent, expired, countdown, ago, value, pace, headline, level, errorText, alerts };
})();
