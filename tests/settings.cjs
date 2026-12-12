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
  ...process.env, APPDATA: appdata, HALO_NO_INSTALL_PROMPT: "1", CODEX_HOME: codexHome,
  CLAUDE_CONFIG_DIR: claudeHome, DEEPSEEK_API_KEY: "",
};
let processHandle;
let base;
const updateRequests = [];
const release = "v0.10.0";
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
  assert.deepEqual(fresh.setup.local_signins, {
    claude: { available: false, kind: "claude-code", detected_app: null },
    codex: { available: false, kind: "codex", detected_app: null },
  });
  assert.deepEqual(fresh.preferences.visible, defaults);
  assert.equal(fresh.preferences.alerts, "90");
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
  for (const file of ["", "settings.css", "settings.js", "halo.png", "brands.png"]) {
    const response = await request(file);
    assert.equal(response.status, 200, file);
    if (file.endsWith(".png")) assert.equal(response.headers.get("content-type"), "image/png", file);
    const body = Buffer.from(await response.arrayBuffer());
    if (file === "") {
      const html = body.toString();
      assert.match(html, /id="first-run-welcome"[\s\S]*Halo is a small widget/);
      assert.match(html, /id="setup-chrome"[^>]*\bopen\b[\s\S]*id="setup-app"/);
    }
    if (file === "" || file === "settings.js") assert.doesNotMatch(body.toString(), /Usage setup/i);
    if (file === "brands.png") {
      assert.equal(body.readUInt32BE(16), (largestLogoIndex + 1) * 32);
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
    layout: "compact", detail: "hovered", summary: "tightest", topmost: false,
    alerts: "80", check_for_updates: true,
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
  fs.writeFileSync(prefsFile, JSON.stringify({ visible: ["workspace-qa", "claude"], layout: "horizontal" }));
  await start();
  const migrated = await get("api/state");
  assert.deepEqual(migrated.preferences.visible, ["workspace-qa", "claude"]);
  assert.deepEqual(migrated.preferences.custom, edited.preferences.custom);
  assert.equal(migrated.preferences.alerts, "90");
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
    await heading("Connect your apps").waitFor();
    const welcome = page.locator("#first-run-welcome");
    await welcome.getByText(/Halo is a small widget/).waitFor();
    const welcomeUpdates = welcome.getByRole("checkbox", { name: /Tell me when a new Halo version/ });
    assert.equal(await welcomeUpdates.isChecked(), false);
    assert.equal(await welcome.locator("li").count(), 3);
    const chromeSetup = page.locator("#setup-chrome");
    assert.equal(await chromeSetup.getAttribute("open"), "");
    const picker = page.getByLabel("App to connect");
    assert.ok(await chromeSetup.evaluate(el => el.getBoundingClientRect().bottom < document.querySelector("#setup-app").getBoundingClientRect().top));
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
    await picker.selectOption("gemini");
    const warning = page.getByText("Halo extension not detected in this Chrome window.", { exact: true });
    await warning.waitFor();
    assert.equal(await page.getByText("Waiting for the first reading from Chrome.").count(), 0);
    assert.equal(await page.locator("#app-instructions select").count(), 0);
    assert.equal(fs.existsSync(prefsFile), false);
    await click("Copy usage page");
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "https://gemini.google.com/usage");
    assert.equal(await page.getByRole("button", { name: "Show extension install steps" }).getAttribute("class"), "primary");
    assert.equal(await page.getByRole("button", { name: "Open Gemini in Chrome" }).getAttribute("class"), "secondary");
    await click("Show extension install steps");
    assert.equal(await chromeSetup.locator("summary").evaluate(el => document.activeElement === el), true);
    assert.ok(await chromeSetup.locator("summary").evaluate(el => {
      const bounds = el.getBoundingClientRect();
      return bounds.top >= 0 && bounds.bottom <= innerHeight;
    }));
    assert.equal(await chromeSetup.getAttribute("open"), "");
    await click("Copy address");
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), "chrome://extensions");
    if (fs.existsSync(chromeManifest)) {
      await click("Copy folder path");
      assert.equal(path.resolve(await page.evaluate(() => navigator.clipboard.readText())), extension);
    }
    await click("Open Gemini in Chrome");
    await page.getByText(/Sign in to Gemini in the Chrome tab/).waitFor();
    const tracked = await get("api/state");
    assert.equal(tracked.preferences.providers.gemini.source, "browser");
    assert.deepEqual(tracked.preferences.visible, defaults);
    assert.equal(await page.getByRole("button", { name: "Save changes" }).isVisible(), false);
    connect();
    const setupChecked = page.waitForResponse(response => response.url().endsWith("/api/check-usage"));
    await click("Check connection");
    await setupChecked;
    assert.equal(await page.getByText(/Last reading from Chrome/).count(), 0);
    assert.equal(await warning.isVisible(), true, "A reading from another profile cannot prove local installation");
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
      await sectionOutdated.waitFor();
      await cardOutdated.waitFor();
      assert.equal(await sectionOutdated.textContent(), message);
      assert.equal(await cardOutdated.textContent(), message);
      assert.equal(await installed.isVisible(), false);
      assert.equal(await warning.isVisible(), false);
    };
    const expectCurrent = async version => {
      await page.evaluate(value => { window.haloTestExtensionVersion = value; }, version);
      await click("Check connection");
      await installed.waitFor();
      await page.getByText(/Last reading from Chrome/).waitFor();
      assert.equal(await sectionOutdated.isVisible(), false);
      assert.equal(await cardOutdated.count(), 0);
      assert.equal(await reloadAddress.isVisible(), false);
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
    assert.equal(await chromeSetup.getAttribute("open"), null);
    assert.equal(await page.getByRole("button", { name: "Show extension install steps" }).isVisible(), false);
    assert.equal(await page.getByRole("button", { name: "Open Gemini in Chrome" }).getAttribute("class"), "primary");
    assert.equal(native({ provider: "gemini", error: "unreadable", detail: "invalid_response" }), true);
    await click("Check connection");
    await instructions.getByText(unreadable, { exact: true }).waitFor();
    await welcomeUpdates.check();
    await click("Save changes");
    const bannerLink = page.getByRole("link", { name: "Update available: " + release });
    await bannerLink.waitFor();
    assert.equal(await bannerLink.getAttribute("href"), "https://github.com/JaivalJ/Halo/releases/tag/" + release);
    await nav("Widget");
    await page.locator('[data-app="gemini"]').getByText(unreadable, { exact: true }).waitFor();
    const alerts = page.getByLabel("Alerts", { exact: true });
    const updates = page.getByRole("checkbox", { name: "Check for updates", exact: true });
    assert.equal(await alerts.inputValue(), "90");
    assert.equal(await updates.isChecked(), true);
    await alerts.selectOption("off");
    await updates.uncheck();
    await save();
    const preferences = (await get("api/state")).preferences;
    assert.equal(preferences.alerts, "off");
    assert.equal(preferences.check_for_updates, false);
    await bannerLink.waitFor({ state: "hidden" });
    assert.equal(native({ provider: "gemini", weekly: { used_percent: 8 } }), true);
    await nav("Connect apps");
    await page.getByLabel("App to connect").selectOption("gemini");
    await instructions.getByText(unreadable, { exact: true }).waitFor({ state: "hidden" });
    await page.getByLabel("App to connect").selectOption("perplexity");
    await page.getByText(/keep working in Comet or the desktop app/).waitFor();
    await nav("App library");
    await option("Perplexity");
    const perplexityClick = page.getByLabel("Click action", { exact: true });
    assert.deepEqual(await perplexityClick.locator("option").allTextContents(), [
      "Automatic", "Open in browser", "Open Perplexity desktop app", "Open Comet", "Do nothing",
    ]);
    await perplexityClick.selectOption("perplexity-app");
    await save();
    const perplexity = (await get("api/state")).preferences;
    assert.equal(perplexity.providers.perplexity.click, "perplexity-app");
    assert.equal(perplexity.providers.perplexity.source, "automatic");
    assert.ok(!perplexity.visible.includes("perplexity"));

    await nav("Widget");
    await heading("Your widget").waitFor();
    const widgetRow = id => page.locator(`#widget-list [data-app="${id}"]`);
    await widgetRow("gemini").getByText(/Connected · updated/).waitFor();
    await widgetRow("claude").getByText("Not connected", { exact: true }).waitFor();
    await widgetRow("claude").getByRole("link", { name: "Connect Claude" }).click();
    assert.equal(await picker.inputValue(), "claude");
    await page.getByText("Recommended", { exact: true }).waitFor();
    await page.getByText(/Use Claude Code in a terminal\?/).waitFor();
    await nav("Widget");
    const layout = page.getByLabel("Layout", { exact: true });
    for (const mode of ["horizontal", "compact", "vertical"]) {
      await layout.selectOption(mode);
      assert.ok((await page.locator("#preview-pill").getAttribute("class")).endsWith(mode));
    }
    await layout.selectOption("horizontal");
    await page.getByLabel("Hover card").selectOption("hovered");
    await page.getByLabel("Usage shown on the pill").selectOption("session");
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
    assert.equal((await get("api/state")).preferences.summary, "session");
    await click("Use default");
    await save();
    assert.equal((await get("api/state")).preferences.providers.gemini.color, null);
    const shot = process.env.HALO_QA_SCREENSHOT;
    if (shot) await page.screenshot({ path: shot });

    await nav("App library");
    assert.equal(await page.locator("#app-list").getByRole("button", { name: /^Connect / }).count(), 51);
    assert.equal(await page.locator("#app-list .app-name").first().textContent(), "ChatGPT / Codex");
    assert.doesNotMatch(await page.locator("body").innerText(), /Usage setup/i);
    const libraryRow = name => page.locator("#app-list .app-row").filter({
      has: page.getByText(name, { exact: true }),
    });
    await libraryRow("Microsoft Copilot").getByText("Shortcut only", { exact: true }).waitFor();
    assert.equal(await libraryRow("Claude").getByText("Shortcut only", { exact: true }).count(), 0);
    await page.getByText("Tracks usage through a terminal sign-in or Chrome", { exact: true }).first().waitFor();
    const logos = await page.locator("#app-list .brand-art").evaluateAll(async nodes => {
      const sheet = new Image();
      sheet.src = new URL("brands.png", location.href).href;
      await sheet.decode();
      const canvas = document.createElement("canvas");
      canvas.width = 32;
      canvas.height = 32;
      const context = canvas.getContext("2d");
      return nodes.map(node => {
        context.clearRect(0, 0, 32, 32);
        const index = -Number(node.style.getPropertyValue("--brand-index"));
        context.drawImage(sheet, index * 32, 0, 32, 32, 0, 0, 32, 32);
        const art = context.getImageData(0, 0, 32, 32).data;
        return getComputedStyle(node).backgroundImage.includes("brands.png") &&
          art.some((channel, offset) => offset % 4 === 3 && channel > 125);
      });
    });
    assert.deepEqual(logos, Array(51).fill(true));
    await option("ChatGPT / Codex");
    await page.getByText(/Returns to a finished terminal session/).waitFor();
    const actions = page.getByLabel("Click action", { exact: true }).locator("option");
    assert.deepEqual(await actions.allTextContents(), [
      "Automatic", "Open Codex in browser", "Open ChatGPT in browser", "Open Windows app", "Open Codex in terminal", "Do nothing",
    ]);
    await click("Connect ChatGPT / Codex");
    assert.equal(await page.getByLabel("App to connect").inputValue(), "codex");
    await page.getByText(/same account you use in the desktop app/).waitFor();
    await page.getByText("Recommended", { exact: true }).waitFor();
    await page.getByText(/Only if you pay for API usage separately/).waitFor();
    await page.getByRole("button", { name: "Open Codex usage in Chrome" }).waitFor();
    await click("Open Codex sign-in");
    await page.getByText(/Finish signing in through the terminal/).waitFor();
    assert.equal((await get("api/state")).preferences.providers.codex.source, "local");
    fs.mkdirSync(codexHome, { recursive: true });
    fs.writeFileSync(path.join(codexHome, "auth.json"), JSON.stringify({
      tokens: { access_token: "fixture-only-credential" },
    }));
    await click("Check connection");
    await page.getByText("Saved terminal sign-in found.", { exact: true }).waitFor();
    await click("Use my Codex sign-in");
    await page.getByText(/Halo is tracking ChatGPT \/ Codex with your terminal sign-in/).waitFor();
    assert.ok(!(await page.locator("body").innerText()).includes("fixture-only-credential"));
    await nav("Widget");
    await widgetRow("codex").getByText("Connected", { exact: true }).waitFor();
    await nav("App library");
    const search = page.getByRole("searchbox", { name: "Find an app" });
    await search.fill("Midjourney");
    await option("Midjourney");
    await page.getByText("Opens the website for this app.", { exact: true }).waitFor();
    assert.equal(await page.getByLabel("Click action", { exact: true }).locator("[value=desktop]").count(), 0);
    await click("Connect Midjourney");
    await page.getByText("Shortcut only", { exact: true }).waitFor();
    await click("Add shortcut");
    await page.getByText("Midjourney shortcut added to your widget.", { exact: true }).waitFor();
    await nav("Widget");
    await widgetRow("midjourney").getByText("Shortcut", { exact: true }).waitFor();
    await nav("Connect apps");
    await page.getByText("Use a local usage file", { exact: true }).click();
    await page.getByText(/usage\\midjourney\.json/).waitFor();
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
    const imported = JSON.parse(fs.readFileSync(path.join(halo, "usage", "midjourney.json")));
    assert.equal(imported.limits[0].credits, 12.5);
    assert.equal(imported.limits[1].spend_minor, 199);
    assert.equal(imported.updated_at, sampledAt);
    assert.equal(imported.secrets, undefined);
    await nav("App library");
    await search.fill("cursor");
    assert.equal(await toggle("Cursor").isChecked(), false);
    await option("Cursor");
    assert.ok(await page.getByLabel("Click action").locator("[value=desktop]").count());
    await search.fill("QzX nonexistent");
    await page.getByText("No apps match your search.").waitFor();
    await search.fill("deepseek");
    await click("Connect DeepSeek API");
    const key = page.getByLabel("API key", { exact: true });
    await key.waitFor();
    assert.equal(await key.getAttribute("type"), "password");
    assert.equal(await chromeSetup.getAttribute("open"), null);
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
    await page.getByLabel("App to connect").selectOption("poe");
    assert.equal(await page.getByRole("link", { name: "Get an API key" }).getAttribute("href"), "https://poe.com/api/keys");
    const appToConnect = page.getByLabel("App to connect");
    await appToConnect.selectOption("codex");
    await click("Set up OpenAI API");
    await page.getByText(/organization Admin API key/).waitFor();
    assert.equal(await chromeSetup.getAttribute("open"), null);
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
    await nav("App library");
    await option("DeepSeek API");
    await page.getByRole("combobox", { name: "Usage source", exact: true }).selectOption("api");
    await page.locator("#app-list").getByText(/Add or replace your provider key in Connect apps/).waitFor();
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
    await page.locator("#app-list").getByText("Lab notes", { exact: true }).waitFor();
    await nav("Connect apps");
    assert.deepEqual(await picker.locator('optgroup[label="Your apps"] option').allTextContents(), ["Lab notes (Shortcut only)"]);
    await nav("App library");
    await option("Lab notes");
    await save();
    await click("Remove");
    await click("Discard changes");
    await page.getByText("Saved settings restored").waitFor();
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

    await page.setViewportSize({ width: 360, height: 800 });
    for (const section of ["Widget", "App library", "Connect apps"]) {
      await nav(section);
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, section);
    }
    await nav("Widget");
    for (const id of ["Claude", "ChatGPT / Codex", "Gemini", "DeepSeek API", "xAI API", "Midjourney", "Lab notes"]) {
      await toggle(id).click();
      await toggle(id).waitFor({ state: "hidden" });
    }
    await page.getByText(/Your widget is empty/).waitFor();
    await save();
    await page.reload();
    await heading("Connect your apps").waitFor();
    assert.equal(await welcome.getAttribute("hidden"), "");
    await nav("Widget");
    await page.getByText(/Your widget is empty/).waitFor();
    await stop();
    await nav("Connect apps");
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
