// node tests/chromeos.cjs
const assert = require("node:assert/strict"), fs = require("node:fs"), path = require("node:path"), vm = require("node:vm");
const src = name => fs.readFileSync(path.join(__dirname, "../chromeos", name), "utf8");
const plain = v => JSON.parse(JSON.stringify(v));

async function read(id, routes, extra = {}) {
  const calls = [];
  const ctx = vm.createContext({ URL, AbortSignal, location: { pathname: "/" }, fetch: async (url, options) => {
    calls.push({ url: String(url), options });
    const data = routes[url.pathname];
    if (data === "offline") throw new TypeError();
    if (data === "redirect") return { type: "opaqueredirect", status: 0 };
    const status = data === undefined ? 404 : typeof data === "number" ? data : 200;
    return { status, ok: status === 200, headers: new Headers({ "retry-after": "1800" }), json: async () => data, text: async () => data };
  } });
  vm.runInContext(src("readers.js"), ctx);
  return { ...plain(await ctx.RingletReaders.run(id, { base: "https://x.test", ...extra })), calls };
}
const iso = "2026-12-13T02:22:27Z", at = Date.parse(iso) / 1000;
const org = "11111111-1111-1111-1111-111111111111", org2 = org.replace(/1/g, "2");

(async () => {
  const usage = { five_hour: { utilization: 36.4, resets_at: iso }, seven_day: { utilization: 52, resets_at: null }, seven_day_opus: null };
  let r = await read("claude", { "/api/organizations": [{ uuid: org }], [`/api/organizations/${org}/usage`]: usage });
  assert.deepEqual(r.limits, [{ label: "5-hour", used: 36.4, resets: at, window: 18000 }, { label: "Weekly", used: 52, resets: null, window: 604800 }]);
  const two = { "/api/organizations": [{ uuid: org, name: "Me" }, { uuid: org2, name: "Work" }], [`/api/organizations/${org2}/usage`]: usage };
  r = await read("claude", two);
  assert.equal(r.error, "choose_account"); assert.equal(r.accounts.length, 2);
  assert.equal((await read("claude", two, { options: { account: org2 } })).limits.length, 2);

  r = await read("chatgpt", { "/api/auth/session": { accessToken: "t", account: { id: "a" } }, "/backend-api/wham/usage": { plan_type: "plus",
    rate_limit: { primary_window: { used_percent: 78, limit_window_seconds: 18000, reset_at: at }, secondary_window: { used_percent: 130, limit_window_seconds: 604800, reset_at: at } } } });
  assert.deepEqual(r.limits.map(l => [l.label, l.used]), [["5-hour", 78], ["Weekly", 100]]); assert.equal(r.plan, "plus");
  assert.equal((await read("chatgpt", { "/api/auth/session": {} })).error, "signed_out");

  const payload = JSON.stringify([{ data: { viewer: { rpcs: { getUsageInfo: { pools: [
    { poolType: "GXU_FIVE_HOURLY", percentageUsed: 0.2, gxu: { windowRefreshesAt: iso } }, { poolType: "GXU_WEEKLY", percentageUsed: "0.43" }, { poolType: "X", percentageUsed: 1 }] } } } } }]);
  const html = [payload.slice(0, 40), payload.slice(40)].map(chunk => `<script>${JSON.stringify({ events: [{ kind: "chunk", chunk }] })}</script>`).join("<p>");
  r = await read("gemini", { "/u/2/usage": html }, { accountPath: "/u/2" });
  assert.deepEqual(r.limits.map(l => [l.label, l.used, l.resets]), [["5-hour", 20, at], ["Weekly", 43, null]]);
  assert.equal((await read("gemini", { "/usage": "redirect" })).error, "signed_out");

  const perplexity = { "/api/auth/session": { user: { id: 1 } }, "/rest/rate-limit/all": { remaining_pro: 23, remaining_research: 0, remaining_labs: -1, free_queries: { remaining_detail: { remaining: 5 } } } };
  assert.deepEqual((await read("perplexity", perplexity)).limits.map(l => l.remaining), [23, 0, 5]);
  assert.equal((await read("perplexity", { ...perplexity, "/api/auth/session": {} })).error, "signed_out");
  r = await read("cursor", { "/api/usage-summary": { membershipType: "pro", individualUsage: { plan: { totalPercentUsed: 22 } } } });
  assert.equal(r.limits[0].used, 22); assert.equal(r.plan, "pro"); assert.equal(r.calls[0].options.method, "POST");
  r = await read("grok", { "/api/auth/session": { userId: "u" }, "/rest/usage/free-usage-gates": { chat: { allowance: 5, remaining: 2 }, build: { allowance: 0, remaining: 0 } } });
  assert.deepEqual(r.limits, [{ label: "Chat", remaining: 2, max: 5, resets: null }]);
  r = await read("le-chat", { "/api/trpc/user.limits": { json: [2, 0, [[{ message_send: { remainingPoints: 5, points: 5 } }]]] } });
  assert.deepEqual(r.limits, [{ label: "Messages", remaining: 5, max: 5, resets: null }]);

  r = await read("openai-api", { "/v1/organization/costs": { has_more: false, data: [{ results: [{ amount: { currency: "usd", value: 1.002 } }] }, { results: [{ amount: { currency: "usd", value: "0.237" } }] }] } }, { key: "k" });
  assert.equal(r.limits[0].amount, 1.24); assert.equal(r.calls[0].options.credentials, "omit");
  assert.equal((await read("anthropic-api", { "/v1/organizations/analytics/cost": { has_more: false, data: [{ cost: { currency: "USD", amount: "234.6" } }] } }, { key: "k" })).limits[0].amount, 2.35);
  assert.equal((await read("openrouter", { "/api/v1/credits": { data: { total_credits: 20, total_usage: 7.5 } } }, { key: "k" })).limits[0].amount, 12.5);
  assert.equal((await read("deepseek", { "/user/balance": { balance_infos: [{ currency: "CNY", total_balance: "9.10" }] } }, { key: "k" })).limits[0].amount, 9.1);
  assert.equal((await read("elevenlabs", { "/v1/user/subscription": { character_limit: 200, character_count: 50 } }, { key: "k" })).limits[0].used, 25);

  assert.equal((await read("claude", { "/api/organizations": 403 })).error, "open_tab");
  assert.equal((await read("claude", { "/api/organizations": 403 }, { inTab: true })).error, "signed_out");
  assert.equal((await read("deepseek", { "/user/balance": 401 }, { key: "k" })).error, "bad_key");
  r = await read("claude", { "/api/organizations": 429 }); assert.equal(r.error, "rate_limited"); assert.equal(r.retry, 1800);
  assert.equal((await read("claude", { "/api/organizations": "offline" })).error, "offline");
  assert.equal((await read("claude", { "/api/organizations": "<html>" })).error, "unreadable");

  const c = vm.createContext({ Intl }); vm.runInContext(src("core.js"), c); const R = c.Ringlet;
  const t = 1_000_000;
  const session = (used, resets = t + 9000) => ({ label: "5-hour", used, resets, window: 18000 });
  assert.equal(R.pace(session(80), t, t).mark, 50);
  assert.equal(R.pace(session(80), t, t).runsOut, t + 2250);
  assert.equal(R.pace(session(50), t, t).runsOut, null);
  assert.equal(R.pace(session(5, t + 17500), t, t).runsOut, null, "too early to project");
  assert.equal(R.countdown(7980), "2h 13m"); assert.equal(R.countdown(20), "under 1m");
  const app = used => ({ id: "claude", name: "Claude", at: t, limits: [session(used)] });
  let a = R.alerts([app(95)], [80, 90], {}, t);
  assert.equal(a.due.length, 1); assert.equal(a.due[0].threshold, 90);
  assert.equal(R.alerts([app(97)], [80, 90], a.fired, t).due.length, 0, "once per window");
  assert.equal(R.alerts([{ ...app(97), at: t + 9001, limits: [session(97, t + 27000)] }], [80, 90], a.fired, t + 9001).due.length, 1, "again next window");
  assert.equal(R.alerts([{ ...app(97), at: t - 90000 }], [80], {}, t).due.length, 0, "stale");
  const credits = used => [{ id: "e", at: t, limits: [{ label: "Credits", used, resets: null }] }];
  a = R.alerts(credits(95), [90], {}, t); a = R.alerts(credits(10), [90], a.fired, t);
  assert.equal(R.alerts(credits(95), [90], a.fired, t).due.length, 1, "re-arms after a top-up");
  assert.equal(R.headline({ limits: [session(99, t - 1), { label: "Weekly", used: 5, resets: t + 5 }] }, "tightest", t).label, "Weekly");
  console.log("unit tests passed");
})().catch(e => { console.error(e); process.exit(1); });
