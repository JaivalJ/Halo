"use strict";

const $ = id => document.getElementById(id);
const catalogGroups = ["Chat and research", "Coding", "Build and create", "APIs and models", "Custom"];
const sourceLabels = {
  automatic: "Automatic", local: "Local CLI account", browser: "Chrome extension",
  api: "API key", file: "Local usage file", shortcut: "Shortcut only",
};
const clickLabels = {
  automatic: "Automatic", browser: "Open in browser", desktop: "Open Windows app", chat: "Open ChatGPT in browser",
  cli: "Open CLI", none: "Do nothing",
};
const defaultColor = "#9CB4E8";
let prefs;
let revision;
let catalog;
let dirty = false;
let saving = false;
let view;
let setup;
let setupApp = "";
let extensionState = "checking";
let probingExtension = false;
let expanded;
let editing;

function make(tag, className, text) {
  const node = document.createElement(tag);
  node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function button(className, label, action) {
  const node = make("button", className, label);
  node.type = "button";
  node.addEventListener("click", action);
  return node;
}

function status(text, error = false) {
  $("save-status").textContent = text;
  $("save-status").dataset.error = String(error);
}

function changed() {
  dirty = true;
  $("save").disabled = saving;
  $("discard").hidden = false;
  status("Unsaved changes");
}

function settingsFor(id) {
  if (!Object.hasOwn(prefs.providers, id)) prefs.providers[id] = { source: "automatic", click: "automatic", color: null };
  return prefs.providers[id];
}

function choicesForCustom() {
  return Object.entries(prefs.custom).map(([id, provider]) => ({
    id, name: provider.name, group: "Custom", color: defaultColor, sources: ["file", "shortcut"],
  }));
}

function logo(app) {
  const icon = make("span", "logo");
  if (app.group === "Custom") {
    icon.textContent = app.name.charAt(0).toUpperCase();
  } else {
    const image = make("span", "brand-art");
    image.style.setProperty("--brand-index", -app.logo);
    icon.append(image);
  }
  return icon;
}

function accent(app) {
  return prefs.providers[app.id]?.color ?? app.color;
}

function selectedSource(app) {
  const source = prefs.providers[app.id]?.source;
  if (app.sources.includes(source)) return source;
  return app.sources.includes("automatic") ? "automatic" : "shortcut";
}

function updatePreview() {
  const pill = $("preview-pill");
  pill.className = "preview-pill " + prefs.layout;
  pill.replaceChildren();
  const all = new Map([...catalog, ...choicesForCustom()].map(app => [app.id, app]));
  for (const id of prefs.visible) {
    const app = all.get(id);
    if (!app) continue;
    const tile = make("div", "preview-tile");
    tile.dataset.app = id;
    tile.title = app.name;
    const ring = make("span", "preview-ring");
    ring.style.setProperty("--app-color", accent(app));
    ring.append(logo(app));
    tile.append(ring, make("span", "preview-name", app.name));
    pill.append(tile);
  }
  if (!pill.childElementCount) pill.append(make("span", "preview-empty", "No apps on the widget"));
  const count = prefs.visible.length;
  $("visible-summary").textContent = count + (count === 1 ? " app" : " apps");
}

function field(labelText, choices, labels, current, change) {
  const label = make("label", "field");
  const select = document.createElement("select");
  select.setAttribute("aria-label", labelText);
  for (const key of choices) select.add(new Option(labels[key], key));
  select.value = choices.includes(current) ? current : choices.at(-1);
  select.addEventListener("change", () => {
    change(select.value);
    changed();
  });
  label.append(labelText, select);
  return label;
}

function providerOptions(app, dot) {
  const row = make("div", "app-extra");
  row.id = "options-" + app.id;
  const setting = prefs.providers[app.id] ?? {};
  const actions = ["automatic", "browser"];
  const labels = { ...clickLabels };
  if (app.id === "codex") {
    labels.browser = "Open Codex in browser";
    labels.cli = "Open Codex CLI";
  }
  if (app.id === "perplexity") {
    labels["perplexity-app"] = "Open Perplexity desktop app";
    labels.desktop = "Open Comet";
    actions.push("perplexity-app");
  }
  if (app.id === "codex") actions.push("chat");
  if (app.desktop) actions.push("desktop");
  if (app.cli) actions.push("cli");
  actions.push("none");
  const sourceNote = make("p", "source-note");
  const clickNote = make("p", "source-note click-note");
  function describeClick(action) {
    if (action === "automatic") {
      if (app.id === "perplexity") {
        clickNote.textContent = "Opens Perplexity desktop when installed. If it’s unavailable, Halo tries Comet and then the website.";
        return;
      }
      const resume = ["claude", "codex"].includes(app.id) ? "Returns to a finished terminal session when available. " : "";
      const launch = app.desktop
        ? "Opens the Windows app when available and uses the website if it can’t open the app."
        : "Opens the website for this app.";
      clickNote.textContent = resume + launch;
    } else if (action === "perplexity-app") {
      clickNote.textContent = "Opens the official Perplexity desktop app from Microsoft Store.";
    } else if (action === "desktop") {
      clickNote.textContent = app.id === "perplexity" ? "Opens the installed Comet browser." : "Opens the installed Windows app.";
    } else if (action === "cli") {
      clickNote.textContent = "Starts the app’s command-line tool in a terminal.";
    } else if (action === "none") {
      clickNote.textContent = "Disables click-to-open. Hover to see usage.";
    } else {
      clickNote.textContent = "Opens the selected page in your default browser.";
    }
  }
  function describeSource(source) {
    if (source === "file") {
      sourceNote.textContent = "Reading file: %APPDATA%\\Halo\\usage\\" + app.id + ".json";
    } else if ((source === "api" || source === "automatic") && app.api_key) {
      sourceNote.textContent = "Add or replace your provider key in Usage setup.";
    } else if (source === "browser" || (source === "automatic" && app.sources.includes("browser"))) {
      sourceNote.textContent = "Halo’s extension reads usage from your signed-in Chrome tab. See Usage setup for instructions.";
      if (source === "automatic" && app.id === "claude") sourceNote.textContent += " Halo can fall back to the local Claude Code account.";
      if (source === "automatic" && app.id === "codex") sourceNote.textContent = "Uses your Codex CLI sign-in first, followed by a reading from signed-in Chrome when available.";
    } else if (source === "local") {
      sourceNote.textContent = "Sign in through the app’s CLI on this PC.";
    } else if (source === "shortcut") {
      sourceNote.textContent = "Shows the app icon without usage limits.";
    } else {
      sourceNote.textContent = "";
    }
    sourceNote.hidden = !sourceNote.textContent;
  }
  const source = selectedSource(app);
  const click = actions.includes(setting.click) ? setting.click : "automatic";
  describeSource(source);
  describeClick(click);
  const usageField = field("Usage source", app.sources, sourceLabels, source, value => {
    settingsFor(app.id).source = value;
    describeSource(value);
    if (view === "widget") dot.closest(".app-row").querySelector(".app-source").textContent = sourceLabels[value];
  });
  const clickField = field("Click action", actions, labels, click, value => {
    settingsFor(app.id).click = value;
    describeClick(value);
  });
  sourceNote.id = "source-help-" + app.id;
  clickNote.id = "click-help-" + app.id;
  usageField.querySelector("select").setAttribute("aria-describedby", sourceNote.id);
  clickField.querySelector("select").setAttribute("aria-describedby", clickNote.id);
  const usageControl = make("div", "");
  usageControl.append(usageField, sourceNote);
  const clickControl = make("div", "");
  clickControl.append(clickField, clickNote);
  row.append(usageControl, clickControl);
  const colorRow = make("span", "color-actions");
  const color = document.createElement("input");
  color.type = "color";
  color.setAttribute("aria-label", "Accent color for " + app.name);
  color.value = accent(app);
  const reset = button("secondary", "Use default", () => {
    settingsFor(app.id).color = null;
    color.value = app.color;
    renderColor();
  });
  reset.disabled = !setting.color;
  function renderColor() {
    reset.disabled = !settingsFor(app.id).color;
    dot.style.setProperty("--app-color", accent(app));
    $("preview-pill").querySelector('[data-app="' + CSS.escape(app.id) + '"] .preview-ring')
      ?.style.setProperty("--app-color", accent(app));
    changed();
  }
  color.addEventListener("input", () => {
    settingsFor(app.id).color = color.value;
    renderColor();
  });
  colorRow.append(color, reset);
  const colors = make("div", "field");
  colors.append("Accent color", colorRow);
  row.append(colors);
  if (app.group === "Custom") {
    const buttons = make("div", "custom-actions");
    buttons.append(
      button("secondary", "Edit app", () => openCustom(app.id)),
      button("secondary remove", "Remove", () => {
        delete prefs.custom[app.id];
        delete prefs.providers[app.id];
        prefs.visible = prefs.visible.filter(id => id !== app.id);
        expanded = undefined;
        changed();
        updatePreview();
        renderApps();
        $(view === "library" ? "add-custom" : "apps-title").focus();
      }),
    );
    row.append(buttons);
  }
  if (view === "widget") {
    row.append(button("secondary connect-option", "Connection instructions", () => openConnection(app.id)));
  }
  return row;
}

function moveApp(id, distance) {
  const index = prefs.visible.indexOf(id);
  const target = index + distance;
  const other = prefs.visible[target];
  if (!other) return;
  prefs.visible[index] = other;
  prefs.visible[target] = id;
  changed();
  updatePreview();
  renderApps();
  const order = $("order-" + id + "-" + distance);
  (order.disabled ? $("order-" + id + "-" + -distance) : order).focus();
}

function providerRow(app, index) {
  const item = make("div", "app");
  const row = make("div", "app-row");
  const dot = make("span", "color-dot");
  dot.style.setProperty("--app-color", accent(app));
  dot.title = "Accent color";
  const toggle = make("input", "switch");
  toggle.type = "checkbox";
  toggle.setAttribute("role", "switch");
  toggle.setAttribute("aria-label", "Show " + app.name + " on the widget");
  toggle.checked = prefs.visible.includes(app.id);
  toggle.addEventListener("change", () => {
    prefs.visible = toggle.checked ? [...prefs.visible, app.id] : prefs.visible.filter(id => id !== app.id);
    changed();
    updatePreview();
    if (view === "widget" && !toggle.checked) {
      const neighbor = prefs.visible[index] ?? prefs.visible.at(-1);
      renderApps();
      ($("button-" + neighbor) ?? $("apps-title")).focus();
    }
  });
  const options = button("app-open", "Options", () => {
    expanded = expanded === app.id ? undefined : app.id;
    renderApps();
    document.getElementById("button-" + app.id)?.focus();
  });
  options.id = "button-" + app.id;
  options.setAttribute("aria-label", "Options for " + app.name);
  options.setAttribute("aria-expanded", String(expanded === app.id));
  if (expanded === app.id) options.setAttribute("aria-controls", "options-" + app.id);
  const label = make("div", "app-label");
  const source = selectedSource(app);
  label.append(make("span", "app-name", app.name), make("span", "app-source",
    view === "library" ? availability(app) : sourceLabels[source]));
  row.append(logo(app), label, dot);
  if (view === "library") {
    const setup = button("app-open setup-open", "Usage setup", () => openConnection(app.id));
    setup.setAttribute("aria-label", "Usage setup for " + app.name);
    row.append(setup);
  }
  row.append(options);
  if (Number.isInteger(index)) {
    const order = make("div", "order-buttons");
    for (const [distance, symbol, direction, boundary] of [
      [-1, "↑", "up", 0], [1, "↓", "down", prefs.visible.length - 1],
    ]) {
      const move = button("icon-button", symbol, () => moveApp(app.id, distance));
      move.id = "order-" + app.id + "-" + distance;
      move.setAttribute("aria-label", "Move " + app.name + " " + direction);
      move.title = "Move " + direction;
      move.disabled = index === boundary;
      order.append(move);
    }
    row.append(order);
  }
  row.append(toggle);
  item.append(row);
  if (expanded === app.id) item.append(providerOptions(app, dot));
  return item;
}

function availability(app) {
  if (app.sources.includes("local")) return "Tracks usage through CLI or Chrome";
  if (app.sources.includes("browser")) return "Tracks usage with the Chrome extension";
  if (app.sources.includes("api")) return "Reads usage with an API key";
  return "Website shortcut · optional usage file";
}

function renderApps() {
  const all = [...catalog, ...choicesForCustom()];
  if (view === "widget") {
    const list = $("widget-list");
    const apps = new Map(all.map(app => [app.id, app]));
    const entries = prefs.visible.map(id => apps.get(id));
    list.replaceChildren();
    if (!entries.length) {
      list.append(make("p", "empty", "Your widget is empty. Turn on an app in the App library to get started."));
      return;
    }
    const rows = make("div", "group widget-group");
    rows.append(...entries.map(providerRow));
    list.append(rows);
    return;
  }
  const query = $("search").value.trim().toLowerCase();
  const entries = all.filter(app =>
    (!query || app.name.toLowerCase().includes(query) || app.id.includes(query)),
  );
  const list = $("app-list");
  list.replaceChildren();
  for (const group of catalogGroups) {
    const apps = entries.filter(app => app.group === group);
    if (!apps.length) continue;
    const rows = make("div", "group");
    rows.append(...apps.map(app => providerRow(app)));
    list.append(make("h3", "section-title", group), rows);
  }
  if (!entries.length) list.append(make("p", "empty", "No apps match your search."));
}

function lastReading(seconds) {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  return new Date(seconds * 1000).toLocaleString([], {dateStyle: "medium", timeStyle: "short"});
}

function openConnection(id) {
  setupApp = id;
  $("setup-result").textContent = "";
  switchView("setup");
}

function connectionCard(title, description) {
  const card = make("section", "setup-method");
  card.append(make("h3", "", title), make("p", "hint", description));
  return card;
}

function connectionLink(label, url) {
  const link = make("a", "provider-link", label);
  link.href = url;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  return link;
}

function connectionButton(label, app, method, secondary = false) {
  return button(secondary ? "secondary" : "primary", label, () => connectApp(app, method));
}

function lastBrowserSignal() {
  return Math.max(setup.checked_at ?? 0, ...Object.values(setup.readings).map(reading => reading.sampled_at ?? 0));
}

async function checkCurrentChromeProfile() {
  if (view !== "setup" || !setup.readings[setupApp] || probingExtension) return;
  probingExtension = true;
  const runtime = globalThis.chrome?.runtime;
  const isChrome = /Chrome\//.test(navigator.userAgent) && !/(Edg|OPR)\//.test(navigator.userAgent);
  const installed = typeof runtime?.sendMessage === "function" && await new Promise(resolve => {
    const timer = setTimeout(() => resolve(false), 2000);
    try {
      runtime.sendMessage(setup.extension_id, { type: "halo-settings-check" }, reply => {
        clearTimeout(timer);
        resolve(!runtime.lastError && reply?.installed === true);
      });
    } catch {
      clearTimeout(timer);
      resolve(false);
    }
  });
  extensionState = installed ? "installed" : isChrome ? "missing" : "other-browser";
  probingExtension = false;
  if (view === "setup") renderSetup();
}

function renderInstructions() {
  const select = $("setup-app");
  select.replaceChildren(new Option("Choose an app…", ""));
  const entries = [...catalog, ...choicesForCustom()];
  for (const group of catalogGroups) {
    const options = entries.filter(app => app.group === group);
    if (!options.length) continue;
    const section = document.createElement("optgroup");
    section.label = group;
    for (const app of options) section.append(new Option(app.name, app.id));
    select.append(section);
  }
  const app = entries.find(item => item.id === setupApp);
  select.value = app?.id ?? "";
  const box = $("app-instructions");
  box.replaceChildren();
  const extension = $("setup-chrome");
  extension.hidden = true;
  if (!app) {
    box.append(make("p", "hint", "Start with the AI you use. Halo will show the sign-in step for that app."));
    return;
  }
  if (!prefs.visible.includes(app.id)) box.append(make("p", "hint", "Starting tracking adds " + app.name + " to your widget."));

  const reading = setup.readings[app.id];
  if (reading) {
    const site = app.id === "codex" ? "Codex usage" : app.name;
    const description = app.id === "perplexity"
      ? "Use your Perplexity account in Chrome to read the limits available on its website. You can keep working in Comet or the desktop app."
      : "Sign in to " + app.name + " in Chrome. The Halo extension reads usage from that page and sends it to your widget.";
    const card = connectionCard("Use Chrome", description);
    const heading = make("div", "chrome-method-heading");
    const title = card.firstElementChild;
    title.replaceWith(heading);
    const extensionWarning = make("span", "chrome-profile-warning");
    extensionWarning.id = "chrome-profile-warning";
    extensionWarning.setAttribute("role", "status");
    heading.append(title, extensionWarning);
    const prerequisite = make("div", "chrome-prerequisite");
    prerequisite.id = "chrome-prerequisite";
    prerequisite.append(make("p", "hint", "First, install the Halo extension in the Chrome profile you use to sign in."),
      button("secondary", "Show extension install steps", () => {
        extension.open = true;
        extension.querySelector("summary").focus({ preventScroll: true });
        extension.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
      }));
    const state = make("p", "reading-note");
    state.id = "browser-reading";
    const actions = make("div", "setup-actions");
    const address = make("input", "usage-address");
    address.readOnly = true;
    address.hidden = true;
    address.value = reading.url;
    address.setAttribute("aria-label", "Usage page address");
    const copy = button("secondary", "Copy usage page", async () => {
      try {
        await navigator.clipboard.writeText(address.value);
        $("setup-result").textContent = "Usage page copied. Paste it in the Chrome profile with Halo’s extension.";
      } catch {
        address.hidden = false;
        address.focus();
        address.select();
      }
    });
    actions.append(connectionButton("Open " + site + " in Chrome", app, "browser"), copy);
    card.append(prerequisite, state, actions, address);
    box.append(card);
    extension.hidden = false;
    extension.open = extensionState !== "installed";
  }

  const cli = setup.cli[app.id];
  if (cli) {
    const cliName = app.id === "claude" ? "Claude Code" : "Codex CLI";
    const card = connectionCard("Use " + cliName, "Sign in with the same account you use in the desktop app. Halo reads the account’s usage through the CLI sign-in.");
    const state = make("p", "reading-note");
    state.id = "cli-reading";
    const actions = make("div", "setup-actions");
    const connect = connectionButton("Open " + cliName + " sign-in", app, "local", Boolean(reading));
    connect.id = "cli-connect";
    const install = app.id === "claude" ? "https://code.claude.com/docs/en/setup" : "https://learn.chatgpt.com/docs/cli";
    actions.append(connect, connectionLink("Install " + cliName, install), make("code", "", cli.command));
    card.append(state, actions);
    box.append(card);
  }

  if (app.api_key) {
    const card = connectionCard("Connect " + app.name,
      (app.api_note || "Get an API key from your provider account and paste it here.") + " Windows protects the key on this PC.");
    const state = make("p", "reading-note");
    state.id = "api-reading";
    const form = make("form", "setup-key");
    const key = make("input", "");
    key.id = "setup-key";
    key.type = "password";
    key.autocomplete = "off";
    key.spellcheck = false;
    key.maxLength = 2048;
    const label = make("label", "field", "API key");
    label.htmlFor = key.id;
    label.append(key);
    form.append(label);
    let accountId;
    if (app.api_account_id) {
      accountId = make("input", "");
      accountId.id = "setup-account-id";
      accountId.maxLength = 80;
      accountId.autocomplete = "off";
      accountId.spellcheck = false;
      const accountLabel = make("label", "field", app.api_account_id);
      accountLabel.htmlFor = accountId.id;
      accountLabel.append(accountId);
      form.append(accountLabel);
    }
    const actions = make("div", "setup-actions");
    if (app.key_page || app.url) actions.append(connectionLink("Get an API key", app.key_page || app.url));
    const connect = make("button", "primary", "Connect with API key");
    connect.type = "submit";
    actions.append(connect);
    form.append(actions);
    form.addEventListener("submit", async event => {
      event.preventDefault();
      if (await connectApp(app, "api", key.value.trim() || undefined, accountId?.value.trim())) {
        key.value = "";
        if (accountId) accountId.value = "";
      }
    });
    card.append(state, form);
    box.append(card);
  }

  if (app.related_api) {
    const service = catalog.find(item => item.id === app.related_api);
    if (service) {
      const card = connectionCard("Developer API usage", "The developer account has its own billing and usage. You can display it alongside " + app.name + ".");
      card.append(button("secondary", "Set up " + service.name, () => openConnection(service.id)));
      box.append(card);
    }
  }

  if (!reading && !cli && !app.api_key) {
    const card = connectionCard("Shortcut only", "Halo can open " + app.name + " from the widget. Automatic usage tracking is unavailable for this app.");
    card.append(connectionButton("Add shortcut", app, "shortcut"));
    box.append(card);
  }

  const manual = make("details", "setup-manual");
  const file = make("p", "hint", "A local script or a usage exporter can write the latest readings to ");
  file.append(make("code", "", "%APPDATA%\\Halo\\usage\\" + app.id + ".json"), ".");
  const input = make("input", "");
  input.type = "file";
  input.accept = ".json,application/json";
  input.id = "usage-import";
  const fileLabel = make("label", "field", "Import a JSON reading");
  fileLabel.htmlFor = input.id;
  fileLabel.append(input);
  const importReading = button("secondary", "Import reading", async () => {
    const selected = input.files[0];
    const result = $("setup-result");
    if (!selected || selected.size > 32768) {
      result.textContent = "Choose a JSON file under 32 KB.";
      return;
    }
    let reading;
    try {
      reading = JSON.parse(await selected.text());
    } catch {
      result.textContent = "Halo couldn’t read the selected JSON file.";
      return;
    }
    if (await connectApp(app, "file", undefined, undefined, reading)) input.value = "";
  });
  const actions = make("div", "setup-actions");
  actions.append(importReading, connectionButton("Use the script’s file", app, "file", true));
  manual.append(make("summary", "", "Use a local usage file"), file,
    make("pre", "usage-example", JSON.stringify({ limits: [{ label: "Weekly", used_percent: 25 }] }, null, 2)),
    fileLabel, actions);
  box.append(manual);

  if (reading || cli || app.api_key) {
    box.append(button("secondary", "Check connection", () => checkConnection(true)));
  }
}

function renderSetupView() {
  renderInstructions();
  renderSetup();
  if (setupApp) void checkConnection();
}

function renderSetup() {
  const connection = lastReading(setup.checked_at);
  const browserSample = lastReading(lastBrowserSignal());
  $("connection-status").textContent = connection
    ? "Halo last heard from the extension on this PC at " + connection + "."
    : browserSample ? "Halo last received browser usage on " + browserSample + "."
      : "Halo is waiting for the first signal from the Chrome extension.";
  const prerequisite = $("chrome-prerequisite");
  const warning = $("chrome-profile-warning");
  if (warning) {
    const warnings = {
      checking: "Checking this browser profile…",
      missing: "Halo extension not detected in this Chrome profile",
      "other-browser": "Open these settings in Chrome to check the extension",
    };
    warning.textContent = warnings[extensionState] ?? "";
    warning.hidden = extensionState === "installed";
    const showInstructions = extensionState === "missing" || extensionState === "other-browser";
    prerequisite.hidden = !showInstructions;
    if (showInstructions) $("setup-chrome").open = true;
  }
  $("extension-folder").value = setup.extension_folder ?? "";
  $("copy-folder").disabled = !setup.extension_present;
  $("extension-missing").hidden = setup.extension_present;
  const browser = $("browser-reading");
  if (browser) {
    const sampled = setup.readings[setupApp]?.sampled_at;
    const time = lastReading(sampled);
    browser.textContent = time ? "Last reading from Chrome " + time : "Waiting for the first reading from Chrome.";
    browser.dataset.recent = String(Boolean(time && Date.now() / 1000 - sampled < 86400));
  }
  const cli = $("cli-reading");
  if (cli) {
    const ready = setup.cli[setupApp]?.signed_in;
    cli.textContent = ready ? "Saved CLI sign-in found." : "Halo is waiting for a local CLI sign-in.";
    cli.dataset.recent = String(Boolean(ready));
    const name = setupApp === "claude" ? "Claude Code" : "Codex CLI";
    $("cli-connect").textContent = ready ? "Use my " + name + " sign-in" : "Open " + name + " sign-in";
  }
  const api = $("api-reading");
  if (api) {
    const ready = setup.api[setupApp];
    api.textContent = ready ? "API key available to Halo." : "Halo is waiting for the API key.";
    api.dataset.recent = String(Boolean(ready));
  }
}

let checkingConnection = false;
async function checkConnection(refresh = false) {
  void checkCurrentChromeProfile();
  if (checkingConnection) return;
  checkingConnection = true;
  try {
    setup = refresh ? await request("api/check-usage", { id: setupApp }) : await request("api/setup");
    renderSetup();
  } catch {
    $("setup-result").textContent = "Halo Settings disconnected. Right-click the Halo widget and choose Settings to reconnect.";
  } finally {
    checkingConnection = false;
  }
}

window.addEventListener("focus", () => { void checkCurrentChromeProfile(); });

async function connectApp(app, method, key, accountId, reading) {
  if (saving) return false;
  saving = true;
  $("workspace").inert = true;
  $("save").disabled = true;
  $("discard").disabled = true;
  const result = $("setup-result");
  try {
    const data = await request("api/connect", { id: app.id, method, revision, key, account_id: accountId, reading });
    revision = data.revision;
    if (dirty) {
      if (!prefs.visible.includes(app.id)) prefs.visible.push(app.id);
      settingsFor(app.id).source = method;
    } else {
      prefs = data.preferences;
    }
    updatePreview();
    if (method === "browser") {
      result.textContent = data.opened
        ? "Sign in to " + app.name + " in the Chrome tab. Come back here to check for a reading."
        : "Chrome couldn’t open. Copy the usage page and paste it in the Chrome profile with Halo’s extension.";
    } else if (method === "local") {
      result.textContent = data.opened
        ? "Finish signing in through the terminal, then click Check connection."
        : data.opened === false ? "Open the terminal and run " + setup.cli[app.id].command + " to sign in."
          : "Halo is tracking " + app.name + " with your CLI sign-in.";
    } else if (method === "api") {
      result.textContent = "Halo is using your API key to check " + app.name + " usage.";
    } else if (method === "file") {
      result.textContent = reading ? "Reading imported. Halo will display it in the widget."
        : "Halo will read usage from the file shown above.";
    } else {
      result.textContent = app.name + " shortcut added to your widget.";
    }
    void checkConnection();
    return true;
  } catch (error) {
    result.textContent = error.message;
    return false;
  } finally {
    saving = false;
    $("workspace").inert = false;
    $("save").disabled = !dirty;
    $("discard").disabled = false;
  }
}

function switchView(next, focus = true) {
  if (!prefs) return;
  view = next;
  $("save-controls").hidden = view === "setup" && !dirty;
  expanded = undefined;
  $("app-list").replaceChildren();
  $("widget-list").replaceChildren();
  for (const section of ["widget", "library", "setup"]) $("view-" + section).hidden = section !== view;
  for (const tab of document.querySelectorAll(".navigation button")) {
    if (tab.dataset.view === view) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }
  if (view === "setup") {
    renderSetupView();
  } else {
    renderApps();
  }
  if (focus) {
    window.scrollTo(0, 0);
    $("view-" + view).querySelector("h1").focus();
  }
}

function openCustom(id) {
  editing = id;
  $("custom-title").textContent = id ? "Edit custom app" : "Add custom app";
  $("custom-name").value = id ? prefs.custom[id].name : "";
  $("custom-url").value = id ? prefs.custom[id].url : "";
  $("custom-name").setCustomValidity("");
  $("custom-url").setCustomValidity("");
  $("custom-dialog").showModal();
}

function saveCustom(event) {
  event.preventDefault();
  const name = $("custom-name").value.trim();
  const url = $("custom-url").value.trim();
  if (!name || /[\u0000-\u001f\u007f]/u.test(name)) {
    $("custom-name").setCustomValidity("Enter an app name.");
    $("custom-name").reportValidity();
    return;
  }
  if (!/^https?:\/\/[^/\s\\"]+/.test(url) || /[\s\\"]/.test(url)) {
    $("custom-url").setCustomValidity("Use an http:// or https:// address.");
    $("custom-url").reportValidity();
    return;
  }
  let id = editing;
  if (!id) {
    const base = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 23) || "custom-app";
    id = base;
    let suffix = 2;
    while (id === "chatgpt" || Object.hasOwn(prefs.custom, id) || catalog.some(app => app.id === id)) id = base + "-" + suffix++;
    prefs.visible.push(id);
  }
  prefs.custom[id] = { name, url };
  expanded = id;
  $("search").value = "";
  $("custom-dialog").close();
  changed();
  updatePreview();
  renderApps();
  document.getElementById("button-" + id)?.focus();
}

async function request(route, body) {
  const response = await fetch(route, body === undefined ? {} : {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const data = await response.json();
  if (!response.ok) throw new Error(data.error ?? "Halo could not save the change.");
  return data;
}

async function save() {
  if (saving || !dirty) return;
  saving = true;
  $("save").disabled = true;
  $("discard").disabled = true;
  $("workspace").inert = true;
  status("Saving…");
  try {
    const data = await request("api/preferences", { revision, preferences: prefs });
    revision = data.revision;
    prefs = data.preferences;
    dirty = false;
    $("discard").hidden = true;
    $("save-controls").hidden = view === "setup";
    status("Saved to Halo");
    updatePreview();
    if (view === "setup") {
      renderInstructions();
      renderSetup();
    } else {
      renderApps();
    }
  } catch (error) {
    status(error instanceof TypeError ? "Open Settings again from Halo to reconnect." : error.message, true);
  } finally {
    saving = false;
    $("save").disabled = !dirty;
    $("discard").disabled = false;
    $("workspace").inert = false;
  }
}

async function saveStartup() {
  const input = $("startup");
  input.disabled = true;
  const enabled = input.checked;
  try {
    const result = await request("api/startup", { enabled });
    input.checked = result.startup;
    if (!dirty) status("Startup setting saved");
  } catch (error) {
    input.checked = !enabled;
    status(error.message, true);
  } finally {
    input.disabled = false;
  }
}

async function load(reload = false) {
  try {
    const data = await request("api/state");
    prefs = data.preferences;
    revision = data.revision;
    catalog = data.catalog;
    setup = data.setup;
    dirty = false;
    $("save").disabled = true;
    $("discard").hidden = true;
    $("load-error").hidden = true;
    status(reload ? "Saved settings restored" : "");
    $("startup").checked = data.startup;
    for (const key of ["layout", "detail", "summary"]) $(key).value = prefs[key];
    $("topmost").checked = prefs.topmost;
    $("workspace").hidden = false;
    updatePreview();
    switchView(view ?? (data.first_run ? "setup" : "widget"), reload);
  } catch {
    $("load-error").textContent = "Open Settings again from Halo to reconnect.";
    $("load-error").hidden = false;
  }
}

$("search").addEventListener("input", () => {
  if (view === "library") renderApps();
});
for (const control of document.querySelectorAll("[data-view]")) {
  control.addEventListener("click", () => switchView(control.dataset.view));
}
for (const control of document.querySelectorAll("[data-copy]")) {
  control.addEventListener("click", async () => {
    const input = $(control.dataset.copy);
    try {
      await navigator.clipboard.writeText(input.value);
      status("Copied to clipboard");
    } catch {
      input.focus();
      input.select();
      status("Press Ctrl+C to copy");
    }
  });
}
for (const key of ["layout", "detail", "summary"]) {
  $(key).addEventListener("change", event => {
    prefs[key] = event.target.value;
    updatePreview();
    changed();
  });
}
$("topmost").addEventListener("change", event => {
  prefs.topmost = event.target.checked;
  changed();
});
$("setup-app").addEventListener("change", event => {
  setupApp = event.target.value;
  $("setup-result").textContent = "";
  renderSetupView();
  $("setup-app").focus();
});
$("discard").addEventListener("click", () => load(true));
$("add-custom").addEventListener("click", () => openCustom());
$("cancel-custom").addEventListener("click", () => $("custom-dialog").close());
$("custom-form").addEventListener("submit", saveCustom);
$("custom-name").addEventListener("input", event => event.target.setCustomValidity(""));
$("custom-url").addEventListener("input", event => event.target.setCustomValidity(""));
$("save").addEventListener("click", save);
$("startup").addEventListener("change", saveStartup);
window.addEventListener("beforeunload", event => {
  if (dirty) {
    event.preventDefault();
    event.returnValue = true;
  }
});
setInterval(() => {
  if (document.visibilityState !== "visible") return;
  if (view === "setup" && setupApp) void checkConnection();
  else fetch("api/ping").catch(() => {});
}, 25_000);
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") {
    if (view === "setup" && setupApp) void checkConnection();
    else fetch("api/ping").catch(() => status("Open Settings again from Halo to reconnect.", true));
  }
});
void load();
