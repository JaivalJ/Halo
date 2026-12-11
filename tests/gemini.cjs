const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "..");
const source = name => fs.readFileSync(path.join(root, "extension", name), "utf8");
const origin = "https://gemini.google.com";
const reset = "2026-12-08T02:25:00Z";
const resetSeconds = Date.parse(reset) / 1000;

function usagePage(pools, { nested = true } = {}) {
  const rpcs = { getUsageInfo: { pools } };
  const viewer = nested ? { if_can_see_usage_limits: { rpcs } } : { rpcs };
  const payload = JSON.stringify([{ data: { viewer } }]);
  return [payload.slice(0, 90), payload.slice(90)]
    .map(chunk => "<script type=\"application/json\">" +
      JSON.stringify({ events: [{ kind: "chunk", chunk }] }) + "</script>")
    .join("");
}

async function runContentScript(html, {
  focused = true, responseOrigin = origin, page = "/u/2/app", rows = [], streamed = false,
} = {}) {
  const requests = [];
  const messages = [];
  const now = new Date(2026, 11, 7, 22, 30);
  class FixtureDate extends Date {
    constructor(...args) { super(...(args.length ? args : [now.getTime()])); }
  }
  vm.runInNewContext(source("gemini.js"), {
    AbortSignal,
    Date: FixtureDate,
    URL,
    URLSearchParams,
    TextDecoderStream,
    location: new URL(origin + page),
    document: {
      body: {},
      visibilityState: "visible",
      hasFocus: () => focused,
      addEventListener() {},
      querySelectorAll: selector => {
        assert.equal(selector, '[aria-label="Usage windows"] > li');
        return rows.map(innerText => ({ innerText }));
      },
    },
    MutationObserver: class { observe() {} },
    window: { addEventListener() {} },
    setInterval(_refresh, ms) { assert.equal(ms, 5 * 60 * 1000); },
    fetch: async (url, options) => {
      requests.push({ url: url.href, credentials: options.credentials });
      const response = { ok: true, url: responseOrigin + "/usage", text: async () => html };
      if (streamed) {
        response.text = () => { throw new Error("The full page should not be buffered"); };
        response.body = new ReadableStream({
          start(controller) {
            const bytes = new TextEncoder().encode(html);
            for (let i = 0; i < bytes.length; i += 9) controller.enqueue(bytes.subarray(i, i + 9));
            controller.close();
          },
        });
      }
      return response;
    },
    chrome: { runtime: { sendMessage: async message => {
      if (message.type === "usage-enabled") return { ok: true };
      messages.push(message);
      return { ok: true };
    } } },
  });
  await new Promise(resolve => setImmediate(resolve));
  return { requests, messages: JSON.parse(JSON.stringify(messages)) };
}

function loadMuseBridge(runtime) {
  let listener;
  const warnings = [];
  const pageMessages = [];
  const window = {
    addEventListener(type, handler) { assert.equal(type, "message"); listener = handler; },
    removeEventListener(type, handler) {
      assert.equal(type, "message");
      assert.equal(handler, listener);
      listener = undefined;
    },
    postMessage(message, origin) { pageMessages.push([message.__halo, origin]); },
  };
  vm.runInNewContext(source("bridge.js"), {
    window,
    chrome: { runtime },
    console: { warn: (...args) => warnings.push(args) },
  });
  return {
    get listening() { return Boolean(listener); },
    warnings,
    pageMessages,
    async emit(data, origin = "https://muse.ai") {
      await listener?.({ source: window, origin, data });
    },
  };
}

async function testMusePageDisconnect() {
  const window = new EventTarget();
  const document = new EventTarget();
  const intervals = new Map();
  const timers = new Map();
  const messages = [];
  let nextTimer = 0;
  let unsubscribed = false;
  let completeQuery;
  let mutation;
  let observerStopped = false;
  let text = "Existing reply";
  let generating = false;
  let now = 0;
  const query = {
    queryKey: ["subscription", "agreement"],
    options: { queryFn() {} },
  };
  const client = {
    getQueryCache: () => ({
      getAll: () => [query],
      subscribe: () => () => { unsubscribed = true; },
    }),
    fetchQuery: () => new Promise(resolve => { completeQuery = resolve; }),
  };
  document.getElementById = () => null;
  document.querySelectorAll = () => [{ innerText: text }];
  document.querySelector = () => generating ? {} : null;
  document.visibilityState = "hidden";
  document.hasFocus = () => document.visibilityState === "visible";
  document.body = { children: [], __reactContainer$test: { memoizedProps: { client } } };
  window.postMessage = message => messages.push(message);
  vm.runInNewContext(source("page.js"), {
    AbortController, window, document, location: new URL("https://muse.ai/?__pwa=1"),
    Date: { now: () => now },
    MutationObserver: class {
      constructor(callback) { mutation = callback; }
      observe() {}
      disconnect() { observerStopped = true; }
    },
    setInterval(callback, ms) { intervals.set(++nextTimer, { callback, ms }); return nextTimer; },
    clearInterval(timer) { intervals.delete(timer); },
    setTimeout(callback, ms) { timers.set(++nextTimer, { callback, ms }); return nextTimer; },
    clearTimeout(timer) { timers.delete(timer); },
  });
  assert.equal(intervals.size, 2);
  const runTimer = () => {
    const [id, timer] = timers.entries().next().value;
    timers.delete(id);
    now += timer.ms;
    timer.callback();
  };
  const mutate = () => mutation([{ target: { nodeType: 1, closest: () => true } }]);
  assert.equal(timers.size, 0);
  generating = true;
  text = "A new reply\n" + "details ".repeat(20_000);
  mutate();
  runTimer();
  assert.deepEqual(messages, []);
  generating = false;
  mutate();
  runTimer();
  runTimer();
  assert.equal(messages[0].chat_event, "done");
  assert.equal(messages[0].label, "A new reply");
  document.visibilityState = "visible";
  window.dispatchEvent(new Event("focus"));
  assert.equal(messages[1].chat_event, "seen");
  [...intervals.values()].find(timer => timer.ms === 3000).callback();
  const signal = new Event("message");
  Object.assign(signal, { source: window, origin: "https://muse.ai", data: { __halo: "muse-disconnect" } });
  window.dispatchEvent(signal);
  assert.equal(intervals.size, 0);
  assert.equal(timers.size, 0);
  assert.equal(observerStopped, true);
  assert.equal(unsubscribed, true);
  completeQuery({ usage: { percentUsed: 10 } });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(messages.length, 2);
}

async function main() {
  const html = usagePage([
    { poolType: "GXU_FIVE_HOURLY", percentageUsed: 0.2, gxu: { windowRefreshesAt: reset } },
    { poolType: "GXU_WEEKLY", percentageUsed: "0.43" },
    { poolType: "OTHER", percentageUsed: 0.9 },
  ]);
  const { requests, messages } = await runContentScript(html);
  assert.deepEqual(requests, [{ url: origin + "/u/2/usage", credentials: "same-origin" }]);
  const usage = {
    five_hour: { used_percent: 20, resets_at: resetSeconds },
    weekly: { used_percent: 43, resets_at: null },
  };
  assert.deepEqual(messages, [{ type: "gemini-usage", usage }]);
  const streamed = await runContentScript("<header>" + "outside script ".repeat(70) + html, { streamed: true });
  assert.deepEqual(streamed.messages, [{ type: "gemini-usage", usage }]);
  const legacy = usagePage([{ poolType: "GXU_WEEKLY", percentageUsed: 0.43 }], { nested: false });
  assert.deepEqual((await runContentScript(legacy)).messages, [{
    type: "gemini-usage", usage: { weekly: usage.weekly },
  }]);
  assert.deepEqual((await runContentScript(html, { focused: false })).requests, []);
  const signedOut = { type: "sync-error", error: "signed_out", detail: "authentication" };
  assert.deepEqual((await runContentScript(html, { responseOrigin: "https://accounts.google.com" })).messages, [signedOut]);
  assert.deepEqual((await runContentScript("<script>invalid</script>")).messages, [
    { type: "sync-error", error: "unreadable", detail: "invalid_response" },
  ]);
  const partial = await runContentScript(usagePage([
    { poolType: "GXU_FIVE_HOURLY", percentageUsed: null },
    { poolType: "GXU_WEEKLY", percentageUsed: 0 },
  ]));
  assert.deepEqual(partial.messages, [{ type: "gemini-usage", usage: {
    weekly: { used_percent: 0, resets_at: null },
  } }]);
  const visible = await runContentScript("", {
    focused: false,
    page: "/usage",
    rows: [
      "Current usage\ninfo\n0% used\nResets at 3:22 AM",
      "Weekly limit\nResets Dec 12 at 9:22 PM\n9% used",
    ],
  });
  assert.deepEqual(visible.requests, []);
  assert.deepEqual(visible.messages, [{ type: "gemini-usage", usage: {
    five_hour: { used_percent: 0, resets_at: new Date(2026, 11, 8, 3, 22).getTime() / 1000 },
    weekly: { used_percent: 9, resets_at: new Date(2026, 11, 12, 21, 22).getTime() / 1000 },
  } }]);
  const usageTab = await runContentScript(html, { page: "/u/2/usage", rows: ["Current usage\n80% used"] });
  assert.deepEqual(usageTab.requests, [{ url: origin + "/u/2/usage", credentials: "same-origin" }]);
  assert.deepEqual(usageTab.messages, [{ type: "gemini-usage", usage }]);

  let listener;
  let externalListener;
  let installed;
  let startup;
  const nativeMessages = [];
  vm.runInNewContext(source("background.js"), {
    URL,
    chrome: { runtime: {
      onMessage: { addListener: fn => { listener = fn; } },
      onMessageExternal: { addListener: fn => { externalListener = fn; } },
      onInstalled: { addListener: fn => { installed = fn; } },
      onStartup: { addListener: fn => { startup = fn; } },
      getManifest: () => JSON.parse(source("manifest.json")),
      sendNativeMessage: (host, message, callback) => {
        nativeMessages.push([host, message]);
        callback({ ok: true });
      },
    } },
  });
  installed();
  startup();
  for (const [host, message] of nativeMessages.splice(0)) {
    assert.equal(host, "com.halo.muse");
    assert.equal(message.action, "connection-check");
    assert.equal(message.version, JSON.parse(source("manifest.json")).version);
  }
  const settingsOrigin = "http://127.0.0.1:31678";
  const settingsPage = settingsOrigin + "/0123456789abcdef0123456789abcdef/";
  let presence;
  const detect = (sender, type = "halo-settings-check") => {
    externalListener({ type }, sender, response => { presence = response; });
  };
  detect({ url: settingsPage, origin: settingsOrigin, frameId: 1 });
  detect({ url: settingsOrigin + "/", origin: settingsOrigin, frameId: 0 });
  detect({ url: settingsPage, origin: "https://elsewhere.example", frameId: 0 });
  detect({ url: settingsPage, origin: settingsOrigin, frameId: 0 }, "web-usage");
  assert.equal(presence, undefined);
  detect({ url: settingsPage, origin: settingsOrigin, frameId: 0 });
  assert.equal(presence.installed, true);
  assert.equal(presence.version, JSON.parse(source("manifest.json")).version);
  listener(messages[0], { origin, frameId: 1 });
  listener(signedOut, { origin, frameId: 1 });
  listener(signedOut, { origin: "https://elsewhere.example", frameId: 0 });
  listener(messages[0], { origin: "https://muse.ai", frameId: 0 });
  assert.equal(nativeMessages.length, 0);
  let reply;
  assert.equal(listener(messages[0], { origin, frameId: 0 }, response => { reply = response; }), true);
  assert.equal(reply.ok, true);
  assert.equal(listener({ ...signedOut, provider: "muse" }, { origin, frameId: 0 }, response => { reply = response; }), true);
  assert.equal(reply.ok, true);
  assert.equal(listener({ type: "muse-usage", usage: {
    provider: "gemini", weekly_used_percent: 31, plan: "Pro",
  } }, { origin: "https://muse.ai", frameId: 0 }, response => { reply = response; }), true);
  assert.equal(reply.ok, true);
  const routed = JSON.parse(JSON.stringify(nativeMessages));
  assert.deepEqual(routed, [
    ["com.halo.muse", { provider: "gemini", ...usage }],
    ["com.halo.muse", { provider: "gemini", error: "signed_out", detail: "authentication" }],
    ["com.halo.muse", { weekly_used_percent: 31, plan: "Pro" }],
  ]);
  const [[, geminiReading], [, geminiError], [, museReading]] = routed;

  const oldMusePage = { __halo: "muse", usage: { weekly_used_percent: 31 } };
  const museMessages = [];
  const museRuntime = {
    id: "halo",
    sendMessage: async message => museMessages.push(message),
  };
  const bridge = loadMuseBridge(museRuntime);
  await bridge.emit(oldMusePage, origin);
  await bridge.emit(oldMusePage);
  await bridge.emit({ __halo: "muse-chat", chat_event: "seen" });
  assert.deepEqual(JSON.parse(JSON.stringify(museMessages)), [
    { type: "muse-usage", usage: oldMusePage.usage },
    { type: "muse-chat", chat_event: "seen", label: "" },
  ]);
  museRuntime.id = undefined;
  await bridge.emit(oldMusePage);
  assert.equal(bridge.listening, false);
  assert.deepEqual(bridge.warnings, []);
  assert.deepEqual(bridge.pageMessages, [["muse-disconnect", "https://muse.ai"]]);
  const disconnected = loadMuseBridge({
    id: "halo",
    sendMessage: async () => { throw new Error("Extension context invalidated."); },
  });
  await disconnected.emit(oldMusePage);
  assert.equal(disconnected.listening, false);
  assert.deepEqual(disconnected.warnings, []);
  assert.deepEqual(disconnected.pageMessages, [["muse-disconnect", "https://muse.ai"]]);
  const synchronous = loadMuseBridge({
    get id() { throw new Error("Extension context invalidated."); },
  });
  await synchronous.emit(oldMusePage);
  assert.equal(synchronous.listening, false);
  assert.deepEqual(synchronous.warnings, []);
  assert.deepEqual(synchronous.pageMessages, [["muse-disconnect", "https://muse.ai"]]);
  await testMusePageDisconnect();

  const testRoot = fs.realpathSync(os.tmpdir());
  const appdata = fs.mkdtempSync(path.join(testRoot, "halo-gemini-test-"));
  assert.equal(path.dirname(fs.realpathSync(appdata)), testRoot);
  try {
    const exe = process.argv[2] ?? path.join(root, "target", "release", "halo.exe");
    const send = payload => {
      const body = Buffer.from(JSON.stringify(payload));
      const header = Buffer.alloc(4);
      header.writeUInt32LE(body.length);
      const result = spawnSync(exe, ["chrome-extension://iniinbobdkokjobaopkenhoedkmcbicb/"], {
        input: Buffer.concat([header, body]),
        env: { ...process.env, APPDATA: appdata, HALO_NO_INSTALL_PROMPT: "1" },
        timeout: 5000,
      });
      assert.ifError(result.error);
      assert.equal(result.status, 0, result.stderr.toString());
      assert.equal(result.stdout.readUInt32LE(), result.stdout.length - 4);
      return JSON.parse(result.stdout.subarray(4)).ok;
    };
    const geminiFile = path.join(appdata, "Halo", "gemini.json");
    const readJson = file => JSON.parse(fs.readFileSync(file, "utf8"));
    assert.equal(send(geminiReading), true);
    const first = readJson(geminiFile);
    assert.deepEqual(first.five_hour, usage.five_hour);
    assert.deepEqual(first.weekly, usage.weekly);
    assert.equal(typeof first.updated_at, "number");
    assert.equal(send({ provider: "gemini", weekly: { used_percent: 101 } }), false);
    assert.deepEqual(readJson(geminiFile), first);
    assert.equal(send(geminiError), true);
    assert.equal(readJson(geminiFile).sync_error.error, "signed_out");
    assert.equal(send({ provider: "gemini", weekly: { used_percent: 0 }, extra: "discarded" }), true);
    const second = readJson(geminiFile);
    assert.deepEqual(second.weekly, { used_percent: 0, resets_at: null });
    assert.deepEqual(Object.keys(second).sort(), ["updated_at", "weekly"]);
    // Muse is no longer on a fresh widget; opt in before routing its reading.
    fs.writeFileSync(path.join(appdata, "Halo", "preferences.json"),
      JSON.stringify({ visible: ["codex", "claude", "gemini", "muse"] }));
    assert.equal(send(museReading), true);
    assert.equal(readJson(path.join(appdata, "Halo", "muse.json")).weekly_used_percent, 31);
    assert.deepEqual(readJson(geminiFile), second);
  } finally {
    fs.rmSync(appdata, { recursive: true, force: true });
  }
  console.log("Gemini usage parsing, Chrome routing, native cache, and Muse reload cleanup passed.");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
