const assert = require("node:assert/strict");
const { spawn, spawnSync } = require("node:child_process");
const { once } = require("node:events");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { createInterface } = require("node:readline");

const exe = path.resolve(process.argv[2]);
const extension = path.join(path.dirname(exe), "extension");
const chromeManifest = path.join(extension, "manifest.json");
const bundledVersion = JSON.parse(fs.readFileSync(path.join(__dirname, "../extension/manifest.json"), "utf8")).version;
const defaults = ["codex", "claude", "gemini"];
const temp = fs.realpathSync(os.tmpdir());
const appdata = fs.mkdtempSync(path.join(temp, "halo-settings-test-"));
const halo = path.join(appdata, "Halo");
const prefsFile = path.join(halo, "preferences.json");
const updateFile = path.join(halo, "update-check.json");
const codexHome = path.join(appdata, "codex");
const claudeHome = path.join(appdata, "claude");
const env = {
  ...process.env, APPDATA: appdata, LOCALAPPDATA: path.join(appdata, "local"),
  HALO_NO_INSTALL_PROMPT: "1", CODEX_HOME: codexHome,
  CLAUDE_CONFIG_DIR: claudeHome, DEEPSEEK_API_KEY: "",
};
let processHandle;
let base;
const updateRequests = [];
const release = "v0.10.1";
const unreadable = "Couldn't read Gemini's usage. The site may have changed; check for a Halo update.";
const signedOut = "Sign in to Gemini in Chrome to update.";

async function start() {
  processHandle = spawn(exe, ["--settings-host-url"], { env, windowsHide: true });
  const lines = createInterface({ input: processHandle.stdout });
  const [address] = await once(lines, "line", { signal: AbortSignal.timeout(8000) });
  lines.close();
  assert.match(address, /^http:\/\/127\.0\.0\.1:\d+\/[a-f0-9]{32}\/$/);
  base = new URL(address);
}

async function stop() {
  if (!processHandle || processHandle.exitCode !== null) return;
  const closed = once(processHandle, "exit", { signal: AbortSignal.timeout(5000) });
  processHandle.stdin.end();
  try {
    assert.deepEqual(await closed, [0, null]);
  } catch (error) {
    processHandle.kill();
    throw error;
  }
}

async function request(route, options) {
  try {
    return await fetch(new URL(route, base), { ...options, signal: AbortSignal.timeout(8000) });
  } catch (error) {
    throw new Error("Settings request failed for " + route, { cause: error });
  }
}
const get = async route => {
  const response = await request(route);
  assert.equal(response.status, 200);
  return response.json();
};
const post = (route, data, origin = base.origin) => request(route, {
  method: "POST", headers: { "Content-Type": "application/json", Origin: origin }, body: JSON.stringify(data),
});

function native(payload) {
  const resource = Buffer.from(JSON.stringify(payload));
  const header = Buffer.alloc(4);
  header.writeUInt32LE(resource.length);
  const result = spawnSync(exe, ["chrome-extension://iniinbobdkokjobaopkenhoedkmcbicb/"], {
    input: Buffer.concat([header, resource]), env, timeout: 5000, windowsHide: true,
  });
  assert.ifError(result.error);
  assert.equal(result.status, 0);
  assert.equal(result.stdout.readUInt32LE(), result.stdout.length - 4);
  return JSON.parse(result.stdout.subarray(4)).ok;
}

function connect(version = bundledVersion) {
  assert.equal(native({ action: "connection-check", version }), true);
  assert.equal(native({ provider: "gemini", five_hour: { used_percent: 32 }, weekly: { used_percent: 8 } }), true);
}

async function checkForUpdates() {
  const worker = spawn(exe, ["--check-updates"], { env, windowsHide: true, stdio: "ignore", timeout: 7000 });
  assert.deepEqual(await once(worker, "exit", { signal: AbortSignal.timeout(8000) }), [0, null]);
}

async function testServer() {
  await start();
  const fresh = await get("api/state");
  assert.equal(fresh.first_run, true);
  assert.equal(fresh.setup.extension_present, fs.existsSync(chromeManifest));
  assert.deepEqual(fresh.setup.extension_ids, ["iniinbobdkokjobaopkenhoedkmcbicb"]);
  assert.equal(path.resolve(fresh.setup.extension_folder), extension);
  assert.equal(fresh.setup.chrome_version, null);
  assert.equal(fresh.setup.bundled_extension_version, fs.existsSync(chromeManifest) ? bundledVersion : null);
  assert.equal(fresh.setup.readings.gemini.sampled_at, null);
  assert.deepEqual(fresh.setup.files, {});
  assert.deepEqual(fresh.setup.local_signins, {
    claude: { available: false, kind: "claude-code", detected_app: null },
    codex: { available: false, kind: "codex", detected_app: null },
  });
  const embeddedIds = ["cursor", "grok", "le-chat", "perplexity"];
  assert.deepEqual(Object.keys(fresh.setup.webview).sort(), embeddedIds);
  assert.deepEqual(fresh.catalog.filter(app => app.sources.includes("webview")).map(app => app.id).sort(), embeddedIds);
  for (const id of embeddedIds) {
    assert.equal(fresh.setup.webview[id].session_present, false);
    assert.equal(fresh.setup.webview[id].sampled_at, null);
    assert.deepEqual(await (await post("api/webview-signin", { id })).json(), { opened: false });
  }
  assert.equal((await post("api/webview-signin", { id: "claude" })).status, 400);
  assert.deepEqual(fresh.preferences.visible, defaults);
  assert.deepEqual(fresh.preferences.alerts, [90]);
  assert.deepEqual(fresh.preferences.pill_windows, ["weekly"]);
  assert.equal(fresh.preferences.pill_color, "#0B0B0D");
  assert.equal(fresh.preferences.check_for_updates, false);
  await checkForUpdates();
  assert.deepEqual(updateRequests, []);
  assert.equal(fs.existsSync(updateFile), false);
  assert.equal(native({ action: "usage-enabled", provider: "muse" }), false);
  assert.equal(fresh.catalog.length, 51);
  assert.equal(fresh.catalog.filter(app => app.sources.includes("api")).length, 23);
  assert.equal(fresh.catalog.find(app => app.id === "codex").related_api, "openai-api");
  assert.equal(fresh.catalog.find(app => app.id === "claude").related_api, "anthropic-api");
  assert.equal(fresh.catalog.find(app => app.id === "codex").name, "ChatGPT / Codex");
  assert.ok(!fresh.catalog.find(app => app.id === "cursor").sources.includes("local"));
  assert.ok(!fresh.catalog.some(app => app.id === "chatgpt"));
  assert.equal(new Set(fresh.catalog.map(app => app.id)).size, fresh.catalog.length);
  assert.equal(typeof fresh.startup, "boolean");
  assert.equal(fs.existsSync(prefsFile), false);
  const largestLogoIndex = Math.max(...fresh.catalog.map(app => app.logo));
  assert.ok(fresh.catalog.every(app => Number.isInteger(app.logo) && app.logo >= 0));
  for (const file of ["", "settings.css", "settings.js", "halo.png", "brands.png", "brands-white.png"]) {
    const response = await request(file);
    assert.equal(response.status, 200, file);
    if (file.endsWith(".png")) assert.equal(response.headers.get("content-type"), "image/png", file);
    const body = Buffer.from(await response.arrayBuffer());
    if (file === "") {
      const html = body.toString();
      assert.match(html, /id="first-run-welcome"[\s\S]*Halo is a small widget/);
      assert.match(html, /id="itinerary"[\s\S]*id="setup-chrome"[\s\S]*id="setup-app"/);
      assert.doesNotMatch(html, /welcome-updates/);
    }
    if (file === "" || file === "settings.js") assert.doesNotMatch(body.toString(), /Usage setup/i);
    if (file === "brands.png") {
      assert.equal(body.readUInt32BE(16), (largestLogoIndex + 1) * 32);
      assert.equal(body.readUInt32BE(20), 32);
    }
    if (file === "brands-white.png") {
      assert.equal(body.readUInt32BE(16), 8 * 32);
      assert.equal(body.readUInt32BE(20), 32);
    }
  }
  assert.equal((await request("api/ping")).status, 204);
  assert.equal((await request("/api/state")).status, 404);
  assert.equal((await post("api/startup", { enabled: "yes" })).status, 400);
  assert.equal((await post("api/uninstall", {})).status, 409);
  assert.equal((await post("api/preferences", fresh, "https://example.org")).status, 403);
  const unsupported = { id: "midjourney", method: "browser", revision: fresh.revision };
  assert.equal((await post("api/connect", unsupported, "https://example.org")).status, 403);
  assert.equal((await post("api/connect", unsupported)).status, 400);
  assert.equal(fs.existsSync(prefsFile), false);
  assert.equal(native({ action: "connection-check", version: "not a version" }), false);
  connect("0.5.1");
  const connection = await get("api/setup");
  assert.equal(connection.chrome_version, "0.5.1");
  assert.equal(connection.bundled_extension_version, fresh.setup.bundled_extension_version);
  assert.ok(connection.checked_at > 0);
  assert.ok(connection.readings.gemini.sampled_at >= connection.checked_at);
  assert.deepEqual(Object.keys(connection.readings.gemini).sort(), ["sampled_at", "sync_error", "url"]);
  assert.deepEqual(connection.preview.browser.gemini.limits.map(limit => [limit.label, limit.amount]),
    [["5-hour", 68], ["Weekly", 92]]);
  const geminiFile = path.join(halo, "gemini.json");
  assert.equal(native({ provider: "gemini", error: "unreadable", detail: "invalid_response" }), true);
  const failed = JSON.parse(fs.readFileSync(geminiFile, "utf8"));
  assert.equal(failed.updated_at, connection.readings.gemini.sampled_at);
  assert.equal(failed.weekly.used_percent, 8);
  assert.equal(failed.sync_error.error, "unreadable");
  assert.equal(failed.sync_error.detail, "invalid_response");
  assert.ok(failed.sync_error.at >= failed.updated_at);
  assert.equal((await get("api/setup")).readings.gemini.sync_error, unreadable);
  assert.equal(native({ provider: "gemini", error: "signed_out", detail: "authentication" }), true);
  assert.equal((await get("api/setup")).readings.gemini.sync_error, signedOut);
  assert.equal(native({ provider: "gemini", weekly: { used_percent: 9 } }), true);
  assert.equal((await get("api/setup")).readings.gemini.sync_error, null);
  assert.equal(JSON.parse(fs.readFileSync(geminiFile, "utf8")).sync_error, undefined);

  const claudeLogin = path.join(claudeHome, ".credentials.json");
  const codexLogin = path.join(codexHome, "auth.json");
  const fakeClaudeAccess = "synthetic-claude-access";
  const fakeCodexAccess = "synthetic-codex-access";
  fs.mkdirSync(claudeHome);
  fs.mkdirSync(codexHome);
  const writeClaudeLogin = expiresAt => fs.writeFileSync(claudeLogin, JSON.stringify({
    claudeAiOauth: { accessToken: fakeClaudeAccess, expiresAt },
  }));
  writeClaudeLogin(Date.now() + 600_000);
  fs.writeFileSync(codexLogin, JSON.stringify({ tokens: { access_token: fakeCodexAccess } }));
  const found = await get("api/state");
  assert.deepEqual(found.setup.local_signins.claude, {
    available: true, kind: "claude-code", detected_app: "Claude Code",
  });
  const codexSignIn = found.setup.local_signins.codex;
  assert.equal(codexSignIn.available, true);
  assert.equal(codexSignIn.kind, "codex");
  assert.match(codexSignIn.detected_app, /^Codex( desktop)?$/);
  assert.ok(found.setup.cli.claude.signed_in && found.setup.cli.codex.signed_in);
  assert.equal(JSON.stringify(found).includes(fakeClaudeAccess), false);
  assert.equal(JSON.stringify(found).includes(fakeCodexAccess), false);
  writeClaudeLogin(Date.now() - 600_000);
  const rechecked = await (await post("api/check-usage", { id: "claude" })).json();
  assert.deepEqual(rechecked.local_signins.claude, fresh.setup.local_signins.claude);
  fs.unlinkSync(claudeLogin);
  fs.unlinkSync(codexLogin);

  const edited = structuredClone(fresh);
  Object.assign(edited.preferences, {
    visible: ["gemini", "workspace-qa", "muse"],
    layout: "compact", detail: "hovered", pill_windows: ["closest"], topmost: false,
    alerts: [80], check_for_updates: true,
    providers: { gemini: { click: "browser", color: "#136F63", source: "file" } },
    custom: { "workspace-qa": { name: "Workspace QA", url: "https://example.org/" } },
  });
  assert.equal((await post("api/preferences", { ...edited, preferences: { custom: {} } })).status, 400);
  const invalid = structuredClone(edited);
  invalid.preferences.custom["workspace-qa"].url = "file:///C:/example.html";
  assert.equal((await post("api/preferences", invalid)).status, 400);
  assert.equal(fs.existsSync(prefsFile), false);
  const saved = await post("api/preferences", edited);
  assert.equal(saved.status, 200);
  assert.deepEqual((await saved.json()).preferences, edited.preferences);
  assert.equal((await post("api/preferences", edited)).status, 409);
  assert.equal(native({ provider: "gemini", weekly: { used_percent: 80 } }), false);
  assert.equal(native({ action: "usage-enabled", provider: "muse" }), true);
  await Promise.all([checkForUpdates(), checkForUpdates()]);
  assert.deepEqual(updateRequests, [["GET", "/latest"]]);
  assert.ok(JSON.parse(fs.readFileSync(updateFile, "utf8")).checked_at > 0);
  assert.deepEqual((await get("api/setup")).update, {
    label: "Update available: " + release,
    url: "https://github.com/JaivalJ/Halo/releases/tag/" + release,
  });

  await stop();
  await start();
  const reread = await get("api/state");
  assert.equal(reread.first_run, false);
  assert.deepEqual(reread.preferences, edited.preferences);
  await checkForUpdates();
  assert.equal(updateRequests.length, 1);
  reread.preferences.visible = [];
  assert.equal((await post("api/preferences", reread)).status, 200);
  assert.deepEqual((await get("api/state")).preferences.visible, []);
  await stop();

  fs.writeFileSync(path.join(halo, "providers.json"), JSON.stringify(edited.preferences.custom));
  fs.writeFileSync(prefsFile, JSON.stringify({
    visible: ["workspace-qa", "claude"], layout: "horizontal", summary: "session", alerts: "80",
  }));
  await start();
  const migrated = await get("api/state");
  assert.deepEqual(migrated.preferences.visible, ["workspace-qa", "claude"]);
  assert.deepEqual(migrated.preferences.custom, edited.preferences.custom);
  assert.deepEqual(migrated.preferences.alerts, [80]);
  assert.deepEqual(migrated.preferences.pill_windows, ["session"]);
  assert.equal(migrated.preferences.pill_color, "#0B0B0D");
  assert.equal(migrated.preferences.check_for_updates, false);
  assert.equal(migrated.setup.update, null);
  assert.equal(migrated.preferences.layout, "horizontal");
  const original = JSON.stringify({ visible: ["claude", "codex", "muse", "gemini"] });
  fs.writeFileSync(prefsFile, original);
  assert.deepEqual((await get("api/state")).preferences.visible, JSON.parse(original).visible);
  assert.equal(fs.readFileSync(prefsFile, "utf8"), original);
  fs.writeFileSync(prefsFile, JSON.stringify({
    visible: ["workspace-qa", "chatgpt", "claude"],
    providers: { chatgpt: { click: "browser", source: "file", color: "#136F63" } },
  }));
  const merged = await get("api/state");
  assert.deepEqual(merged.preferences.visible, ["workspace-qa", "codex", "claude"]);
  assert.deepEqual(merged.preferences.providers.codex, { click: "chat", source: "file", color: "#136F63" });
  await stop();
  for (const file of ["preferences.json", "providers.json", "chrome-connection.json", "gemini.json"]) {
    fs.unlinkSync(path.join(halo, file));
  }
  console.log("Packaged Settings server, brand sheet, setup handshake, updates, conflicts, and migration passed.");
}

async function testInsideHalo(context) {
  const desktop = await context.newPage();
  const localSamples = {};
  await desktop.emulateMedia({ reducedMotion: "no-preference" });
  for (const endpoint of ["state", "setup", "check-usage"]) {
    await desktop.route("**/api/" + endpoint, async route => {
      const response = await route.fetch();
      const data = await response.json();
      const setup = endpoint === "state" ? data.setup : data;
      if (endpoint === "state") {
        data.first_run = true;
        data.preferences.visible = ["claude", "codex"];
        data.preferences.providers = {};
      }
      setup.local_signins.claude = { available: true, kind: "claude-code", detected_app: "Claude Code" };
      setup.local_signins.codex = { available: true, kind: "codex", detected_app: "Codex desktop" };
      setup.preview.browser.claude = { current: true, sampled_at: Math.floor(Date.now() / 1000), limits: [] };
      setup.readings.claude.sampled_at = setup.preview.browser.claude.sampled_at;
      setup.preview.local = localSamples;
      await route.fulfill({ response, json: data });
    });
  }
  await desktop.goto(base.href);
  const rail = desktop.locator("#itinerary");
  const chromeLeg = rail.getByRole("button", { name: /Chrome extension$/ });
  await chromeLeg.getByText(/Not needed/).waitFor();
  const desktopStamp = desktop.locator("#pass-stamp");
  const desktopStub = desktop.locator("#pass-status");
  const localCheck = desktop.getByRole("button", { name: "Check connection", exact: true });
  await desktopStamp.evaluate(node => {
    window.localStampLandings = [];
    node.addEventListener("animationstart", event => {
      if (event.animationName === "stamp-land") {
        const title = document.getElementById("setup-title").textContent;
        const current = document.querySelector("#itinerary [aria-current]").querySelector(".leg-name").textContent;
        window.localStampLandings.push({ title, current });
      }
    });
  });
  for (const [id, app, name, next] of [
    ["claude", "Claude", "Claude Code", "Connect ChatGPT"],
    ["codex", "ChatGPT", "Codex", "You're all set"],
  ]) {
    const row = desktop.locator('#setup-app-list [data-app="' + id + '"]');
    await desktop.getByRole("heading", { name: "Connect " + app, exact: true }).waitFor();
    await desktopStub.getByText("Found your " + name + " sign-in. Waiting for the first reading.").waitFor();
    await desktopStamp.getByText("Waiting", { exact: true }).waitFor();
    await row.locator(".stamp").getByText("Waiting", { exact: true }).waitFor();
    assert.equal(await row.locator(".app-source").textContent(), "Using " + name + " sign-in");
    assert.equal(await row.locator(".app-source").evaluate(el => getComputedStyle(el).whiteSpace), "nowrap");
    assert.equal(await desktop.locator("#open-usage-chrome").isVisible(), false);
    localSamples[id] = { sampled_at: Math.floor(Date.now() / 1000) - 180, limits: [] };
    await localCheck.click();
    await desktop.getByRole("heading", { name: next, exact: true }).waitFor();
    await row.locator(".stamp").getByText("Connected", { exact: true }).waitFor();
    assert.equal(await row.locator(".app-source").textContent(), "Updated 3 min ago");
  }
  assert.deepEqual(await desktop.evaluate(() => window.localStampLandings), [
    { title: "Claude is connected", current: "Claude" }, { title: "ChatGPT is connected", current: "ChatGPT" },
  ]);
  for (const [id, app, name] of [["claude", "Claude", "Claude Code"], ["codex", "ChatGPT", "Codex"]]) {
    await desktop.locator('#setup-app-list [data-app="' + id + '"]').click();
    await desktop.getByRole("heading", { name: app + " is connected", exact: true }).waitFor();
    await desktopStamp.getByText("Connected", { exact: true }).waitFor();
    assert.equal(await desktopStub.textContent(), "Updated 3 min ago");
    await desktop.locator("#pass-fields").getByText("Your " + name + " sign-in", { exact: true }).waitFor();
    assert.equal(await desktop.getByRole("heading", { name: "Use your " + name + " sign-in" }).isVisible(), false);
    assert.equal(await desktop.getByRole("button", { name: "Use my " + name + " sign-in" }).isVisible(), false);
    assert.equal(await localCheck.isVisible(), true);
    const viewed = rail.locator('[aria-current="step"]');
    assert.equal(await viewed.locator(".leg-name").textContent(), app);
    assert.equal(await viewed.getAttribute("data-current"), "true");
    assert.equal(await viewed.getAttribute("data-done"), "true");
  }
  await desktop.close();

  const page = await context.newPage();
  const exceptions = [];
  page.on("pageerror", error => exceptions.push(error.message));
  let ticket = 0;
  let phase = "none";
  let syncError = null;
  let checkBusy = true;
  let writes = 0;
  let concurrentTopmost;
  const id = "perplexity";
  const baseline = (await get("api/state")).preferences;
  function stubWebview(setup) {
    setup.chrome_version = null;
    setup.readings[id].sampled_at = null;
    const entry = setup.webview[id];
    entry.session_present = phase === "connected";
    entry.sampled_at = entry.session_present ? Math.floor(Date.now() / 1000) : null;
    entry.sync_error = syncError;
    if (ticket) entry.signin = { ticket: String(ticket), status: phase };
    return setup;
  }
  for (const endpoint of ["state", "setup"]) {
    await page.route("**/api/" + endpoint, async route => {
      const response = await route.fetch();
      const data = await response.json();
      const setup = endpoint === "state" ? data.setup : data;
      if (endpoint === "state") data.first_run = true;
      stubWebview(setup);
      await route.fulfill({ response, json: data });
    });
  }
  await page.route("**/api/webview-signin", async route => {
    assert.deepEqual(route.request().postDataJSON(), { id });
    phase = "pending";
    await route.fulfill({ json: { opened: true, ticket: String(++ticket) } });
  });
  await page.route("**/api/check-usage", async route => {
    assert.deepEqual(route.request().postDataJSON(), { id, source: "webview" });
    if (checkBusy) {
      await route.fulfill({ status: 409, json: { error: "Wait for the usage check, then try again." } });
      return;
    }
    await route.fulfill({ json: stubWebview(await get("api/setup")) });
  });
  await page.route("**/api/webview-signout", async route => {
    assert.equal(route.request().postDataJSON().id, id);
    phase = "signed_out";
    await route.fulfill({ json: await get("api/setup") });
  });
  await page.route("**/api/preferences", async route => {
    writes++;
    if (writes === 1) {
      const current = await get("api/state");
      concurrentTopmost = !current.preferences.topmost;
      const result = await post("api/preferences", {
        revision: current.revision, preferences: { ...current.preferences, topmost: concurrentTopmost },
      });
      assert.equal(result.status, 200);
    }
    const response = await route.fetch();
    assert.equal(response.status(), writes === 1 ? 409 : 200);
    await route.fulfill({ response });
  });

  await page.goto(base.href);
  await page.getByRole("button", { name: "Add another app" }).click();
  await page.locator("#setup-app").selectOption(id);
  const stamp = page.locator("#pass-stamp");
  const stub = page.locator("#pass-status");
  const row = page.locator('#setup-app-list [data-app="perplexity"]');
  const signIn = page.getByRole("button", { name: "Sign in inside Halo", exact: true });
  await page.getByRole("heading", { name: "Sign in inside Halo", exact: true }).waitFor();
  const google = page.getByText(/Google sign-in isn't available in this window/);
  await google.waitFor();
  assert.deepEqual(await google.evaluate(el => {
    const style = getComputedStyle(el);
    return [style.marginInlineStart, style.marginTop];
  }), ["33px", "12px"]);
  await page.getByRole("button", { name: "Use Chrome instead" }).click();
  await page.getByRole("heading", { name: "Use Chrome", exact: true }).waitFor();
  await page.getByRole("button", { name: "Sign in inside Halo instead" }).click();
  await signIn.click();
  await stamp.getByText("Waiting", { exact: true }).waitFor();
  assert.deepEqual((await get("api/state")).preferences, baseline);
  phase = "cancelled";
  await stub.getByText("Sign-in cancelled.", { exact: true }).waitFor();
  assert.deepEqual((await get("api/state")).preferences, baseline);
  assert.equal(writes, 0);

  await signIn.click();
  await stamp.getByText("Waiting", { exact: true }).waitFor();
  phase = "runtime_missing";
  await stamp.getByText("Needs attention", { exact: true }).waitFor();
  assert.match(await page.getByRole("link", { name: "Get the Microsoft Edge WebView2 Runtime" }).getAttribute("href"),
    /^https:\/\/developer\.microsoft\.com\//);
  assert.equal(writes, 0);

  await page.emulateMedia({ reducedMotion: "no-preference" });
  await stamp.evaluate(node => {
    node.addEventListener("animationstart", event => {
      if (event.animationName === "stamp-land") window.webviewStampLanded = true;
    });
  });
  await signIn.click();
  await stamp.getByText("Waiting", { exact: true }).waitFor();
  phase = "connected";
  await row.waitFor();
  await page.getByRole("heading", { name: "You're all set", exact: true }).waitFor();
  assert.equal(await page.evaluate(() => window.webviewStampLanded), true);
  await row.click();
  await stamp.getByText("Connected", { exact: true }).waitFor();
  await page.getByRole("heading", { name: "Perplexity is connected", exact: true }).waitFor();
  assert.equal(await page.locator("#setup-guidance").textContent(), "Updated just now");
  assert.equal(await page.getByText("Sign in to Perplexity in the Halo window.").isVisible(), false);
  assert.equal(await page.getByText("Halo adds the app to your widget when it reads your usage.").isVisible(), false);
  assert.equal(await signIn.isVisible(), false);
  const viewed = page.locator('#itinerary [aria-current="step"]');
  assert.equal(await viewed.locator(".leg-name").textContent(), "Perplexity");
  assert.equal(await viewed.getAttribute("data-done"), "true");
  assert.equal(await viewed.getAttribute("data-current"), "true");
  const connected = (await get("api/state")).preferences;
  assert.ok(connected.visible.includes(id));
  assert.equal(connected.providers[id].source, "automatic");
  assert.equal(connected.topmost, concurrentTopmost);
  assert.equal(writes, 2);

  const check = page.getByRole("button", { name: "Check usage", exact: true });
  await check.click();
  await page.getByText("Wait for the usage check, then try again.", { exact: true }).waitFor();
  checkBusy = false;
  await check.click();
  await page.getByText("Checking usage inside Halo…", { exact: true }).waitFor();
  syncError = "unreadable";
  await check.click();
  await stamp.getByText("Needs attention", { exact: true }).waitFor();
  await stub.getByText("Halo couldn’t read usage. Try Check usage.", { exact: true }).waitFor();
  assert.equal(await row.locator(".app-source").textContent(), "Couldn’t read usage");
  assert.equal(await check.isVisible(), true);
  syncError = "signed_out";
  await check.click();
  await stub.getByText("Sign in inside Halo again.", { exact: true }).waitFor();
  await row.locator('.stamp[data-state="attention"]').getByText("Fix", { exact: true }).waitFor();
  assert.equal(await stamp.getAttribute("data-state"), "attention");
  assert.equal(await stamp.evaluate(el => getComputedStyle(el).borderTopColor), "rgb(214, 69, 69)");
  assert.equal(await row.locator(".app-source").textContent(), "Signed out");
  assert.equal(await check.isVisible(), true);
  assert.equal(await signIn.isVisible(), true);
  syncError = null;
  await check.click();
  await stamp.getByText("Connected", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Options for Perplexity" }).click();
  await page.getByLabel("Usage source", { exact: true }).selectOption("webview");
  await page.getByRole("button", { name: "Close options" }).click();
  await page.getByRole("button", { name: "Save changes" }).click();
  await page.getByText("Saved to Halo", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await page.getByText("Signed out inside Halo.", { exact: true }).waitFor();
  await stamp.getByText("Not connected", { exact: true }).waitFor();
  assert.equal((await get("api/state")).preferences.providers[id].source, "webview");
  for (const error of ["unreadable", "signed_out"]) {
    syncError = error;
    await row.click();
    const shortStatus = error === "signed_out" ? "Signed out" : "Couldn’t read usage";
    await row.locator(".app-source").getByText(shortStatus, { exact: true }).waitFor();
    await stub.getByText(/Sign in inside Halo again\.$/).waitFor();
    assert.equal(await stamp.getAttribute("data-state"), "attention");
    assert.equal(await check.isVisible(), false);
    assert.equal(await signIn.isVisible(), true);
  }
  assert.deepEqual(exceptions, []);
  await page.close();
  console.log("Desktop and WebView2 Settings walkthroughs passed with stubbed sign-ins.");
}

async function testBrowser(modulePath) {
  const { chromium } = require(modulePath);
  await start();
  const browser = await chromium.launch({ channel: "chrome", headless: true });
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 880 }, reducedMotion: "reduce" });
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    const page = await context.newPage();
    const exceptions = [];
    page.on("pageerror", error => exceptions.push(error.message));
    await page.goto(base.href);
    const heading = title => page.getByRole("heading", { name: title, exact: true });
    const click = name => page.getByRole("button", { name, exact: true }).click();
    const nav = name => page.getByRole("navigation").getByRole("button", { name, exact: true }).click();
    const option = name => click("Options for " + name);
    const toggle = name => page.getByRole("switch", { name: "Show " + name + " on the widget", exact: true });
    const save = async () => {
      await click("Save changes");
      await page.getByText("Saved to Halo", { exact: true }).waitFor();
    };
    await heading("Add the Chrome extension").waitFor();
    const rail = page.locator("#itinerary");
    const currentLeg = rail.locator('[aria-current="step"]');
    const leg = name => rail.getByRole("button", { name: new RegExp(name + "$") });
    const pass = page.locator(".pass");
    const stamp = page.locator("#pass-stamp");
    const saveBar = page.locator("#save-controls");
    const selectGemini = async () => {
      await leg("Gemini").click();
      await heading("Connect Gemini").waitFor();
    };
    const openChrome = async () => {
      await leg("Chrome extension").click();
      await heading("Add the Chrome extension").waitFor();
    };
    assert.deepEqual(await rail.locator(".leg-name").allTextContents(),
      ["Chrome extension", "ChatGPT", "Claude", "Gemini", "Done"]);
    assert.match(await currentLeg.innerText(), /Step 1 · Now[\s\S]*Chrome extension/i);
    assert.equal(await saveBar.isVisible(), false);
    await stamp.getByText("Not connected", { exact: true }).waitFor();
    assert.deepEqual(await page.locator("#pass-fields dt").allTextContents(), ["Reads from", "Shows", "Stays on"]);
    assert.equal(await pass.evaluate(el => getComputedStyle(el).boxShadow), "none");
    const setupAppPass = id => page.locator(`#setup-app-list [data-app="${id}"]`);
    const miniStamp = (row, text) => row.locator(".stamp").getByText(text, { exact: true });
    await miniStamp(setupAppPass("codex"), "Next").waitFor();
    await miniStamp(setupAppPass("claude"), "Later").waitFor();
    await setupAppPass("claude").getByText("Step 3", { exact: true }).waitFor();
    assert.equal(await setupAppPass("claude").locator(".stamp").evaluate(el => getComputedStyle(el).whiteSpace), "nowrap");
    await pass.locator(".pass-head").getByRole("button", { name: "My apps don't use Chrome" }).click();
    await heading("Connect ChatGPT").waitFor();
    await miniStamp(setupAppPass("codex"), "Now").waitFor();
    await miniStamp(setupAppPass("claude"), "Next").waitFor();
    assert.equal(await leg("Chrome extension").getAttribute("data-done"), "false");
    assert.equal(fs.existsSync(prefsFile), false);
    await openChrome();

    const noChromePage = await context.newPage();
    await noChromePage.setViewportSize({ width: 390, height: 800 });
    let chooseChrome = false;
    for (const endpoint of ["state", "setup"]) {
      await noChromePage.route("**/api/" + endpoint, async route => {
        const response = await route.fetch();
        const data = await response.json();
        const setup = endpoint === "state" ? data.setup : data;
        if (endpoint === "state") {
          data.preferences.visible = ["codex", "deepseek-api", "midjourney"];
          data.preferences.providers = { "deepseek-api": { source: "api" }, midjourney: { source: "file" } };
          if (chooseChrome) data.preferences.providers.codex = { source: "browser" };
        }
        setup.extension_present = false;
        setup.cli.codex.signed_in = true;
        setup.local_signins.codex.available = true;
        setup.preview.local = { codex: { sampled_at: Math.floor(Date.now() / 1000), limits: [] } };
        setup.api["deepseek-api"] = true;
        setup.files.midjourney = true;
        await route.fulfill({ response, json: data });
      });
    }
    await noChromePage.goto(base.href);
    await noChromePage.getByRole("heading", { name: "You're all set", exact: true }).waitFor();
    const noChromeRail = noChromePage.locator("#itinerary");
    assert.match(await noChromeRail.getByRole("button", { name: /Chrome extension/ }).innerText(), /Not needed/i);
    assert.equal(await noChromeRail.getByRole("button", { name: /Chrome extension/ }).getAttribute("data-done"), "true");
    assert.equal(await noChromeRail.locator("[aria-current]").evaluate(el => {
      const button = el.getBoundingClientRect();
      const rail = el.parentElement.getBoundingClientRect();
      return el.parentElement.scrollLeft > 0 && button.left >= rail.left && button.right <= rail.right;
    }), true);
    assert.equal(await noChromePage.locator("#itinerary-wrap").getAttribute("data-more-left"), "true");
    assert.match(await noChromeRail.evaluate(el => getComputedStyle(el).maskImage), /linear-gradient.*48px/);
    assert.equal(await noChromePage.locator("#itinerary-wrap").getAttribute("data-more-right"), "false");
    chooseChrome = true;
    await noChromePage.reload();
    await noChromePage.getByRole("heading", { name: "Add the Chrome extension", exact: true }).waitFor();
    assert.equal(await noChromeRail.getByRole("button", { name: /Chrome extension/ }).getAttribute("data-done"), "false");
    assert.equal(await noChromePage.locator("#itinerary-wrap").getAttribute("data-more-left"), "false");
    assert.equal(await noChromePage.locator("#itinerary-wrap").getAttribute("data-more-right"), "true");
    assert.match(await noChromeRail.evaluate(el => getComputedStyle(el).maskImage), /linear-gradient.*48px/);
    await noChromePage.close();

    const missingFolderPage = await context.newPage();
    let hasFolder = false;
    const longFolder = "C:\\Program Files\\Halo\\" + "A-LONG-HALO-FOLDER-NAME-".repeat(8) + "\\extension";
    for (const endpoint of ["state", "setup"]) {
      await missingFolderPage.route("**/api/" + endpoint, async route => {
        const response = await route.fetch();
        const data = await response.json();
        const setup = endpoint === "state" ? data.setup : data;
        setup.extension_present = hasFolder;
        setup.extension_folder = longFolder;
        await route.fulfill({ response, json: data });
      });
    }
    await missingFolderPage.goto(base.href);
    await missingFolderPage.locator('#pass-stamp[data-state="attention"]').waitFor();
    await missingFolderPage.locator("#extension-missing").waitFor();
    assert.equal(await missingFolderPage.getByRole("button", { name: "Copy folder path" }).isDisabled(), true);
    const folder = missingFolderPage.getByRole("textbox", { name: "Halo extension folder" });
    for (const width of [1440, 1280, 1024, 390]) {
      await missingFolderPage.setViewportSize({ width, height: 880 });
      assert.equal(await folder.inputValue(), longFolder);
      assert.equal(await folder.evaluate(el => {
        const style = getComputedStyle(el);
        return style.whiteSpace === "pre-wrap" && style.overflowWrap === "anywhere" &&
          style.overflowX === "hidden" && style.overflowY === "hidden" && style.resize === "none" &&
          el.clientHeight > 40 && el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1;
      }), true, "Long extension path fits at " + width);
    }
    await missingFolderPage.setViewportSize({ width: 1280, height: 880 });
    hasFolder = true;
    await missingFolderPage.evaluate(version => {
      Object.defineProperty(window.chrome, "runtime", {
        configurable: true,
        value: { sendMessage: (_id, _message, receive) => receive({ installed: true, version }) },
      });
    }, bundledVersion);
    await missingFolderPage.getByRole("button", { name: "Check connection", exact: true }).click();
    await missingFolderPage.getByRole("heading", { name: "Connect ChatGPT", exact: true }).waitFor();
    assert.match(await missingFolderPage.locator("#itinerary [aria-current]").innerText(), /ChatGPT/);
    await missingFolderPage.close();
    const welcome = page.locator("#first-run-welcome");
    await welcome.getByText(/Halo is a small widget/).waitFor();
    await page.locator("#setup-title + #setup-subtitle").getByText(/Halo is a small widget/).waitFor();
    assert.equal(await page.locator("#welcome-updates").count(), 0);
    assert.equal(await page.locator("#view-setup").getByRole("checkbox").count(), 0);
    const chromeSetup = page.locator("#setup-chrome");
    await chromeSetup.waitFor();
    const addAnother = page.getByRole("button", { name: "Add another app", exact: true });
    const picker = page.locator("#setup-app");
    assert.equal(await pass.locator("#setup-app").count(), 0);
    assert.equal(await page.locator("aside #setup-app").count(), 1);
    assert.equal(await page.getByText("Connect another app", { exact: true }).count(), 0);
    assert.equal(await addAnother.getAttribute("aria-controls"), "setup-app");
    assert.equal(await addAnother.getAttribute("aria-expanded"), "false");
    assert.equal(await picker.isVisible(), false);
    await addAnother.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("combobox", { name: "Add another app", exact: true }).waitFor();
    assert.equal(await addAnother.getAttribute("aria-expanded"), "true");
    assert.equal(await picker.evaluate(el => document.activeElement === el), true);
    await addAnother.click();
    assert.equal(await picker.isVisible(), false);
    await addAnother.click();
    assert.equal(await chromeSetup.getByRole("button", { name: "Copy address" }).evaluate(el => getComputedStyle(el).backgroundColor), "rgb(255, 211, 77)");
    await page.keyboard.press("Tab");
    await leg("Claude").focus();
    assert.equal(await leg("Claude").evaluate(el => getComputedStyle(el).outlineColor), "rgb(255, 211, 77)");
    await page.keyboard.press("Enter");
    await heading("Connect Claude").waitFor();
    assert.match(await currentLeg.innerText(), /Claude/);
    await setupAppPass("gemini").click();
    await heading("Connect Gemini").waitFor();
    await page.locator("#pass-fields").getByText("5-hour and weekly limits", { exact: true }).waitFor();
    assert.equal(await picker.inputValue(), "gemini");
    assert.deepEqual(await picker.locator("optgroup").evaluateAll(groups => groups.map(group => group.label)),
      ["Chat assistants", "Coding tools", "Image, video and voice", "Developer APIs"]);
    assert.deepEqual(await picker.locator('optgroup[label="Chat assistants"] option').allTextContents(), [
      "ChatGPT / Codex", "Claude", "Gemini", "Perplexity", "Microsoft Copilot (Shortcut only)", "Grok",
      "DeepSeek (Shortcut only)", "Mistral Le Chat", "Meta AI (Shortcut only)", "Kimi",
      "Qwen (Shortcut only)", "Poe", "NotebookLM (Shortcut only)", "You.com (Shortcut only)", "Muse",
    ]);
    assert.equal(await picker.locator("option").count(), 52);
    await picker.selectOption("copilot");
    const instructions = page.locator("#app-instructions");
    await instructions.getByText("Halo can't read usage for Microsoft Copilot yet. It will show as a shortcut you can click to open Microsoft Copilot. If you can export usage, use a local usage file.", { exact: true }).waitFor();
    await instructions.getByText("Use a local usage file", { exact: true }).waitFor();
    await stamp.getByText("Shortcut only", { exact: true }).waitFor();
    await picker.selectOption("gemini");
    const warning = page.getByText("Halo extension not detected in this Chrome window.", { exact: true });
    await warning.waitFor();
    assert.deepEqual(await warning.evaluate(el => {
      const style = getComputedStyle(el);
      return [style.marginInlineStart, style.marginTop];
    }), ["33px", "12px"]);
    assert.equal(await page.getByText("Waiting for the first reading from Chrome.").count(), 0);
    assert.equal(await page.locator("#app-instructions select").count(), 0);
    assert.equal(fs.existsSync(prefsFile), false);
    await click("Copy usage page");
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "https://gemini.google.com/usage");
    const showExtension = page.getByRole("button", { name: "Show extension install steps" });
    assert.equal(await showExtension.evaluate(el => getComputedStyle(el).backgroundColor), "rgb(255, 211, 77)");
    assert.equal(await page.getByRole("button", { name: "Open Gemini in Chrome" }).getAttribute("class"), "secondary");
    await showExtension.click();
    assert.equal(await heading("Add the Chrome extension").evaluate(el => document.activeElement === el), true);
    await chromeSetup.waitFor();
    await click("Copy address");
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "chrome://extensions");
    if (fs.existsSync(chromeManifest)) {
      await click("Copy folder path");
      assert.equal(path.resolve(await page.evaluate(() => navigator.clipboard.readText())), extension);
    }
    await selectGemini();
    await click("Open Gemini in Chrome");
    await stamp.getByText("Waiting", { exact: true }).waitFor();
    await miniStamp(setupAppPass("gemini"), "Waiting").waitFor();
    await page.getByText(/Sign in to Gemini in the Chrome tab/).waitFor();
    const tracked = await get("api/state");
    assert.equal(tracked.preferences.providers.gemini.source, "browser");
    assert.deepEqual(tracked.preferences.visible, defaults);
    assert.equal(await page.getByRole("button", { name: "Save changes" }).isVisible(), false);
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.evaluate(() => {
      document.querySelector("#pass-stamp").addEventListener("animationstart", event => {
        window.haloStampAnimation = event.animationName;
      });
    });
    connect();
    const setupChecked = page.waitForResponse(response => response.url().endsWith("/api/check-usage"));
    await click("Check connection");
    await setupChecked;
    assert.equal(await page.getByText(/Last reading from Chrome/).count(), 0);
    assert.equal(await warning.isVisible(), true, "A reading from another profile cannot prove local installation");
    await stamp.getByText("Connected", { exact: true }).waitFor();
    await setupAppPass("gemini").locator('.stamp[data-state="connected"]').waitFor();
    await setupAppPass("gemini").getByText(/^Updated /).waitFor();
    await page.waitForFunction(() => window.haloStampAnimation === "stamp-land");
    assert.equal(await leg("Gemini").getAttribute("data-done"), "true");
    assert.equal(await leg("Chrome extension").getAttribute("data-done"), "true");
    await page.emulateMedia({ reducedMotion: "reduce" });
    assert.equal(await stamp.evaluate(el => getComputedStyle(el).animationName), "none");
    await page.evaluate(() => {
      Object.defineProperty(window.chrome, "runtime", {
        configurable: true,
        value: {
          sendMessage(id, message, receive) {
            if (id !== "iniinbobdkokjobaopkenhoedkmcbicb" || message.type !== "halo-settings-check") {
              throw new Error("Unexpected extension request");
            }
            receive({ installed: true, version: window.haloTestExtensionVersion });
          },
        },
      });
    });
    const installed = page.getByText("Halo extension is installed in this Chrome profile", { exact: true });
    const sectionOutdated = chromeSetup.locator("#extension-outdated");
    const cardOutdated = instructions.getByText(/Your Halo extension is out of date/);
    const reloadAddress = instructions.getByRole("button", { name: "Copy address" });
    const expectOutdated = async version => {
      await click("Check connection");
      const message = "Your Halo extension is out of date (" + version + "; this Halo includes " + bundledVersion +
        "). Open chrome://extensions and click Reload on Halo.";
      await cardOutdated.waitFor();
      await stamp.getByText("Needs attention", { exact: true }).waitFor();
      assert.equal(await cardOutdated.textContent(), message);
      assert.equal(await warning.isVisible(), false);
      await openChrome();
      await sectionOutdated.waitFor();
      await stamp.getByText("Needs attention", { exact: true }).waitFor();
      assert.equal(await sectionOutdated.textContent(), message);
      assert.equal(await installed.isVisible(), false);
      await selectGemini();
    };
    const expectCurrent = async version => {
      await page.evaluate(value => { window.haloTestExtensionVersion = value; }, version);
      await click("Check connection");
      await page.getByText(/Last reading from Chrome/).waitFor();
      assert.equal(await cardOutdated.count(), 0);
      assert.equal(await reloadAddress.isVisible(), false);
      await openChrome();
      await installed.waitFor();
      assert.equal(await sectionOutdated.isVisible(), false);
      await stamp.getByText("Connected", { exact: true }).waitFor();
      await selectGemini();
    };
    assert.equal(native({ action: "connection-check", version: "0.5.1" }), true);
    await expectOutdated("0.5.1");
    await reloadAddress.click();
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "chrome://extensions");
    await expectCurrent(bundledVersion);
    assert.equal(native({ action: "connection-check", version: bundledVersion }), true);
    await page.evaluate(() => { window.haloTestExtensionVersion = "0.6.1"; });
    await expectOutdated("0.6.1");
    await expectCurrent("0.7.10");
    assert.equal(await chromeSetup.isVisible(), false);
    assert.equal(await page.getByRole("button", { name: "Show extension install steps" }).isVisible(), false);
    assert.equal(await page.getByRole("button", { name: "Open Gemini in Chrome" }).getAttribute("class"), "primary step-action");
    assert.equal(native({ provider: "gemini", error: "unreadable", detail: "invalid_response" }), true);
    await click("Check connection");
    await instructions.getByText(unreadable, { exact: true }).waitFor();
    await stamp.getByText("Needs attention", { exact: true }).waitFor();
    assert.equal(await leg("Gemini").getAttribute("data-done"), "false");
    assert.equal(native({ provider: "gemini", error: "signed_out", detail: "authentication" }), true);
    await click("Check connection");
    await instructions.getByText(signedOut, { exact: true }).waitFor();
    assert.equal(await stamp.getAttribute("data-state"), "attention");
    await miniStamp(setupAppPass("gemini"), "Fix").waitFor();
    await page.locator("#pass-status").getByText(signedOut, { exact: true }).waitFor();
    await setupAppPass("gemini").getByText("Signed out", { exact: true }).waitFor();
    await nav("Widget");
    const updates = page.getByRole("checkbox", { name: "Check for updates", exact: true });
    assert.equal(await updates.isChecked(), false);
    await updates.check();
    await saveBar.waitFor();
    await saveBar.getByText("You have unsaved changes").waitFor();
    assert.equal(await saveBar.evaluate(el => getComputedStyle(el).position), "fixed");
    assert.equal(await saveBar.evaluate(el => Math.round(el.getBoundingClientRect().bottom)), 880);
    await click("Save changes");
    const bannerLink = page.getByRole("link", { name: "Update available: " + release });
    await bannerLink.waitFor();
    assert.equal(await bannerLink.getAttribute("href"), "https://github.com/JaivalJ/Halo/releases/tag/" + release);
    await nav("Widget");
    await page.locator('#widget-list [data-app="gemini"]').getByText(signedOut, { exact: true }).waitFor();
    const startup = page.getByRole("checkbox", { name: "Start with Windows" });
    const startupEnabled = await startup.isChecked();
    await page.route("**/api/startup", async route => {
      assert.deepEqual(route.request().postDataJSON(), { enabled: !startupEnabled });
      await route.fulfill({ json: { startup: !startupEnabled } });
    });
    await startup.click();
    await page.getByText("Startup setting saved", { exact: true }).waitFor();
    assert.equal(await startup.isChecked(), !startupEnabled);
    assert.equal(await saveBar.isVisible(), false);
    await page.unroute("**/api/startup");
    await page.route("**/api/uninstall", async route => {
      assert.equal(route.request().method(), "POST");
      await route.fulfill({ json: {} });
    });
    await click("Uninstall Halo…");
    await page.getByText("Check the Halo confirmation dialog.", { exact: true }).waitFor();
    await page.unroute("**/api/uninstall");
    const alerts = page.getByRole("combobox", { name: "Alerts", exact: true });
    const alertGroup = page.locator("#alerts-group");
    const alertSummary = page.locator("#alerts-summary");
    const threshold = value => alertGroup.getByRole("checkbox", { name: value + "% used", exact: true });
    const disclosureInset = node => node.evaluate(el => {
      const field = el.closest(".display-disclosure").querySelector(".field");
      return Math.round(el.getBoundingClientRect().left - field.getBoundingClientRect().left);
    });
    assert.equal(await alerts.inputValue(), "hide");
    assert.equal(await alerts.getAttribute("aria-controls"), "alerts-group");
    assert.equal(await alerts.getAttribute("aria-expanded"), "false");
    assert.equal(await alertSummary.textContent(), "90% used");
    await alertGroup.waitFor({ state: "hidden" });
    await alerts.focus();
    await alerts.press("End");
    await alertGroup.waitFor();
    assert.equal(await alerts.getAttribute("aria-expanded"), "true");
    assert.equal(await saveBar.isVisible(), false);
    assert.equal(await threshold(90).isChecked(), true);
    assert.equal(await disclosureInset(threshold(80)), 16);
    assert.equal(await disclosureInset(alertGroup.locator(".add-alert")), 16);
    await threshold(80).check();
    const input = page.getByRole("textbox", { name: "Add alert at" });
    for (const invalid of ["0", "100", "25.5"]) {
      await input.fill(invalid);
      await click("Add");
      await alertGroup.getByRole("alert").getByText("Enter a whole number from 1 to 99.").waitFor();
      assert.equal(await input.getAttribute("aria-invalid"), "true");
      assert.equal(await disclosureInset(alertGroup.getByRole("alert")), 16);
    }
    await input.fill("65");
    await input.press("Enter");
    assert.equal(await threshold(65).isChecked(), true);
    assert.equal(await alertSummary.textContent(), "65%, 80%, 90% used");
    await input.fill("65");
    await click("Add");
    assert.equal(await threshold(65).count(), 1);
    await input.fill("72");
    await click("Add");
    await click("Remove alert at 72% used");
    assert.equal(await threshold(72).count(), 0);
    await threshold(65).uncheck();
    await alerts.selectOption("hide");
    await alertGroup.waitFor({ state: "hidden" });
    assert.equal(await alertSummary.textContent(), "80%, 90% used");
    await save();
    const storedAlerts = (await get("api/state")).preferences;
    assert.deepEqual(storedAlerts.alerts, [80, 90]);
    assert.deepEqual(storedAlerts.custom_alerts, [65]);
    await page.reload();
    await heading("Your widget").waitFor();
    assert.equal(await alerts.inputValue(), "hide");
    assert.equal(await alertSummary.textContent(), "80%, 90% used");
    await alerts.selectOption("show");
    assert.equal(await threshold(65).isChecked(), false);
    await click("Remove alert at 65% used");
    await threshold(80).uncheck();
    await threshold(90).uncheck();
    assert.equal(await alertSummary.textContent(), "Off");
    assert.equal(await updates.isChecked(), true);
    await updates.uncheck();
    await save();
    const preferences = (await get("api/state")).preferences;
    assert.deepEqual(preferences.alerts, []);
    assert.deepEqual(preferences.custom_alerts, []);
    assert.equal(preferences.check_for_updates, false);
    await bannerLink.waitFor({ state: "hidden" });
    const resetsAt = Math.floor(Date.now() / 1000) + 2 * 86_400;
    assert.equal(native({
      provider: "gemini", five_hour: { used_percent: 28 }, weekly: { used_percent: 8, resets_at: resetsAt },
    }), true);
    await nav("Set up");
    await selectGemini();
    await instructions.getByText(signedOut, { exact: true }).waitFor({ state: "hidden" });
    await stamp.getByText("Connected", { exact: true }).waitFor();
    if (!(await picker.isVisible())) await click("Add another app");
    await picker.selectOption("perplexity");
    await page.getByText(/keep working in Comet or the desktop app/).waitFor();
    await page.locator("#pass-fields").getByText("Remaining searches", { exact: true }).waitFor();
    await option("Perplexity");
    const perplexityClick = page.getByLabel("Click action", { exact: true });
    assert.deepEqual(await perplexityClick.locator("option").allTextContents(), [
      "Automatic", "Open in browser", "Open Perplexity desktop app", "Open Comet", "Do nothing",
    ]);
    await perplexityClick.selectOption("perplexity-app");
    await click("Close options");
    await save();
    const perplexity = (await get("api/state")).preferences;
    assert.equal(perplexity.providers.perplexity.click, "perplexity-app");
    assert.equal(perplexity.providers.perplexity.source, "automatic");
    assert.ok(!perplexity.visible.includes("perplexity"));

    await nav("Widget");
    await heading("Your widget").waitFor();
    const widgetRow = id => page.locator(`#widget-list [data-app="${id}"]`);
    await widgetRow("gemini").getByText(/^Updated /).waitFor();
    await miniStamp(widgetRow("claude"), "Next").waitFor();
    await widgetRow("claude").getByText("Step 3", { exact: true }).waitFor();
    const geminiPreview = page.getByRole("button", { name: "Preview usage for Gemini" });
    await geminiPreview.getByText("92%", { exact: true }).waitFor();
    assert.equal(await geminiPreview.getAttribute("aria-label"), "Preview usage for Gemini, Weekly 92% left");
    await geminiPreview.focus();
    const hoverRows = page.locator("#preview-hover li");
    const weeklyHover = hoverRows.filter({ has: page.getByText("Weekly", { exact: true }) });
    const fiveHourHover = hoverRows.filter({ has: page.getByText("5-hour", { exact: true }) });
    await weeklyHover.getByText("92% left", { exact: true }).waitFor();
    await fiveHourHover.getByText("72% left", { exact: true }).waitFor();
    await page.locator("#preview-hover").getByText(/^Resets /).waitFor();
    await widgetRow("claude").getByRole("link", { name: "Connect Claude" }).click();
    assert.equal(await picker.inputValue(), "claude");
    await instructions.getByRole("heading", { name: "Use Chrome", exact: true }).waitFor();
    await pass.locator(".pass-head").getByRole("button", { name: "Use Claude Code instead" }).waitFor();
    await nav("Widget");
    const windows = page.getByRole("combobox", { name: "Usage shown on the pill" });
    const windowGroup = page.locator("#pill-windows-group");
    const windowSummary = page.locator("#pill-windows-summary");
    const windowBox = name => windowGroup.getByRole("checkbox", { name, exact: true });
    assert.equal(await windows.inputValue(), "hide");
    assert.equal(await windows.getAttribute("aria-controls"), "pill-windows-group");
    assert.equal(await windowSummary.textContent(), "Weekly");
    await windows.selectOption("show");
    await windowGroup.waitFor();
    assert.equal(await windows.getAttribute("aria-expanded"), "true");
    assert.equal(await saveBar.isVisible(), false);
    assert.deepEqual(await windowGroup.locator("label").allTextContents(), ["5-hour", "Weekly", "Closest to its limit"]);
    await windowBox("5-hour").check();
    await windowBox("Closest to its limit").check();
    assert.equal(await windowSummary.textContent(), "5-hour, Weekly, Closest to its limit");
    await windowBox("Closest to its limit").uncheck();
    await windows.selectOption("hide");
    await windowGroup.waitFor({ state: "hidden" });
    assert.equal(await windowSummary.textContent(), "5-hour, Weekly");
    const layout = page.getByLabel("Layout", { exact: true });
    const disclosureWidth = toggle => toggle.evaluate(select => {
      const bounds = select.getBoundingClientRect();
      const row = select.closest(".field").getBoundingClientRect();
      const intrinsic = select.cloneNode(true);
      intrinsic.style.cssText = "position: fixed; visibility: hidden; width: auto; max-width: none";
      select.after(intrinsic);
      const expected = intrinsic.getBoundingClientRect().width;
      intrinsic.remove();
      return Math.abs(bounds.width - expected) < 1 && bounds.left >= row.left && bounds.right <= row.right + 1;
    });
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 880 });
      for (const toggleSelect of [windows, alerts]) {
        for (const option of ["show", "hide"]) {
          await toggleSelect.selectOption(option);
          assert.equal(await disclosureWidth(toggleSelect), true, option + " fits at " + width + "px");
          if (option === "show" && toggleSelect === windows) {
            assert.equal(await disclosureInset(windowBox("5-hour")), 16);
          }
        }
      }
      for (const mode of ["horizontal", "compact", "vertical"]) {
        await layout.selectOption(mode);
        assert.ok((await page.locator("#preview-pill").getAttribute("class")).endsWith(mode));
        const values = geminiPreview.getByText("72% · 92%", { exact: true });
        await values.waitFor();
        assert.equal(await values.evaluate(el => el.scrollWidth <= el.clientWidth), true);
        assert.equal(await page.locator("#preview-stage").evaluate(el => el.scrollWidth <= el.clientWidth), true);
      }
    }
    assert.equal(await geminiPreview.getAttribute("title"), "Gemini\n5-hour 72% left\nWeekly 92% left");
    assert.equal(await geminiPreview.getAttribute("aria-label"), "Preview usage for Gemini, 5-hour 72% left, Weekly 92% left");
    await page.setViewportSize({ width: 1280, height: 880 });
    await windows.selectOption("show");
    await windowBox("5-hour").uncheck();
    await windowBox("Weekly").uncheck();
    assert.equal(await windowSummary.textContent(), "Icons only");
    assert.equal(await geminiPreview.locator(".preview-label").count(), 0);
    await geminiPreview.focus();
    await page.locator("#preview-hover").getByText("92% left", { exact: true }).waitFor();
    await windowBox("5-hour").check();
    await windowBox("Weekly").check();
    await windows.selectOption("hide");
    const colourGroup = page.getByRole("group", { name: "Pill colour" });
    const colourSummary = page.locator("#pill-colour-summary");
    const swatch = name => colourGroup.getByRole("button", { name, exact: true });
    const customColour = colourGroup.getByLabel("Custom pill colour");
    const previewPill = page.locator("#preview-pill");
    const previewHover = page.locator("#preview-hover");
    const painted = node => node.evaluate(el => {
      const css = getComputedStyle(el);
      return [css.backgroundColor, css.color];
    });
    assert.equal(await swatch("Default dark").getAttribute("aria-pressed"), "true");
    assert.equal(await colourSummary.textContent(), "Default dark");
    assert.deepEqual(await swatch("Default dark").evaluate(el => {
      const dot = getComputedStyle(el, "::before");
      return [dot.outlineWidth, dot.outlineStyle, dot.outlineOffset, dot.outlineColor];
    }), ["2px", "solid", "2px", "rgb(22, 50, 92)"]);
    assert.deepEqual(await swatch("White").evaluate(el => {
      const button = getComputedStyle(el);
      return [button.borderWidth, button.backgroundColor, getComputedStyle(el, "::before").outlineStyle];
    }), ["0px", "rgba(0, 0, 0, 0)", "none"]);
    assert.deepEqual(await painted(previewPill), ["rgb(11, 11, 13)", "rgb(255, 255, 255)"]);
    await swatch("Navy").click();
    assert.equal(await colourSummary.textContent(), "Navy");
    assert.equal(await swatch("Default dark").getAttribute("aria-pressed"), "false");
    assert.deepEqual(await painted(previewPill), ["rgb(31, 58, 104)", "rgb(255, 255, 255)"]);
    const bfl = (await get("api/state")).catalog.find(app => app.id === "bfl-api");
    await nav("Apps");
    await toggle(bfl.name).check();
    await nav("Widget");
    const whiteLogo = previewPill.locator('[data-app="bfl-api"] .brand-art');
    const colouredLogo = previewPill.locator('[data-app="gemini"] .brand-art');
    const sprite = node => node.evaluate(el => getComputedStyle(el).backgroundImage);
    assert.match(await sprite(whiteLogo), /brands-white\.png/);
    assert.match(await sprite(colouredLogo), /\/brands\.png/);
    await swatch("White").focus();
    await swatch("White").press("Enter");
    assert.equal(await swatch("White").getAttribute("aria-pressed"), "true");
    assert.equal(await colourSummary.textContent(), "White");
    assert.deepEqual(await painted(previewPill), ["rgb(255, 255, 255)", "rgb(22, 35, 58)"]);
    assert.match(await sprite(whiteLogo), /\/brands\.png/);
    assert.match(await sprite(colouredLogo), /\/brands\.png/);
    await geminiPreview.focus();
    assert.deepEqual(await painted(previewHover), await painted(previewPill));
    await customColour.fill("#777777");
    assert.equal(await colourSummary.textContent(), "Custom #777777");
    assert.equal(await colourGroup.locator('[aria-pressed="true"]').count(), 0);
    assert.deepEqual(await painted(previewPill), ["rgb(119, 119, 119)", "rgb(0, 0, 0)"]);
    await customColour.fill("#dce7f2");
    await toggle(bfl.name).click();
    await whiteLogo.waitFor({ state: "detached" });
    await layout.selectOption("horizontal");
    await page.getByLabel("Hover card").selectOption("hovered");
    await page.getByLabel("Always on top").uncheck();
    const nextUp = page.getByRole("button", { name: "Move Gemini up", exact: true });
    await nextUp.focus();
    await page.keyboard.press("Enter");
    assert.deepEqual(await page.locator("#preview-pill .preview-tile").evaluateAll(nodes => nodes.map(node => node.dataset.app)),
      ["codex", "gemini", "claude"]);
    await option("Gemini");
    await page.getByRole("combobox", { name: "Usage source", exact: true }).selectOption("file");
    await page.locator("#view-widget").getByText(/usage\\gemini\.json/).waitFor();
    await page.getByLabel("Click action").selectOption("none");
    await page.getByLabel("Accent color for Gemini").fill("#205e67");
    await save();
    assert.equal((await get("api/state")).preferences.providers.gemini.color, "#205E67");
    assert.deepEqual((await get("api/state")).preferences.pill_windows, ["session", "weekly"]);
    assert.equal((await get("api/state")).preferences.pill_color, "#DCE7F2");
    await page.reload();
    await heading("Your widget").waitFor();
    assert.equal(await windows.inputValue(), "hide");
    assert.equal(await windowSummary.textContent(), "5-hour, Weekly");
    assert.equal(await customColour.inputValue(), "#dce7f2");
    assert.equal(await colourSummary.textContent(), "Custom #DCE7F2");
    assert.deepEqual(await painted(previewPill), ["rgb(220, 231, 242)", "rgb(22, 35, 58)"]);
    await option("Gemini");
    await click("Use default");
    await save();
    assert.equal((await get("api/state")).preferences.providers.gemini.color, null);
    const shot = process.env.HALO_QA_SCREENSHOT;
    if (shot) await page.screenshot({ path: shot });

    await nav("Apps");
    assert.equal(await page.locator("#app-list .app-name").first().textContent(), "ChatGPT / Codex");
    assert.doesNotMatch(await page.locator("body").innerText(), /Usage setup/i);
    const libraryRow = name => page.locator("#app-list .app-row").filter({
      has: page.getByText(name, { exact: true }),
    });
    assert.deepEqual(await page.locator("#app-list .library-action").evaluateAll(nodes => nodes.map(node => node.childElementCount)),
      Array(51).fill(1));
    await libraryRow("Microsoft Copilot").getByText("Shortcut or local usage file", { exact: true }).waitFor();
    await miniStamp(libraryRow("Microsoft Copilot"), "Off").waitFor();
    await libraryRow("Microsoft Copilot").getByRole("link", { name: "Connect Microsoft Copilot" }).waitFor();
    await toggle("Microsoft Copilot").check();
    await miniStamp(libraryRow("Microsoft Copilot"), "Shortcut").waitFor();
    await toggle("Microsoft Copilot").uncheck();
    await miniStamp(libraryRow("Microsoft Copilot"), "Off").waitFor();
    await click("Discard changes");
    await libraryRow("Claude").getByText("Chrome or terminal sign-in", { exact: true }).waitFor();
    await miniStamp(libraryRow("Claude"), "Waiting").waitFor();
    await libraryRow("ChatGPT / Codex").getByText("Chrome or terminal sign-in", { exact: true }).waitFor();
    // The list can re-render while the sheet decodes, so read styles first and retry until it settles.
    let logos = [];
    for (let attempt = 0; attempt < 20; attempt++) {
      logos = await page.locator("#app-list .brand-art").evaluateAll(async nodes => {
        const styled = nodes.map(node => ({
          sheet: getComputedStyle(node).backgroundImage.includes("brands.png"),
          index: -Number(node.style.getPropertyValue("--brand-index")),
        }));
        const sheet = new Image();
        sheet.src = new URL("brands.png", location.href).href;
        await sheet.decode();
        const canvas = document.createElement("canvas");
        canvas.width = 32;
        canvas.height = 32;
        const context = canvas.getContext("2d");
        return styled.map(({ sheet: hasSheet, index }) => {
          context.clearRect(0, 0, 32, 32);
          context.drawImage(sheet, index * 32, 0, 32, 32, 0, 0, 32, 32);
          const art = context.getImageData(0, 0, 32, 32).data;
          return hasSheet && art.some((alpha, offset) => {
            if (offset % 4 !== 3 || alpha < 200) return false;
            const luminance = 0.2126 * art[offset - 3] + 0.7152 * art[offset - 2] + 0.0722 * art[offset - 1];
            return 255 - (255 - luminance) * alpha / 255 < 180;
          });
        });
      });
      if (logos.length === 51 && logos.every(Boolean)) break;
      await page.waitForTimeout(250);
    }
    assert.deepEqual(logos, Array(51).fill(true));
    await page.getByRole("link", { name: "Connect ChatGPT / Codex", exact: true }).click();
    assert.equal(await picker.inputValue(), "codex");
    await option("ChatGPT / Codex");
    await page.getByText(/Returns to a finished terminal session/).waitFor();
    const actions = page.getByLabel("Click action", { exact: true }).locator("option");
    assert.deepEqual(await actions.allTextContents(), [
      "Automatic", "Open Codex in browser", "Open ChatGPT in browser", "Open Windows app", "Open Codex in terminal", "Do nothing",
    ]);
    await click("Close options");
    await instructions.getByRole("heading", { name: "Use Chrome", exact: true }).waitFor();
    await page.getByRole("button", { name: "Open ChatGPT usage in Chrome" }).waitFor();
    await page.getByText("Developer API usage", { exact: true }).click();
    await page.getByText(/Only if you pay for API usage separately/).waitFor();
    await pass.locator(".pass-head").getByRole("button", { name: "Use the Codex terminal instead" }).click();
    await page.getByText(/same account you use in the desktop app/).waitFor();
    assert.equal(await page.getByRole("button", { name: "Open ChatGPT usage in Chrome" }).isVisible(), false);
    await click("Open Codex sign-in");
    await page.getByText(/Finish signing in through the terminal/).waitFor();
    assert.equal((await get("api/state")).preferences.providers.codex.source, "local");
    fs.mkdirSync(codexHome, { recursive: true });
    fs.writeFileSync(path.join(codexHome, "auth.json"), JSON.stringify({
      tokens: { access_token: "fixture-only-credential" },
    }));
    await click("Check connection");
    await page.getByText("Saved terminal sign-in found.", { exact: true }).waitFor();
    // The terminal sign-in is already the chosen source, so there is nothing left to click while it waits.
    assert.equal(await page.getByRole("button", { name: "Use my Codex sign-in", exact: true }).isVisible(), false);
    assert.ok(!(await page.locator("body").innerText()).includes("fixture-only-credential"));
    // Feed a sample through the control pipe used by the widget without fetching live usage.
    await stamp.getByText("Waiting", { exact: true }).waitFor();
    assert.deepEqual((await get("api/setup")).preview.local, {});
    const localSampledAt = Math.floor(Date.now() / 1000);
    const localLimits = [
      { label: "Session", window: { key: "session", label: "5-hour", minutes: 300 }, kind: "percent", amount: 59,
        pill_value: "59%", used_percent: 41 },
      { label: "24h", window: { key: "daily", label: "Daily", minutes: 1440 }, kind: "percent", amount: 85,
        pill_value: "85%", used_percent: 15 },
    ];
    const payload = Buffer.from(JSON.stringify({ local: { codex: { sampled_at: localSampledAt, limits: localLimits } } }));
    const header = Buffer.alloc(5);
    header[0] = 2;
    header.writeUInt32LE(payload.length, 1);
    processHandle.stdin.write(Buffer.concat([header, payload]));
    await page.waitForFunction(async sampledAt => {
      const setup = await (await fetch("api/setup")).json();
      return setup.preview.local.codex?.sampled_at === sampledAt;
    }, localSampledAt);
    await click("Check connection");
    await nav("Widget");
    await widgetRow("codex").getByText("Connected", { exact: true }).waitFor();
    await windows.selectOption("show");
    await windowBox("Daily").waitFor();
    assert.deepEqual((await windowGroup.locator("label").allTextContents()).slice(0, 3), ["5-hour", "Daily", "Weekly"]);
    const codexPreview = page.getByRole("button", { name: "Preview usage for ChatGPT / Codex" });
    await codexPreview.getByText("59%", { exact: true }).waitFor();
    await windowBox("Daily").check();
    await codexPreview.getByText("59% · 85%", { exact: true }).waitFor();
    await click("Discard changes");
    await nav("Apps");
    await miniStamp(libraryRow("ChatGPT / Codex"), "Connected").waitFor();
    await libraryRow("ChatGPT / Codex").getByText("Terminal sign-in", { exact: true }).waitFor();
    await libraryRow("ChatGPT / Codex").getByRole("button", { name: "Options for ChatGPT / Codex" }).waitFor();
    assert.equal(await libraryRow("ChatGPT / Codex").getByRole("link").count(), 0);
    const search = page.getByRole("searchbox", { name: "Find an app" });
    await search.fill("Midjourney");
    await page.getByRole("link", { name: "Connect Midjourney", exact: true }).click();
    await option("Midjourney");
    await page.getByText("Opens the website for this app.", { exact: true }).waitFor();
    assert.equal(await page.getByLabel("Click action", { exact: true }).locator("[value=desktop]").count(), 0);
    await click("Close options");
    await stamp.getByText("Shortcut only", { exact: true }).waitFor();
    await click("Add shortcut");
    await page.getByText("Midjourney shortcut added to your widget.", { exact: true }).waitFor();
    await nav("Widget");
    await miniStamp(widgetRow("midjourney"), "Shortcut").waitFor();
    await nav("Set up");
    await page.getByText("Use a local usage file", { exact: true }).click();
    await page.getByText(/usage\\midjourney\.json/).waitFor();
    await page.locator("#pass-fields").getByText("Local usage file", { exact: true }).waitFor();
    assert.equal(await page.getByRole("button", { name: "Show extension install steps" }).isVisible(), false);
    const usageInput = page.getByLabel("Import a JSON reading", { exact: true });
    const sampledAt = Math.floor(Date.now() / 1000) - 3600;
    await usageInput.setInputFiles({
      name: "usage.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify({
        secrets: "discard this",
        updated_at: sampledAt,
        limits: [{ label: "Credits", credits: 12.5 }, { label: "Spend", currency: "USD", spend_minor: 199 }],
      })),
    });
    await click("Import reading");
    await page.getByText("Reading imported. Halo will display it in the widget.", { exact: true }).waitFor();
    assert.equal((await get("api/state")).preferences.providers.midjourney.source, "file");
    assert.equal((await get("api/setup")).files.midjourney, true);
    await stamp.getByText("Connected", { exact: true }).waitFor();
    await page.locator("#pass-fields").getByText("Local usage file", { exact: true }).waitFor();
    const imported = JSON.parse(fs.readFileSync(path.join(halo, "usage", "midjourney.json")));
    assert.equal(imported.limits[0].credits, 12.5);
    assert.equal(imported.limits[1].spend_minor, 199);
    assert.equal(imported.updated_at, sampledAt);
    assert.equal(imported.secrets, undefined);
    const usageFile = path.join(halo, "usage", "midjourney.json");
    fs.writeFileSync(usageFile, "{}");
    await click("Check connection");
    await stamp.getByText("Waiting", { exact: true }).waitFor();
    assert.equal((await get("api/setup")).files.midjourney, false);
    fs.writeFileSync(usageFile, JSON.stringify(imported));
    await click("Check connection");
    await stamp.getByText("Connected", { exact: true }).waitFor();
    await nav("Widget");
    const filePreview = page.getByRole("button", { name: "Preview usage for Midjourney" });
    await filePreview.getByText("12", { exact: true }).waitFor();
    await filePreview.focus();
    await page.locator("#preview-hover").getByText(/spent$/).waitFor();
    await nav("Apps");
    await search.fill("cursor");
    assert.equal(await toggle("Cursor").isChecked(), false);
    await page.getByRole("link", { name: "Connect Cursor", exact: true }).click();
    await page.locator("#pass-fields").getByText("Included usage", { exact: true }).waitFor();
    await option("Cursor");
    assert.ok(await page.getByLabel("Click action").locator("[value=desktop]").count());
    await click("Close options");
    await nav("Apps");
    await search.fill("QzX nonexistent");
    await page.getByText("No apps match your search.").waitFor();
    await click("Clear search");
    assert.equal(await search.inputValue(), "");
    await search.fill("deepseek");
    await page.getByRole("link", { name: "Connect DeepSeek API", exact: true }).click();
    const key = page.getByLabel("API key", { exact: true });
    await key.waitFor();
    assert.equal(await key.getAttribute("type"), "password");
    assert.equal(await chromeSetup.isVisible(), false);
    assert.ok(!(await get("api/state")).preferences.visible.includes("deepseek-api"));
    await click("Connect with API key");
    await page.getByText(/Paste the API key from the provider/).waitFor();
    assert.ok(!(await get("api/state")).preferences.visible.includes("deepseek-api"));
    const testKey = "fixture-only-deepseek-key";
    await key.fill(testKey);
    await click("Connect with API key");
    await page.getByText("Halo is using your API key to check DeepSeek API usage.", { exact: true }).waitFor();
    await page.getByText("API key available to Halo.", { exact: true }).waitFor();
    assert.equal(await key.inputValue(), "");
    assert.ok(!fs.readFileSync(path.join(halo, "account-keys", "deepseek-api.bin")).includes(testKey));
    const apiState = await get("api/state");
    assert.ok(apiState.preferences.visible.includes("deepseek-api"));
    assert.ok(!JSON.stringify(apiState).includes(testKey));
    if (!(await picker.isVisible())) await click("Add another app");
    await picker.selectOption("poe");
    await instructions.getByText("Use an API key", { exact: true }).click();
    assert.equal(await page.getByRole("link", { name: "Get an API key" }).getAttribute("href"), "https://poe.com/api/keys");
    const appToConnect = picker;
    await appToConnect.selectOption("codex");
    await instructions.getByText("Developer API usage", { exact: true }).click();
    await click("Set up OpenAI API");
    await page.getByText(/organization Admin API key/).waitFor();
    assert.equal(await chromeSetup.isVisible(), false);
    await appToConnect.selectOption("xai-api");
    const teamId = page.getByLabel("Team ID", { exact: true });
    const managementKey = "fixture-only-xai-management-key";
    await key.fill(managementKey);
    await teamId.fill("invalid/path");
    await click("Connect with API key");
    await page.getByText(/Enter the team ID from your provider/).waitFor();
    assert.ok(!(await get("api/state")).preferences.visible.includes("xai-api"));
    await teamId.fill("fixture-team_id");
    await click("Connect with API key");
    await page.getByText("Halo is using your API key to check xAI API usage.", { exact: true }).waitFor();
    const xaiState = await get("api/state");
    assert.equal(xaiState.preferences.providers["xai-api"].source, "api");
    assert.ok(!JSON.stringify(xaiState).includes(managementKey));
    assert.ok(!JSON.stringify(xaiState).includes("fixture-team_id"));
    const encrypted = fs.readFileSync(path.join(halo, "account-keys", "xai-api.bin"));
    assert.ok(!encrypted.includes(managementKey) && !encrypted.includes("fixture-team_id"));
    await nav("Apps");
    await libraryRow("DeepSeek API").getByText("API key", { exact: true }).waitFor();
    await miniStamp(libraryRow("DeepSeek API"), "Connected").waitFor();
    await option("DeepSeek API");
    await page.getByRole("combobox", { name: "Usage source", exact: true }).selectOption("api");
    await page.locator("#app-options-dialog").getByText(/Add or replace your provider key in Set up/).waitFor();
    await click("Close options");
    assert.equal(await toggle("DeepSeek API").isChecked(), true);
    await click("Add custom app");
    await page.getByLabel("App name").fill("Research lab");
    await page.getByLabel("Website", { exact: true }).fill("file:///C:/example.html");
    await click("Done");
    assert.equal(await page.getByRole("dialog").isVisible(), true);
    await page.getByLabel("Website", { exact: true }).fill("https://example.org/");
    await click("Done");
    await click("Edit app");
    await page.getByLabel("App name").fill("Lab notes");
    await click("Done");
    await click("Close options");
    await page.locator("#app-list").getByText("Lab notes", { exact: true }).waitFor();
    await nav("Set up");
    assert.deepEqual(await picker.locator('optgroup[label="Your apps"] option').allTextContents(), ["Lab notes (Shortcut only)"]);
    await nav("Apps");
    await save();
    await page.getByRole("link", { name: "Connect Lab notes", exact: true }).click();
    await option("Lab notes");
    await click("Remove");
    await click("Discard changes");
    await page.getByText("Saved settings restored").waitFor();
    await nav("Apps");
    assert.equal(await toggle("Lab notes").isChecked(), true);

    const otherPage = await context.newPage();
    await otherPage.goto(base.href);
    await otherPage.getByRole("heading", { name: "Your widget", exact: true }).waitFor();
    assert.equal(await otherPage.locator("#first-run-welcome").getAttribute("hidden"), "");
    await nav("Widget");
    await layout.selectOption("compact");
    await save();
    await otherPage.getByLabel("Layout", { exact: true }).selectOption("vertical");
    await otherPage.getByRole("button", { name: "Save changes" }).click();
    await otherPage.getByText(/Settings changed in another tab/).waitFor();
    await otherPage.getByRole("button", { name: "Discard changes" }).click();
    await otherPage.getByText("Saved settings restored").waitFor();
    assert.equal(await otherPage.getByLabel("Layout", { exact: true }).inputValue(), "compact");
    await otherPage.close();

    for (const width of [1440, 1280, 1024, 390]) {
      await page.setViewportSize({ width, height: 800 });
      for (const section of ["Widget", "Apps", "Set up"]) {
        await nav(section);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, section + " at " + width);
      }
      assert.equal(await pass.locator(".pass-stub").evaluate(el => {
        const style = getComputedStyle(el);
        return style.borderTopStyle === "dashed" && style.borderLeftStyle !== "dashed";
      }), width < 640);
    }
    assert.equal(await rail.evaluate(el => el.scrollWidth > el.clientWidth), true);
    assert.equal(await rail.evaluate(el => getComputedStyle(el).scrollSnapType), "x mandatory");
    assert.equal(await rail.locator(".leg").first().evaluate(el => getComputedStyle(el).scrollSnapAlign), "start");
    if (!(await picker.isVisible())) await click("Add another app");
    await picker.selectOption("deepseek-api");
    await heading("Connect DeepSeek API").waitFor();
    assert.equal(await currentLeg.evaluate(el => {
      const rail = el.parentElement;
      const inset = parseFloat(getComputedStyle(rail).scrollPaddingLeft);
      const view = rail.getBoundingClientRect();
      const current = el.querySelector(".leg-name").getBoundingClientRect();
      const next = el.nextElementSibling.querySelector(".leg-name").getBoundingClientRect();
      const snapped = Math.abs(el.getBoundingClientRect().left - view.left - inset) < 1 ||
        Math.abs(rail.scrollWidth - rail.clientWidth - rail.scrollLeft) < 1;
      return current.left >= view.left + inset - 1 && next.right <= view.right - inset + 1 && snapped;
    }), true, "The current and following names fit in the opaque rail after snapping");
    await openChrome();
    assert.deepEqual(await chromeSetup.locator(".copy-row").evaluateAll(rows => rows.map(row => {
      const field = row.firstElementChild.getBoundingClientRect();
      const control = row.lastElementChild.getBoundingClientRect();
      return Math.abs(field.width - row.clientWidth) < 2 && control.top >= field.bottom && field.left === control.left;
    })), [true, true]);
    await nav("Widget");
    for (const id of ["Claude", "ChatGPT / Codex", "Gemini", "DeepSeek API", "xAI API", "Midjourney", "Lab notes"]) {
      await toggle(id).click();
      await toggle(id).waitFor({ state: "hidden" });
    }
    await page.getByText(/Your widget is empty/).waitFor();
    await save();
    await page.reload();
    await heading("You're all set").waitFor();
    await stamp.getByText("Connected", { exact: true }).waitFor();
    await page.getByText(/Right-click the widget and choose Settings/).waitFor();
    await page.getByText(/90% of a limit by default/).waitFor();
    assert.equal(await welcome.getAttribute("hidden"), "");
    await nav("Widget");
    await page.getByText(/Your widget is empty/).waitFor();
    await testInsideHalo(context);
    await stop();
    await nav("Set up");
    const closed = page.getByRole("alert");
    await closed.waitFor();
    assert.equal(await closed.textContent(), "This settings page has closed. Right-click the Halo widget and choose Settings to open it again.");
    assert.deepEqual(exceptions, []);
    console.log("Chrome walkthrough passed for setup, keyboard ordering, layouts, app options, conflicts, narrow screens, and empty widgets.");
  } finally {
    await browser.close();
    await stop();
  }
}

async function main() {
  const updates = http.createServer((request, response) => {
    updateRequests.push([request.method, request.url]);
    response.writeHead(200, { "Content-Type": "application/json" });
    response.end(JSON.stringify({ tag_name: release }));
  });
  try {
    updates.listen(0, "127.0.0.1");
    await once(updates, "listening");
    env.HALO_UPDATE_ENDPOINT = "http://127.0.0.1:" + updates.address().port + "/latest";
    await testServer();
    if (process.env.HALO_PLAYWRIGHT) await testBrowser(process.env.HALO_PLAYWRIGHT);
  } finally {
    updates.close();
    await stop();
    const resolved = fs.realpathSync(appdata);
    assert.equal(path.dirname(resolved), temp);
    assert.match(path.basename(resolved), /^halo-settings-test-[A-Za-z0-9]+$/);
    fs.rmSync(resolved, { recursive: true, force: true });
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
