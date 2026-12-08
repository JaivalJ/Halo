"use strict";

const $ = id => document.getElementById(id);
const catalogGroups = ["Chat and research", "Coding", "Build and create", "APIs and models", "Custom"];
const sourceLabels = {
  automatic: "Automatic", local: "Local CLI account", browser: "Signed-in Chrome tab",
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
  const labels = app.id === "codex"
    ? { ...clickLabels, browser: "Open Codex in browser", cli: "Open Codex CLI" }
    : clickLabels;
  if (app.id === "codex") actions.push("chat");
  if (app.desktop) actions.push("desktop");
  if (app.cli) actions.push("cli");
  actions.push("none");
  const sourceNote = make("p", "source-note");
  const clickNote = make("p", "source-note click-note");
  function describeClick(action) {
    if (action === "automatic") {
      const resume = ["claude", "codex"].includes(app.id) ? "Returns to a finished terminal session when available. " : "";
      const launch = app.desktop
        ? "Opens the Windows app when available and uses the website if it can’t open the app."
        : "Opens the website for this app.";
      clickNote.textContent = resume + launch;
    } else if (action === "desktop") {
      clickNote.textContent = "Opens the installed Windows app.";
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
      sourceNote.textContent = "Uses " + app.api_key + " from your Windows environment.";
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
  if (app.sources.includes("browser")) return "Reads usage from your signed-in Chrome tab";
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
  switchView("setup");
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
  if (!app) {
    $("setup-chrome").hidden = true;
    box.append(make("p", "hint", "Choose an app to see how Halo can read its usage."));
    return;
  }
  const source = selectedSource(app);
  const browser = app.sources.includes("browser");
  const local = app.sources.includes("local");
  $("setup-chrome").hidden = !(source === "browser" || source === "automatic" && browser && !local);

  const methods = make("label", "field");
  const method = make("select", "");
  method.id = "setup-source";
  method.setAttribute("aria-label", "Usage source");
  for (const source of app.sources) method.add(new Option(sourceLabels[source], source));
  method.value = source;
  method.addEventListener("change", () => {
    settingsFor(app.id).source = method.value;
    changed();
    renderSetupView();
    $("setup-source").focus();
  });
  methods.append("Usage source", method);
  box.append(methods);

  const shown = prefs.visible.includes(app.id);
  if (!shown) {
    const add = button("primary", "Add to widget", () => {
      prefs.visible.push(app.id);
      changed();
      updatePreview();
      renderInstructions();
      renderSetup();
      $("setup-app").focus();
    });
    const enable = make("div", "connection-enable");
    enable.append(make("p", "hint", "Add " + app.name + " to show it on the widget, then save your changes."), add);
    box.append(enable);
  } else if (dirty) {
    box.append(make("p", "hint", "Save your widget changes to apply them."));
  }
  if (app.id === "codex") {
    box.append(make("p", "hint", "This tile shows the usage windows OpenAI reports for your ChatGPT account. Use Click action to choose which app, browser page, or CLI opens."));
  }
  const paths = make("ul", "connection-paths");
  if (source === "automatic" && local) {
    const order = app.id === "claude"
      ? "Automatic checks for a recent reading from Chrome, then tries your Claude Code sign-in."
      : "Automatic tries your Codex CLI sign-in first, then a reading from Chrome.";
    paths.append(make("li", "", order + " Choose Signed-in Chrome tab above for browser setup."));
  }
  if (!$("setup-chrome").hidden) {
    paths.append(make("li", "", "Chrome. Load Halo’s extension below, then open the usage page and sign in using that Chrome profile."));
  }
  if (source === "local" || (source === "automatic" && local)) {
    paths.append(make("li", "", "CLI. Open " + app.command + " in your terminal and sign in with the account you use in the desktop app. You can use the desktop app after signing in to the CLI. Halo reads the account’s allowance."));
  }
  if (app.api_key && (source === "api" || source === "automatic")) {
    paths.append(make("li", "", "API key. Create a key with " + app.name + ". In Windows, open Edit environment variables for your account and save it as " + app.api_key + ". Restart Halo to load the key."));
  }
  if (source === "shortcut") {
    paths.append(make("li", "", "Shortcut. Use the icon to open the app from your widget. To display usage, choose Local usage file and supply your own readings."));
  }
  if (source === "file") {
    const file = make("li", "", "Save a JSON reading to ");
    file.append(make("code", "", "%APPDATA%\\Halo\\usage\\" + app.id + ".json"), ". Choose Refresh now in Halo’s widget menu after updating the file.");
    file.append(make("pre", "usage-example", JSON.stringify({ limits: [{ label: "Weekly", used_percent: 25 }] }, null, 2)));
    paths.append(file);
  }
  box.append(paths);
}

function renderSetupView() {
  renderInstructions();
  if (!$("setup-chrome").hidden) {
    renderSetup();
    void checkConnection();
  }
}

function renderSetup() {
  const connection = lastReading(setup.checked_at);
  $("connection-status").textContent = connection
    ? "Last connection " + connection + " · Halo extension " + setup.chrome_version
    : "No connection check yet. Load or reload the Chrome extension, then check again.";
  $("extension-folder").value = setup.extension_folder ?? "";
  $("copy-folder").disabled = !setup.extension_present;
  $("extension-missing").hidden = setup.extension_present;
  const list = $("provider-readings");
  list.replaceChildren();
  for (const id of setupApp ? [setupApp] : prefs.visible) {
    const reading = setup.readings[id];
    const mode = prefs.providers[id]?.source ?? "automatic";
    if (!reading || (!setupApp && !["automatic", "browser"].includes(mode))) continue;
    const app = catalog.find(entry => entry.id === id);
    const row = make("div", "reading-row");
    const site = make("a", "provider-link", "Open " + (id === "codex" ? "Codex usage" : app.name));
    site.href = reading.url;
    site.target = "_blank";
    site.rel = "noopener noreferrer";
    const time = lastReading(reading.sampled_at);
    const recent = time && Date.now() / 1000 - reading.sampled_at < 3600;
    const note = make("span", "reading-note", time ? "Last reading " + time : "Waiting for a reading");
    note.dataset.recent = String(Boolean(recent));
    row.append(logo(app), site, note);
    list.append(row);
  }
  if (!list.childElementCount) list.append(make("p", "hint", "No apps on your widget are set to read usage from Chrome."));
}

async function checkConnection() {
  const check = $("check-connection");
  if (check.disabled) return;
  check.disabled = true;
  try {
    setup = await request("api/setup");
    renderSetup();
  } catch {
    $("connection-status").textContent = "Halo Settings disconnected. Right-click the Halo widget and choose Settings to reconnect.";
  } finally {
    check.disabled = false;
  }
}

function switchView(next, focus = true) {
  if (!prefs) return;
  view = next;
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
$("check-connection").addEventListener("click", checkConnection);
$("setup-app").addEventListener("change", event => {
  setupApp = event.target.value;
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
  if (document.visibilityState === "visible") fetch("api/ping").catch(() => {});
}, 25_000);
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") {
    fetch("api/ping").catch(() => status("Open Settings again from Halo to reconnect.", true));
  }
});
void load();
