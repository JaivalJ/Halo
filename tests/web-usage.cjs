const assert = require("node:assert/strict");
const { spawn, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "..");
const script = fs.readFileSync(path.join(root, "extension/web-usage.js"), "utf8");
const webviewProbe = fs.readFileSync(path.join(root, "src/webview/probe.js"), "utf8");
const perplexityFixture = require("./fixtures/perplexity.json");
const webviewFixtures = require("./fixtures/webview-usage.json");
const reset = "2026-12-13T02:22:27Z";
const resetSeconds = Date.parse(reset) / 1000;

async function runWebviewProbe(id, responses) {
  const calls = [];
  const requests = [];
  const messages = [];
  const decoder = fs.readFileSync(path.join(root, "src/webview", id + ".js"), "utf8");
  const window = { chrome: { webview: { postMessage: value => messages.push(JSON.parse(JSON.stringify(value))) } } };
  vm.runInNewContext(webviewProbe + "(" + decoder + ")", {
    AbortSignal, window,
    fetch: async (url, options) => {
      assert.equal(options.credentials, "same-origin");
      assert.equal(options.redirect, "manual");
      assert.match(url, /^\/[^/]/);
      calls.push(url);
      requests.push(options);
      const response = responses[url];
      if (typeof response === "number") return { ok: false, status: response };
      return { ok: response !== undefined, json: async () => response };
    },
  });
  await new Promise(resolve => setImmediate(resolve));
  return { calls, requests, messages };
}

async function read(host, responses, enabled = true, page = "/", elements = []) {
  const calls = [];
  const messages = [];
  vm.runInNewContext(script, {
    AbortSignal, URL, location: new URL("https://" + host + page),
    window: { addEventListener() {} },
    document: { visibilityState: "visible", addEventListener() {}, querySelectorAll: () => elements, body: {} },
    MutationObserver: class { observe() {} },
    setInterval() {},
    fetch: async (url, options) => {
      assert.equal(url.hostname, host);
      assert.equal(options.redirect, "manual");
      calls.push([url.pathname, options]);
      const data = responses[url.pathname];
      if (data === "redirect") return { ok: false, status: 0, type: "opaqueredirect" };
      if (typeof data === "number") return { ok: false, status: data };
      return { ok: data !== undefined, json: async () => data };
    },
    chrome: { runtime: { sendMessage: async message => {
      if (message.type === "usage-enabled") return { ok: enabled };
      messages.push(JSON.parse(JSON.stringify(message)));
      return { ok: true };
    } } },
  });
  await new Promise(resolve => setImmediate(resolve));
  return { calls, messages };
}

async function main() {
  const noAccess = await read("cursor.com", {}, false);
  assert.deepEqual(noAccess.calls, []);
  const cursor = await read("cursor.com", webviewFixtures.cursor.responses);
  assert.equal(cursor.calls[0][1].method, "POST");
  assert.deepEqual(cursor.messages[0].limits, [
    { label: "Included usage", used_percent: 12, resets_at: resetSeconds },
    { label: "Cursor models", used_percent: 7, resets_at: resetSeconds },
    { label: "Other models", used_percent: 0, resets_at: resetSeconds },
  ]);
  const older = await read("www.cursor.com", webviewFixtures["cursor-summary"].responses);
  assert.equal(older.calls.length, 2);
  assert.equal(older.messages[0].plan, "pro");
  const perplexity = await read("www.perplexity.ai", {
    "/rest/rate-limit/all": perplexityFixture.response,
  });
  assert.deepEqual(perplexity.messages[0].limits, perplexityFixture.limits);
  const perplexityResponses = { "/rest/rate-limit/all": perplexityFixture.response };
  const guest = await runWebviewProbe("perplexity", { ...perplexityResponses, "/api/auth/session": {} });
  assert.deepEqual(guest.calls, ["/api/auth/session"]);
  assert.deepEqual(guest.messages, [{ error: "signed_out", detail: "authentication" }]);
  const signedIn = await runWebviewProbe("perplexity", {
    ...perplexityResponses, "/api/auth/session": { user: { id: "fixture-only" } },
  });
  assert.deepEqual(signedIn.calls, ["/api/auth/session", "/rest/rate-limit/all"]);
  assert.deepEqual(signedIn.messages, [{ quota: {
    remaining_pro: 23, remaining_research: 0, remaining_labs: -1,
    remaining_agentic_research: null, remaining_free: 5,
  } }]);
  const id = "00000000-0000-0000-0000-000000000000";
  const claude = await read("claude.ai", {
    "/api/organizations": [{ uuid: id }],
    ["/api/organizations/" + id + "/usage"]: { five_hour: { utilization: 25, resets_at: reset } },
  });
  assert.deepEqual(claude.messages[0].limits, [{ label: "Session", used_percent: 25, resets_at: resetSeconds }]);
  const codex = await read("chatgpt.com", {
    "/api/auth/session": { accessToken: "fixture-only", account: { id } },
    "/backend-api/wham/usage": { rate_limit: { primary_window: {
      used_percent: 50, limit_window_seconds: 604800, reset_at: resetSeconds,
    } } },
  });
  assert.deepEqual(codex.messages[0].limits, [{ label: "Weekly", used_percent: 50, resets_at: resetSeconds }]);
  assert.equal(codex.calls[1][1].headers.authorization, "Bearer fixture-only");
  assert.equal(JSON.stringify(codex.messages).includes("fixture-only"), false);
  const signedOut = { type: "sync-error", error: "signed_out", detail: "authentication" };
  assert.deepEqual((await read("chatgpt.com", { "/api/auth/session": {} })).messages, [signedOut]);
  assert.deepEqual((await read("claude.ai", { "/api/organizations": 403 })).messages, [signedOut]);
  // A sign-in redirect (e.g. to Google) means the session ended, not that the page broke.
  assert.deepEqual((await read("claude.ai", { "/api/organizations": "redirect" })).messages, [signedOut]);
  assert.deepEqual((await read("claude.ai", { "/api/organizations": 502 })).messages, [
    { type: "sync-error", error: "unreadable", detail: "http_status" },
  ]);
  const badShape = { type: "sync-error", error: "unreadable", detail: "invalid_response" };
  assert.deepEqual((await read("grok.com", { "/rest/usage/free-usage-gates": {} })).messages, [badShape]);
  const grok = await read("grok.com", webviewFixtures.grok.responses);
  assert.deepEqual(grok.messages[0].limits, [{ label: "Chat", remaining: 2, max: 5 }]);
  const mistral = await read("chat.mistral.ai", webviewFixtures["le-chat"].responses);
  assert.deepEqual(mistral.messages[0].limits, [{ label: "Messages", remaining: 5, max: 5 }]);
  for (const [fixtureId, fixture] of Object.entries(webviewFixtures)) {
    const id = fixtureId === "cursor-summary" ? "cursor" : fixtureId;
    const reading = await read(fixture.host, fixture.responses);
    assert.deepEqual(reading.messages[0].limits, fixture.quota.limits);
    if (fixture.quota.plan) assert.equal(reading.messages[0].plan, fixture.quota.plan);
    const probe = await runWebviewProbe(id, fixture.responses);
    assert.deepEqual(probe.messages, [{ quota: fixture.quota }]);
    if (id === "cursor") {
      assert.equal(probe.requests[0].method, "POST");
      assert.equal(probe.requests[0].body, "{}");
    }
  }
  const embeddedSignedOut = [{ error: "signed_out", detail: "authentication" }];
  const grokGuest = await runWebviewProbe("grok", {
    ...webviewFixtures.grok.responses, "/api/auth/session": { status: "unauthenticated" },
  });
  assert.deepEqual(grokGuest.calls, ["/api/auth/session"]);
  assert.deepEqual(grokGuest.messages, embeddedSignedOut);
  assert.deepEqual((await runWebviewProbe("le-chat", {
    "/api/trpc/user.limits": [{ error: { json: { code: -32001, data: { code: "UNAUTHORIZED" } } } }],
  })).messages, embeddedSignedOut);
  assert.deepEqual((await runWebviewProbe("cursor", {
    "/api/dashboard/get-current-period-usage": 401, "/api/usage-summary": 403,
  })).messages, embeddedSignedOut);
  const credits = {
    innerText: "使用量",
    childElementCount: 0,
    parentElement: { innerText: "Allegro\n1.86%\n查看明细\n使用量\n更新时间：2026-04-14" },
  };
  const kimi = await read("www.kimi.com", {}, true, "/membership/subscription?tab=quota", [credits]);
  assert.deepEqual(kimi.calls, []);
  assert.deepEqual(kimi.messages[0].limits, [{ label: "Membership credits", used_percent: 1.86 }]);
  const conflicting = {
    ...credits, parentElement: { innerText: "使用量\n1.86%\n0.05%\n查看明细" },
  };
  assert.deepEqual((await read("www.kimi.com", {}, true, "/membership/subscription", [conflicting])).messages, [badShape]);
  assert.deepEqual((await read("www.kimi.com", {}, true, "/chat", [credits])).messages, []);

  const temp = fs.realpathSync(os.tmpdir());
  const appdata = fs.mkdtempSync(path.join(temp, "halo-browsers-"));
  assert.equal(path.dirname(fs.realpathSync(appdata)), temp);
  try {
    const haloDir = path.join(appdata, "Halo");
    fs.mkdirSync(haloDir);
    fs.writeFileSync(path.join(haloDir, "preferences.json"), '{"visible":["perplexity","kimi","grok"]}');
    const exe = process.argv[2] ?? path.join(root, "target", "release", "halo.exe");
    const rejected = spawnSync(exe, ["--http-get"], {
      input: JSON.stringify({ host: "example.org", path: "/", headers: [] }),
      timeout: 5000,
    });
    assert.ifError(rejected.error);
    assert.equal(rejected.status, 0);
    assert.deepEqual(rejected.stdout, Buffer.from([0, 0]));

    const hostArgs = ["chrome-extension://iniinbobdkokjobaopkenhoedkmcbicb/"];
    const hostEnv = { ...process.env, APPDATA: appdata, HALO_NO_INSTALL_PROMPT: "1" };
    function frame(payload) {
      const body = Buffer.from(JSON.stringify(payload));
      const header = Buffer.alloc(4);
      header.writeUInt32LE(body.length);
      return Buffer.concat([header, body]);
    }
    function decoded(output) {
      assert.equal(output.readUInt32LE(), output.length - 4);
      return JSON.parse(output.subarray(4)).ok;
    }
    function send(payload) {
      const result = spawnSync(exe, hostArgs, { input: frame(payload), env: hostEnv, timeout: 6000 });
      assert.ifError(result.error);
      assert.equal(result.status, 0, result.stderr.toString());
      return decoded(result.stdout);
    }
    function sendConcurrently(payload) {
      return new Promise((resolve, reject) => {
        const child = spawn(exe, hostArgs, { env: hostEnv, stdio: ["pipe", "pipe", "ignore"], timeout: 6000 });
        const chunks = [];
        child.on("error", reject);
        child.stdin.on("error", reject);
        child.stdout.on("data", data => chunks.push(data));
        child.on("close", code => {
          try {
            assert.equal(code, 0);
            resolve(decoded(Buffer.concat(chunks)));
          } catch (error) {
            reject(error);
          }
        });
        child.stdin.end(frame(payload));
      });
    }
    assert.equal(send({ action: "usage-enabled", provider: "perplexity" }), true);
    assert.equal(send({ action: "usage-enabled", provider: "cursor" }), false);
    assert.equal(send({ ...cursor.messages[0], action: "web-usage", provider: "cursor" }), false);
    assert.equal(send({ ...perplexity.messages[0], action: "web-usage", provider: "perplexity" }), true);
    const cached = JSON.parse(fs.readFileSync(path.join(haloDir, "web-perplexity.json"), "utf8"));
    assert.equal(cached.limits[0].remaining, 23);
    assert.equal(cached.limits[1].remaining, 0);
    assert.equal(send({ ...grok.messages[0], action: "web-usage", provider: "grok" }), true);
    const grokCache = JSON.parse(fs.readFileSync(path.join(haloDir, "web-grok.json"), "utf8"));
    assert.equal(grokCache.limits[0].max, 5);
    assert.equal(send({ provider: "cursor", error: "unreadable" }), false);
    assert.equal(send({ action: "usage-enabled", provider: "kimi" }), true);
    assert.equal(send({ ...kimi.messages[0], action: "web-usage", provider: "kimi" }), true);
    const kimiCache = JSON.parse(fs.readFileSync(path.join(haloDir, "web-kimi.json"), "utf8"));
    assert.equal(kimiCache.limits[0].used_percent, 1.86);
    const payloads = Array.from({ length: 8 }, (_, i) => ({
      action: "web-usage", provider: "perplexity", limits: [{ label: "Pro search", remaining: i }],
    }));
    const writes = await Promise.all(payloads.map(sendConcurrently));
    assert.ok(writes.every(Boolean), "Every simultaneous native sync should complete");
    const latest = JSON.parse(fs.readFileSync(path.join(haloDir, "web-perplexity.json"), "utf8"));
    assert.ok(payloads.some(payload => payload.limits[0].remaining === latest.limits[0].remaining));
    assert.ok(!fs.readdirSync(haloDir).some(file => file.endsWith(".tmp")));
  } finally {
    fs.rmSync(appdata, { force: true, recursive: true });
  }
  console.log("Browser adapters, quota validation, and provider opt-in passed.");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
