"use strict";

const $ = id => document.getElementById(id);
const catalogGroups = ["Chat and research", "Coding", "Build and create", "APIs and models", "Custom"];
const sourceLabels = {
  automatic: "Automatic", local: "Local CLI account", browser: "Signed-in Chrome tab",
  api: "API key", file: "Local usage file", shortcut: "Shortcut only",
};
const clickLabels = {
  automatic: "Automatic", browser: "Open in browser", desktop: "Open desktop app",
  cli: "Open CLI", none: "Do nothing",
};
const defaultColor = "#9CB4E8";
let prefs;
let revision;
let catalog;
let dirty = false;
let saving = false;
let activeOnly = false;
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
    const image = document.createElement("img");
    image.src = "logos/" + app.id + ".png";
    image.alt = "";
    image.loading = "lazy";
    icon.append(image);
  }
  return icon;
}

function accent(app) {
  return prefs.providers[app.id]?.color ?? app.color;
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
  if (app.desktop) actions.push("desktop");
  if (app.cli) actions.push("cli");
  actions.push("none");
  const sourceNote = make("p", "source-note");
  function describeSource(source) {
    if (source === "file") {
      sourceNote.textContent = "Reading file: %APPDATA%\\Halo\\usage\\" + app.id + ".json";
    } else if ((source === "api" || source === "automatic") && app.api_key) {
      sourceNote.textContent = "Uses " + app.api_key + " from your Windows environment.";
    } else {
      sourceNote.textContent = "";
    }
    sourceNote.hidden = !sourceNote.textContent;
  }
  const source = setting.source ?? (app.sources.includes("automatic") ? "automatic" : "shortcut");
  describeSource(source);
  row.append(
    field("Usage source", app.sources, sourceLabels, source, value => {
      settingsFor(app.id).source = value;
      describeSource(value);
    }),
    field("Click action", actions, clickLabels, setting.click ?? "automatic", value => { settingsFor(app.id).click = value; }),
    sourceNote,
  );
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
        $("add-custom").focus();
      }),
    );
    row.append(buttons);
  }
  return row;
}

function providerRow(app) {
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
    if (activeOnly && !toggle.checked) {
      renderApps();
      $("filter-active").focus();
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
  row.append(logo(app), make("span", "app-name", app.name), dot, options, toggle);
  item.append(row);
  if (expanded === app.id) item.append(providerOptions(app, dot));
  return item;
}

function renderApps() {
  const query = $("search").value.trim().toLowerCase();
  const entries = [...catalog, ...choicesForCustom()].filter(app =>
    (!activeOnly || prefs.visible.includes(app.id)) &&
    (!query || app.name.toLowerCase().includes(query) || app.id.includes(query)),
  );
  const list = $("app-list");
  list.replaceChildren();
  for (const group of catalogGroups) {
    const apps = entries.filter(app => app.group === group);
    if (!apps.length) continue;
    const rows = make("div", "group");
    rows.append(...apps.map(providerRow));
    list.append(make("h3", "section-title", group), rows);
  }
  if (!entries.length) list.append(make("p", "empty", query ? "No apps match your search." : "No apps on the widget."));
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
    while (Object.hasOwn(prefs.custom, id) || catalog.some(app => app.id === id)) id = base + "-" + suffix++;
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
  $("workspace").inert = true;
  status("Saving…");
  try {
    const data = await request("api/preferences", { revision, preferences: prefs });
    revision = data.revision;
    prefs = data.preferences;
    dirty = false;
    status("Saved to Halo");
  } catch (error) {
    status(error instanceof TypeError ? "Open Settings again from Halo to reconnect." : error.message, true);
  } finally {
    saving = false;
    $("save").disabled = !dirty;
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

async function load() {
  try {
    const data = await request("api/state");
    prefs = data.preferences;
    revision = data.revision;
    catalog = data.catalog;
    $("startup").checked = data.startup;
    for (const key of ["layout", "detail", "summary"]) {
      const input = $(key);
      input.value = prefs[key];
      input.addEventListener("change", () => {
        prefs[key] = input.value;
        updatePreview();
        changed();
      });
    }
    $("topmost").checked = prefs.topmost;
    $("topmost").addEventListener("change", event => {
      prefs.topmost = event.target.checked;
      changed();
    });
    $("workspace").hidden = false;
    updatePreview();
    renderApps();
  } catch {
    $("load-error").textContent = "Open Settings again from Halo to reconnect.";
    $("load-error").hidden = false;
  }
}

$("search").addEventListener("input", renderApps);
$("filter-all").addEventListener("click", () => applyFilter(false));
$("filter-active").addEventListener("click", () => applyFilter(true));
function applyFilter(onlyVisible) {
  activeOnly = onlyVisible;
  $("filter-all").setAttribute("aria-pressed", String(!activeOnly));
  $("filter-active").setAttribute("aria-pressed", String(activeOnly));
  renderApps();
}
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
