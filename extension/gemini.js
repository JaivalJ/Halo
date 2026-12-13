// Read the meters on Gemini's Usage page and check its usage data from an active chat.
(() => {
  const windows = new Map([["GXU_FIVE_HOURLY", "five_hour"], ["GXU_WEEKLY", "weekly"]]);
  const visibleWindows = new Map([["Current usage", "five_hour"], ["Weekly limit", "weekly"]]);
  const refreshMs = 5 * 60 * 1000;
  const isUsagePage = () => /^(?:\/u\/\d+)?\/usage\/?$/.test(location.pathname);
  let lastAttempt;
  let pending = false;
  let lastVisibleReading;
  let visiblePending = false;
  let networkPath;

  function usagePath() {
    const account = /^\/u\/(\d+)(?:\/|$)/.exec(location.pathname)?.[1]
      ?? new URLSearchParams(location.search).get("authuser");
    return account && /^\d+$/.test(account) ? "/u/" + account + "/usage" : "/usage";
  }

  function collectChunks(html, chunks) {
    let consumed = 0;
    for (const match of html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) {
      consumed = match.index + match[0].length;
      const source = match[1];
      const script = source.trim();
      if (!script.startsWith("{") || !script.includes('"chunk"')) continue;
      let events;
      try {
        ({ events } = JSON.parse(script));
      } catch {
        continue;
      }
      if (!Array.isArray(events)) continue;
      for (const event of events) {
        if (event?.kind === "chunk" && typeof event.chunk === "string") chunks.push(event.chunk);
      }
    }
    return consumed;
  }

  async function readUsage(response) {
    // Keep the ordered bootstrap chunks and discard the rest as it arrives.
    const chunks = [];
    if (response.body && typeof TextDecoderStream === "function") {
      let tail = "";
      for await (const fragment of response.body.pipeThrough(new TextDecoderStream())) {
        const html = tail + fragment;
        const rest = html.slice(collectChunks(html, chunks));
        const partialScript = rest.search(/<script\b/i);
        tail = partialScript === -1 ? rest.slice(-7) : rest.slice(partialScript);
      }
    } else {
      collectChunks(await response.text(), chunks);
    }
    if (!chunks.length) return null;

    const payload = JSON.parse(chunks.join(""));
    if (!Array.isArray(payload)) return null;
    const usage = {};
    for (const entry of payload) {
      const viewer = entry?.data?.viewer;
      const info = viewer?.if_can_see_usage_limits?.rpcs?.getUsageInfo ?? viewer?.rpcs?.getUsageInfo;
      const pools = info?.pools;
      if (!Array.isArray(pools)) continue;
      for (const pool of pools) {
        const key = windows.get(pool?.poolType);
        const value = pool?.percentageUsed;
        const fraction = typeof value === "string" && value.trim() ? Number(value) : value;
        if (!key || !Number.isFinite(fraction) || fraction < 0 || fraction > 1) continue;
        const reset = Date.parse(pool.gxu?.windowRefreshesAt);
        usage[key] = {
          used_percent: Math.round(fraction * 10000) / 100,
          resets_at: Number.isFinite(reset) ? Math.floor(reset / 1000) : null,
        };
      }
    }
    return Object.keys(usage).length ? usage : null;
  }

  function isActive() {
    return document.visibilityState === "visible" && document.hasFocus();
  }

  function visibleReset(text, now) {
    const match = /\bresets\s+(?:(today|tomorrow|[a-z]{3,9}\s+\d{1,2})\s+)?at\s+(\d{1,2}):(\d{2})\s*(am|pm)\b/i.exec(text);
    if (!match) return null;
    const [, date, hour, minute, period] = match;
    if (+hour < 1 || +hour > 12 || +minute > 59) return null;
    const reset = new Date(now);
    reset.setHours(+hour % 12 + (period.toLowerCase() === "pm" ? 12 : 0), +minute, 0, 0);

    if (date?.toLowerCase() === "tomorrow") {
      reset.setDate(reset.getDate() + 1);
    } else if (date && date.toLowerCase() !== "today") {
      const [monthName, day] = date.toLowerCase().split(/\s+/);
      const month = "jan feb mar apr may jun jul aug sep oct nov dec".split(" ").indexOf(monthName.slice(0, 3));
      if (month < 0) return null;
      reset.setMonth(month, +day);
      if (reset.getDate() !== +day) return null;
      if (now - reset > 180 * 86400_000) reset.setFullYear(reset.getFullYear() + 1);
    } else if (!date && reset < now) {
      const nextDay = new Date(reset);
      nextDay.setDate(nextDay.getDate() + 1);
      if (nextDay - now <= 6 * 3600_000) return Math.floor(nextDay.getTime() / 1000);
    }
    return Math.floor(reset.getTime() / 1000);
  }

  function readVisibleUsage() {
    const rows = document.querySelectorAll('[aria-label="Usage windows"] > li');
    const usage = {};
    const now = new Date();
    for (const row of rows) {
      const text = row.innerText.trim();
      const label = text.split("\n", 1)[0];
      const key = visibleWindows.get(label);
      const percent = /\b(\d+(?:[.,]\d+)?)\s*%\s*used\b/i.exec(text);
      if (!key || !percent) continue;
      const used = Number(percent[1].replace(",", "."));
      if (used <= 100) usage[key] = { used_percent: used, resets_at: visibleReset(text, now) };
    }
    return Object.keys(usage).length ? usage : null;
  }

  async function syncVisibleUsage() {
    const path = usagePath();
    if (pending || visiblePending || path === networkPath || document.visibilityState !== "visible" || !isUsagePage()) return;
    const usage = readVisibleUsage();
    if (!usage) return;
    const reading = JSON.stringify([path, usage]);
    if (reading === lastVisibleReading) return;
    visiblePending = true;
    try {
      const result = await chrome.runtime.sendMessage({ type: "gemini-usage", usage });
      if (result?.ok) lastVisibleReading = reading;
    } catch {
      // Retry on the next page update, focus, or interval.
    } finally {
      visiblePending = false;
    }
  }

  async function refresh() {
    if (pending || visiblePending) return;
    if (!isActive()) return syncVisibleUsage();
    const path = usagePath();
    if (lastAttempt?.path === path && Date.now() - lastAttempt.at < 60_000) return;
    pending = true;
    lastAttempt = { path, at: Date.now() };
    networkPath = undefined;
    try {
      if (!(await chrome.runtime.sendMessage({ type: "usage-enabled" }))?.ok) return;
      let usage;
      let failure;
      try {
        const response = await fetch(new URL(path, location.origin), {
          credentials: "same-origin",
          redirect: "manual",
          cache: "no-store",
          signal: AbortSignal.timeout(15_000),
        });
        const origin = response.url ? new URL(response.url).origin : null;
        if (response.type === "opaqueredirect" || response.status === 401 || response.status === 403 || origin === "https://accounts.google.com") {
          failure = { error: "signed_out", detail: "authentication" };
        } else if (!response.ok || origin !== location.origin) {
          failure = { error: "unreadable", detail: "http_status" };
        } else {
          failure = { error: "unreadable", detail: "invalid_response" };
          usage = await readUsage(response);
        }
      } catch {
        failure ??= { error: "unreadable", detail: "request_failed" };
      }
      if (!isActive() || path !== usagePath()) return;
      const fromNetwork = Boolean(usage);
      if (!usage && failure.error !== "signed_out" && isUsagePage()) {
        usage = readVisibleUsage();
        if (usage && JSON.stringify([path, usage]) === lastVisibleReading) return;
      }
      if (usage) {
        const reply = await chrome.runtime.sendMessage({ type: "gemini-usage", usage });
        if (reply?.ok) {
          if (fromNetwork) networkPath = path;
          else lastVisibleReading = JSON.stringify([path, usage]);
        }
      } else {
        lastVisibleReading = undefined;
        const reply = await chrome.runtime.sendMessage({ type: "sync-error", ...failure });
        if (reply?.ok && failure.error === "signed_out") networkPath = path;
      }
    } catch {
      // Retry when the extension is available again.
    } finally {
      pending = false;
    }
  }

  window.addEventListener("focus", refresh);
  document.addEventListener("visibilitychange", refresh);
  if (isUsagePage()) {
    const observer = new MutationObserver(syncVisibleUsage);
    observer.observe(document.body, { childList: true, subtree: true, characterData: true });
  }
  setInterval(refresh, refreshMs);
  void refresh();
})();
