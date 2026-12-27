// Reads usage from each provider. The same code runs in the service worker and, when the
// provider is open in a tab, inside that tab. Only the numbers below leave this file.
// Endpoints and response shapes follow Halo for Windows (MIT, (c) 2026 JaivalJ).
(() => {
  const HOUR = 3600, DAY = 86400;
  class Failure extends Error {
    constructor(code, extra) { super(code); this.code = code; Object.assign(this, extra); }
  }
  const num = v => {
    const n = typeof v === "string" && v.trim() ? Number(v) : v;
    return typeof n === "number" && Number.isFinite(n) ? n : null;
  };
  const count = v => Number.isSafeInteger(v) && v >= 0;
  const epoch = v => {
    const ms = typeof v === "string" ? Date.parse(v) : NaN;
    return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
  };
  const used = (label, value, resets = null, window = null) => {
    const n = num(value);
    return n === null || n < 0 ? [] : [{ label, used: Math.min(100, n), resets, window }];
  };
  const money = (label, amount, currency = "USD", kind = "balance") =>
    num(amount) === null ? [] : [{ label, amount: Math.round(num(amount) * 100) / 100, currency, kind, resets: null }];

  function client(ctx) {
    async function request(path, { headers = {}, body } = {}) {
      let response;
      try {
        response = await fetch(new URL(path, ctx.base), {
          credentials: ctx.key ? "omit" : "include", redirect: "manual", cache: "no-store",
          signal: AbortSignal.timeout(15000), headers,
          ...(body ? { method: "POST", body } : {}),
        });
      } catch {
        throw new Failure("offline");
      }
      if (response.type === "opaqueredirect" || response.status === 401) throw new Failure(ctx.key ? "bad_key" : "signed_out");
      // Outside a tab, 403 is usually a bot check rather than a sign-out, and opening the site clears both.
      if (response.status === 403) throw new Failure(ctx.key ? "bad_key" : ctx.inTab ? "signed_out" : "open_tab");
      if (response.status === 429) throw new Failure("rate_limited", { retry: num(response.headers.get("retry-after")) });
      if (!response.ok) throw new Failure(ctx.key || ctx.inTab ? "unreadable" : "open_tab");
      return response;
    }
    return {
      text: async path => (await request(path)).text(),
      json: async (path, headers = {}, body) => {
        const response = await request(path, { headers: { accept: "application/json", ...headers }, body });
        try { return await response.json(); } catch { throw new Failure("unreadable"); }
      },
    };
  }

  const readers = {
    async claude({ json }, ctx) {
      const headers = { "anthropic-client-platform": "web_claude_ai" };
      const list = await json("/api/organizations", headers);
      const orgs = (Array.isArray(list) ? list : list?.organizations ?? [])
        .filter(org => /^[0-9a-f-]{36}$/i.test(org?.uuid ?? ""));
      if (!orgs.length) throw new Failure("unreadable");
      const org = orgs.length === 1 ? orgs[0] : orgs.find(o => o.uuid === ctx.options?.account);
      // Never guess which workspace's quota to show.
      if (!org) {
        throw new Failure("choose_account", { accounts: orgs.map(o => ({ id: o.uuid, name: String(o.name ?? "Account").slice(0, 60) })) });
      }
      const data = await json(`/api/organizations/${org.uuid}/usage`, headers);
      const fields = [["five_hour", "5-hour", 5 * HOUR], ["seven_day", "Weekly", 7 * DAY], ["seven_day_opus", "Weekly Opus", 7 * DAY],
        ["seven_day_sonnet", "Weekly Sonnet", 7 * DAY], ["seven_day_fable", "Weekly Fable", 7 * DAY]];
      return { limits: fields.flatMap(([key, label, span]) => used(label, data?.[key]?.utilization, epoch(data?.[key]?.resets_at), span)) };
    },

    async chatgpt({ json }) {
      const session = await json("/api/auth/session");
      const token = session?.accessToken;
      if (typeof token !== "string" || !token) throw new Failure("signed_out");
      const headers = { authorization: "Bearer " + token };
      if (typeof session.account?.id === "string") headers["ChatGPT-Account-Id"] = session.account.id;
      const data = await json("/backend-api/wham/usage", headers);
      const windows = [data?.rate_limit?.primary_window, data?.rate_limit?.secondary_window];
      return {
        plan: data?.plan_type,
        limits: windows.flatMap(w => {
          const span = num(w?.limit_window_seconds);
          const label = span === 5 * HOUR ? "5-hour" : span === 7 * DAY ? "Weekly" : span >= DAY ? `${Math.round(span / DAY)}-day`
            : span >= HOUR ? `${Math.round(span / HOUR)}-hour` : "Usage";
          return used(label, w?.used_percent, num(w?.reset_at), span);
        }),
      };
    },

    async gemini({ text }, ctx) {
      const html = await text(`${ctx.accountPath ?? ""}/usage`);
      const chunks = [];
      for (const [, source] of html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) {
        const script = source.trim();
        if (!script.startsWith("{") || !script.includes('"chunk"')) continue;
        try {
          for (const event of JSON.parse(script).events ?? []) {
            if (event?.kind === "chunk" && typeof event.chunk === "string") chunks.push(event.chunk);
          }
        } catch { /* Not the data we want. */ }
      }
      let payload;
      try { payload = JSON.parse(chunks.join("")); } catch { throw new Failure(ctx.inTab ? "unreadable" : "open_tab"); }
      const kinds = { GXU_FIVE_HOURLY: ["5-hour", 5 * HOUR], GXU_WEEKLY: ["Weekly", 7 * DAY] };
      const limits = [];
      for (const entry of Array.isArray(payload) ? payload : []) {
        const viewer = entry?.data?.viewer;
        const info = viewer?.if_can_see_usage_limits?.rpcs?.getUsageInfo ?? viewer?.rpcs?.getUsageInfo;
        for (const pool of Array.isArray(info?.pools) ? info.pools : []) {
          const kind = kinds[pool?.poolType], fraction = num(pool?.percentageUsed);
          if (!kind || fraction === null || fraction > 1 || limits.some(l => l.label === kind[0])) continue;
          limits.push(...used(kind[0], Math.round(fraction * 1e4) / 100, epoch(pool.gxu?.windowRefreshesAt), kind[1]));
        }
      }
      return { limits };
    },

    async perplexity({ json }) {
      // Guests get a quota too, so check for an account first.
      const session = await json("/api/auth/session");
      if (!session?.user?.id && !session?.user?.email) throw new Failure("signed_out");
      const data = await json("/rest/rate-limit/all");
      const fields = { remaining_pro: "Pro searches", remaining_research: "Research", remaining_labs: "Labs", remaining_agentic_research: "Agentic research" };
      const limits = Object.entries(fields).flatMap(([key, label]) => count(data?.[key]) ? [{ label, remaining: data[key], resets: null }] : []);
      const free = data?.free_queries?.remaining_detail?.remaining ?? data?.free_queries?.remaining ?? data?.remaining_free;
      if (count(free)) limits.push({ label: "Free queries", remaining: free, resets: null });
      return { limits };
    },

    async cursor({ json }) {
      const fields = { totalPercentUsed: "Included usage", autoPercentUsed: "Cursor models", apiPercentUsed: "Other models" };
      const read = (data, end) => Object.entries(fields).flatMap(([key, label]) => used(label, data?.[key], epoch(end)));
      try {
        const data = await json("/api/dashboard/get-current-period-usage", { "content-type": "application/json" }, "{}");
        const limits = read(data?.planUsage, data?.billingCycleEnd);
        if (limits.length) return { limits };
      } catch { /* Some plans only report through the summary below. */ }
      const data = await json("/api/usage-summary");
      return { plan: data?.membershipType, limits: read(data?.individualUsage?.plan, data?.billingCycleEnd) };
    },

    async grok({ json }) {
      const session = await json("/api/auth/session");
      if (session?.status === "unauthenticated" || !(session?.userId || session?.user?.id || session?.user?.email)) throw new Failure("signed_out");
      const data = await json("/rest/usage/free-usage-gates");
      const fields = { chat: "Chat", imagine: "Image and video", voice: "Voice", build: "Build" };
      return {
        limits: Object.entries(fields).flatMap(([key, label]) => {
          const gate = data?.[key] ?? data?.[key + "_gates"];
          return count(gate?.allowance) && gate.allowance > 0 && count(gate.remaining)
            ? [{ label, remaining: gate.remaining, max: gate.allowance, resets: null }] : [];
        }),
      };
    },

    async "le-chat"({ json }) {
      const data = await json("/api/trpc/user.limits");
      const denied = node => {
        const error = node?.error?.json ?? node?.error;
        return ["UNAUTHORIZED", "FORBIDDEN"].includes(error?.data?.code) || [401, 403].includes(error?.data?.httpStatus);
      };
      if ([data].flat().some(denied)) throw new Failure("signed_out");
      const fields = { message_send: "Messages", fast_reasoning: "Fast reasoning", deep_research: "Deep research",
        fast_deep_research: "Fast deep research", connector_tool_call: "Connector calls" };
      const search = (node, depth) => {
        if (!node || typeof node !== "object" || depth > 7) return null;
        if (Object.keys(fields).some(key => count(node[key]?.remainingPoints))) return node;
        for (const child of Object.values(node)) { const hit = search(child, depth + 1); if (hit) return hit; }
        return null;
      };
      const quotas = search(data, 0);
      return {
        limits: Object.entries(fields).flatMap(([key, label]) => {
          const { remainingPoints: remaining, points: max } = quotas?.[key] ?? {};
          return count(remaining) ? [{ label, remaining, ...(max > 0 ? { max } : {}), resets: null }] : [];
        }),
      };
    },

    async kimi(_, ctx) {
      if (!ctx.inTab || location.pathname.replace(/\/$/, "") !== "/membership/subscription") throw new Failure("open_tab");
      const found = new Map();
      for (const element of document.querySelectorAll("span, p, div, label")) {
        if (element.childElementCount || !/^(usage|credit usage|使用量)$/i.test(element.innerText?.trim() ?? "")) continue;
        let card = element.parentElement;
        for (let depth = 0; card && depth < 6; depth++, card = card.parentElement) {
          const text = card.innerText ?? "";
          if (text.length > 450) break;
          if (!/(view details|usage details|查看明细)/i.test(text)) continue;
          const percents = [...text.matchAll(/(\d+(?:[.,]\d+)?)\s*%/g)];
          if (percents.length === 1) found.set(card, Number(percents[0][1].replace(",", ".")));
          break;
        }
      }
      if (found.size !== 1) throw new Failure("unreadable");
      return { limits: used("Membership credits", [...found.values()][0]) };
    },

    async "openai-api"({ json }, ctx) {
      const month = new Date(); month.setUTCDate(1); month.setUTCHours(0, 0, 0, 0);
      const data = await json(`/v1/organization/costs?start_time=${month / 1000}&limit=31`, { authorization: "Bearer " + ctx.key });
      if (data?.has_more !== false || !Array.isArray(data.data)) throw new Failure("unreadable");
      let total = 0;
      for (const day of data.data) for (const row of day.results ?? []) {
        if (row.amount?.currency !== "usd" || num(row.amount.value) === null) throw new Failure("unreadable");
        total += num(row.amount.value);
      }
      return { limits: money("Spent this month", total, "USD", "spend") };
    },

    async "anthropic-api"({ json }, ctx) {
      const month = new Date(); month.setUTCDate(1); month.setUTCHours(0, 0, 0, 0);
      const start = month.toISOString().replace(".000", "");
      const data = await json(`/v1/organizations/analytics/cost?starting_at=${start}`, {
        "x-api-key": ctx.key, "anthropic-version": "2026-10-21", "anthropic-beta": "analytics-usage-cost-2026-08-24",
        "anthropic-dangerous-direct-browser-access": "true",
      });
      if (data?.has_more !== false || !Array.isArray(data.data)) throw new Failure("unreadable");
      let cents = 0;
      for (const row of data.data) {
        if (row.cost?.currency !== "USD" || num(row.cost.amount) === null) throw new Failure("unreadable");
        cents += num(row.cost.amount);
      }
      return { limits: money("Spent this month", cents / 100, "USD", "spend") };
    },

    async openrouter({ json }, ctx) {
      const { data } = await json("/api/v1/credits", { authorization: "Bearer " + ctx.key });
      const bought = num(data?.total_credits), spent = num(data?.total_usage);
      return { limits: bought === null || spent === null ? [] : money("Credit balance", bought - spent) };
    },

    async deepseek({ json }, ctx) {
      const data = await json("/user/balance", { authorization: "Bearer " + ctx.key });
      return { limits: (data?.balance_infos ?? []).filter(r => ["USD", "CNY"].includes(r?.currency))
        .flatMap(r => money("Balance", r.total_balance, r.currency)) };
    },

    async elevenlabs({ json }, ctx) {
      const data = await json("/v1/user/subscription", { "xi-api-key": ctx.key });
      if (!(data?.character_limit > 0) || !count(data.character_count)) return { limits: [] };
      return { plan: data.tier, limits: used("Credits", data.character_count / data.character_limit * 100, num(data.next_character_count_reset_unix)) };
    },
  };

  async function run(id, ctx) {
    try {
      const { plan, limits } = await readers[id](client(ctx), ctx);
      if (!limits.length) throw new Failure("unreadable");
      return { limits, plan: typeof plan === "string" ? plan.replace(/_/g, " ").slice(0, 24) : null };
    } catch (error) {
      return { error: error.code ?? "unreadable", retry: error.retry ?? null, accounts: error.accounts ?? null };
    }
  }
  globalThis.RingletReaders = { run };
})();
