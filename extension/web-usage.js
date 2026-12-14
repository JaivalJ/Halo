// Ask providers for usage through the tab's existing session. Forward only the displayed values.
(() => {
  const interval = 5 * 60 * 1000;
  const parsers = {
    "claude.ai": claude,
    "chatgpt.com": codex,
    "cursor.com": cursor,
    "www.cursor.com": cursor,
    "perplexity.ai": perplexity,
    "www.perplexity.ai": perplexity,
    "grok.com": grok,
    "chat.mistral.ai": mistral,
    "www.kimi.com": kimi,
  };
  const read = parsers[location.hostname];
  if (!read) return;
  let fetching = false;
  let lastAttempt = 0;
  let lastKimiReading;

  async function get(path, headers = {}, body) {
    let response;
    try {
      response = await fetch(new URL(path, location.origin), {
        credentials: "same-origin",
        redirect: "manual",
        cache: "no-store",
        signal: AbortSignal.timeout(12_000),
        headers: { accept: "application/json", ...headers },
        ...(body ? { method: "POST", body } : {}),
      });
    } catch {
      throw new SyncFailure("request_failed");
    }
    if (response.type === "opaqueredirect") throw new SyncFailure("authentication", "signed_out");
    if (!response.ok) {
      if (response.status === 401 || response.status === 403) throw new SyncFailure("authentication", "signed_out");
      throw new SyncFailure("http_status");
    }
    try {
      return await response.json();
    } catch {
      throw new SyncFailure("invalid_response");
    }
  }

  class SyncFailure extends Error {
    constructor(detail, error = "unreadable") {
      super(detail);
      this.detail = detail;
      this.error = error;
    }
  }

  function epoch(value) {
    const ms = typeof value === "string" ? Date.parse(value) : NaN;
    return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
  }

  function percentLimits(data, fields, resetFor) {
    return Object.entries(fields).flatMap(([key, label]) => {
      const used = data?.[key];
      if (typeof used !== "number" || !Number.isFinite(used) || used < 0) return [];
      return [{ label, used_percent: Math.min(100, used), resets_at: resetFor(key) }];
    });
  }

  async function claude() {
    const headers = { "anthropic-client-platform": "web_claude_ai" };
    const list = await get("/api/organizations", headers);
    const organizations = Array.isArray(list) ? list : list?.organizations;
    // An ambiguous browser session should not silently show someone else's workspace quota.
    if (!Array.isArray(organizations)) throw new SyncFailure("invalid_response");
    if (organizations.length !== 1) throw new SyncFailure("ambiguous_session");
    const id = organizations[0]?.uuid;
    if (!/^[0-9a-f-]{36}$/i.test(id ?? "")) throw new SyncFailure("invalid_response");
    const data = await get("/api/organizations/" + id + "/usage", headers);
    const fields = {
      five_hour: "Session",
      seven_day: "Weekly",
      seven_day_sonnet: "Weekly Sonnet",
      seven_day_opus: "Weekly Opus",
      seven_day_fable: "Weekly Fable",
    };
    const used = Object.fromEntries(Object.keys(fields).map(key => [key, data[key]?.utilization]));
    return { limits: percentLimits(used, fields, key => epoch(data[key]?.resets_at)) };
  }

  async function codex() {
    const session = await get("/api/auth/session");
    const token = session?.accessToken;
    if (typeof token !== "string" || !token) {
      if (session && Object.keys(session).length === 0) throw new SyncFailure("authentication", "signed_out");
      throw new SyncFailure("invalid_response");
    }
    const headers = { authorization: "Bearer " + token };
    if (typeof session.account?.id === "string") headers["ChatGPT-Account-Id"] = session.account.id;
    const data = await get("/backend-api/wham/usage", headers);
    const windows = [data.rate_limit?.primary_window, data.rate_limit?.secondary_window];
    const limits = windows.flatMap(window => {
      const used = window?.used_percent;
      if (!Number.isFinite(used) || used < 0) return [];
      const seconds = window.limit_window_seconds;
      const label = seconds === 604800 ? "Weekly" : seconds === 18000 ? "Session"
        : Number.isFinite(seconds) && seconds >= 3600 ? String(Math.round(seconds / 3600)) + "h" : "Usage window";
      return [{ label, used_percent: Math.min(100, used), resets_at: window.reset_at }];
    });
    return { plan: data.plan_type, limits };
  }

  async function cursor() {
    const fields = { totalPercentUsed: "Included usage", autoPercentUsed: "Cursor models", apiPercentUsed: "Other models" };
    try {
      const current = await get("/api/dashboard/get-current-period-usage", { "content-type": "application/json" }, "{}");
      const limits = percentLimits(current.planUsage, fields, () => epoch(current.billingCycleEnd));
      if (limits.length) return { limits };
    } catch {
      // Some plans return their meters only from the account summary.
    }
    const summary = await get("/api/usage-summary");
    return {
      plan: summary.membershipType,
      limits: percentLimits(summary.individualUsage?.plan, fields, () => epoch(summary.billingCycleEnd)),
    };
  }

  async function perplexity() {
    const data = await get("/rest/rate-limit/all");
    const fields = {
      remaining_pro: "Pro search",
      remaining_research: "Deep Research",
      remaining_labs: "Labs",
      remaining_agentic_research: "Agentic research",
    };
    const limits = Object.entries(fields).flatMap(([key, label]) => {
      const remaining = data[key];
      return Number.isSafeInteger(remaining) && remaining >= 0 ? [{ label, remaining }] : [];
    });
    const free = data.free_queries?.remaining_detail?.remaining
      ?? data.free_queries?.remaining ?? data.remaining_free;
    if (Number.isSafeInteger(free) && free >= 0) limits.push({ label: "Free queries", remaining: free });
    return { limits };
  }

  async function grok() {
    const data = await get("/rest/usage/free-usage-gates");
    const fields = { chat: "Chat", imagine: "Image and video", voice: "Voice", build: "Build" };
    const limits = Object.entries(fields).flatMap(([key, label]) => {
      const gate = data[key] ?? data[key + "_gates"];
      return Number.isSafeInteger(gate?.allowance) && gate.allowance > 0 && Number.isSafeInteger(gate.remaining) && gate.remaining >= 0
        ? [{ label, remaining: gate.remaining, max: gate.allowance }] : [];
    });
    return { limits };
  }

  async function mistral() {
    const data = await get("/api/trpc/user.limits");
    const fields = {
      message_send: "Messages",
      fast_reasoning: "Fast reasoning",
      deep_research: "Deep research",
      fast_deep_research: "Fast deep research",
      connector_tool_call: "Connector calls",
    };
    function quotaMap(node, depth) {
      if (!node || typeof node !== "object" || depth > 7) return null;
      if (Object.keys(fields).some(key => Number.isSafeInteger(node[key]?.remainingPoints))) return node;
      for (const child of Object.values(node)) {
        const match = quotaMap(child, depth + 1);
        if (match) return match;
      }
      return null;
    }
    const quotas = quotaMap(data, 0);
    const limits = Object.entries(fields).flatMap(([key, label]) => {
      const remaining = quotas?.[key]?.remainingPoints;
      const max = quotas?.[key]?.points;
      if (!Number.isSafeInteger(remaining) || remaining < 0) return [];
      return [{ label, remaining, ...(Number.isSafeInteger(max) && max > 0 ? { max } : {}) }];
    });
    return { limits };
  }

  function kimi() {
    if (location.pathname.replace(/\/$/, "") !== "/membership/subscription") return null;
    const candidates = new Map();
    let hasUsageCard = false;
    // Match the subscription meter's own label and details control in the same card.
    // A percentage elsewhere on the page can describe an individual task or an offer.
    for (const element of document.querySelectorAll("span, p, div, label")) {
      const text = element.innerText?.trim();
      if (!/^(usage|credit usage|使用量)$/i.test(text ?? "") || element.childElementCount) continue;
      let card = element.parentElement;
      for (let depth = 0; card && depth < 6; depth++, card = card.parentElement) {
        const text = card.innerText ?? "";
        if (text.length > 450) break;
        if (!/(view details|usage details|查看明细)/i.test(text)) continue;
        hasUsageCard = true;
        const percents = [...text.matchAll(/(\d+(?:[.,]\d+)?)\s*%/g)];
        if (percents.length === 1) {
          const used = Number(percents[0][1].replace(",", "."));
          if (used <= 100) {
            candidates.set(card, {
              label: "Membership credits", used_percent: used,
            });
          }
        }
        break;
      }
    }
    if (!hasUsageCard) return null;
    if (candidates.size !== 1) throw new SyncFailure("invalid_response");
    return { limits: [...candidates.values()] };
  }

  async function refresh() {
    if (fetching || document.visibilityState !== "visible" || Date.now() - lastAttempt < 60_000) return;
    fetching = true;
    lastAttempt = Date.now();
    try {
      if (!(await chrome.runtime.sendMessage({ type: "usage-enabled" }))?.ok) return;
      let usage;
      try {
        usage = await read();
        if (usage && !usage.limits.length) throw new SyncFailure("invalid_response");
      } catch (failure) {
        if (document.visibilityState === "visible") {
          lastKimiReading = undefined;
          await chrome.runtime.sendMessage({
            type: "sync-error", error: failure.error ?? "unreadable", detail: failure.detail ?? "invalid_response",
          });
        }
        return;
      }
      if (usage && document.visibilityState === "visible") {
        const reading = read === kimi ? JSON.stringify(usage) : undefined;
        if (reading !== undefined && reading === lastKimiReading) return;
        const reply = await chrome.runtime.sendMessage({ type: "web-usage", limits: usage.limits, plan: usage.plan });
        if (reply?.ok) lastKimiReading = reading;
      }
    } catch {
      // Retry when the extension is available again.
    } finally {
      fetching = false;
    }
  }

  window.addEventListener("focus", refresh);
  document.addEventListener("visibilitychange", refresh);
  if (read === kimi) {
    let renderTimer;
    const observer = new MutationObserver(() => {
      clearTimeout(renderTimer);
      renderTimer = setTimeout(refresh, Math.max(1000, 60_000 - (Date.now() - lastAttempt)));
    });
    observer.observe(document.body, { childList: true, subtree: true, characterData: true });
  }
  setInterval(refresh, interval);
  void refresh();
})();
