"use strict";

const $ = id => document.getElementById(id);
const catalogGroups = [
  ["Chat assistants", ["codex", "claude", "gemini", "perplexity", "copilot", "grok", "deepseek", "le-chat", "meta-ai", "kimi", "qwen", "poe", "notebooklm", "you", "muse"]],
  ["Coding tools", ["cursor", "github-copilot", "windsurf", "kimi-code", "zai", "minimax", "antigravity", "kiro", "opencode", "cline", "replit", "ollama", "lovable", "bolt", "v0"]],
  ["Image, video and voice", ["midjourney", "runway", "elevenlabs"]],
  ["Developer APIs", []],
  ["Your apps", []],
];
const sourceLabels = {
  automatic: "Automatic", local: "Command-line (terminal) account", browser: "Chrome extension",
  api: "API key", file: "Local usage file", shortcut: "Shortcut only",
};
const clickLabels = {
  automatic: "Automatic", browser: "Open in browser", desktop: "Open Windows app", chat: "Open ChatGPT in browser",
  cli: "Open in terminal", none: "Do nothing",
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
let extensionProfile;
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

async function copyAddress(input) {
  try {
    await navigator.clipboard.writeText(input.value);
    status("Copied to clipboard");
  } catch {
    input.closest("details").open = true;
    input.focus();
    input.select();
    status("Press Ctrl+C to copy");
  }
}

function changed() {
  dirty = true;
  $("save-controls").hidden = false;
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

function groupedApps(entries) {
  const byId = new Map(entries.map(app => [app.id, app]));
  return catalogGroups.map(([label, order]) => {
    const apps = order.map(id => byId.get(id)).filter(Boolean);
    if (label === "Developer APIs") apps.push(...entries.filter(app => app.group === "APIs and models"));
    if (label === "Your apps") apps.push(...entries.filter(app => app.group === "Custom"));
    return [label, apps];
  });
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

function updateWidgetConnection(app, row) {
  const source = selectedSource(app);
  const automatic = source === "automatic";
  const sampled = (automatic || source === "browser") && setup.readings[app.id]?.sampled_at;
  const signedIn = (automatic || source === "local") && setup.cli[app.id]?.signed_in;
  const hasKey = (automatic || source === "api") && setup.api[app.id];
  const connected = Boolean(sampled || signedIn || hasKey);
  const syncError = (automatic || source === "browser") && setup.readings[app.id]?.sync_error;
  const status = row.querySelector(".app-source");
  const text = syncError || (sampled ? "Connected · updated " + readingAge(sampled)
    : connected ? "Connected" : source === "shortcut" ? "Shortcut" : "Not connected");
  if (status.textContent !== text) status.textContent = text;
  status.dataset.recent = String(connected && !syncError);
  status.classList.toggle("extension-warning", Boolean(syncError));
  status.title = lastReading(sampled);
  row.querySelector(".widget-connect").hidden = connected && !syncError;
}

function readingAge(seconds) {
  const minutes = Math.floor((Date.now() / 1000 - seconds) / 60);
  if (minutes < 1) return "just now";
  if (minutes < 60) return minutes + " min ago";
  if (minutes < 1440) return Math.floor(minutes / 60) + " hr ago";
  const days = Math.floor(minutes / 1440);
  return days + (days === 1 ? " day ago" : " days ago");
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
    labels.cli = "Open Codex in terminal";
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
      sourceNote.textContent = "Add or replace your provider key in Connect apps.";
    } else if (source === "browser" || (source === "automatic" && app.sources.includes("browser"))) {
      sourceNote.textContent = "Halo’s extension reads usage from your signed-in Chrome tab. See Connect apps for instructions.";
      if (source === "automatic" && app.id === "claude") sourceNote.textContent += " Halo can fall back to the local Claude Code account.";
      if (source === "automatic" && app.id === "codex") sourceNote.textContent = "Uses your Codex sign-in from the terminal first, followed by a reading from signed-in Chrome when available.";
    } else if (source === "local") {
      sourceNote.textContent = "Sign in through the app’s command-line tool in a terminal on this PC.";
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
    if (view === "widget") updateWidgetConnection(app, dot.closest(".app-row"));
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
  label.append(make("span", "app-name", app.name), make("span", "app-source reading-note",
    view === "library" ? availability(app) : ""));
  if (view === "widget") {
    const link = make("a", "provider-link widget-connect", "Connect");
    link.href = "#view-setup";
    link.setAttribute("aria-label", "Connect " + app.name);
    link.addEventListener("click", event => {
      event.preventDefault();
      openConnection(app.id);
    });
    label.append(link);
    row.dataset.app = app.id;
  }
  row.append(logo(app), label, dot);
  if (view === "library") {
    const connect = button("app-open setup-open", "Connect", () => openConnection(app.id));
    connect.setAttribute("aria-label", "Connect " + app.name);
    row.append(connect);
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
  if (view === "widget") updateWidgetConnection(app, row);
  item.append(row);
  if (expanded === app.id) item.append(providerOptions(app, dot));
  return item;
}

function isShortcutOnly(app) {
  return !app.sources.some(source => ["browser", "local", "api"].includes(source));
}

function availability(app) {
  if (app.sources.includes("local")) return "Tracks usage through a terminal sign-in or Chrome";
  if (app.sources.includes("browser")) return "Tracks usage with the Chrome extension";
  if (app.sources.includes("api")) return "Reads usage with an API key";
  return "Shortcut only";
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
  for (const [group, apps] of groupedApps(entries)) {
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

function extensionVersion(value) {
  return typeof value === "string" && /^\d+(?:\.\d+)*$/.test(value) ? value : null;
}

function isOlderVersion(current, bundled) {
  const installed = current.split(".").map(BigInt);
  const expected = bundled.split(".").map(BigInt);
  for (let i = 0; i < Math.max(installed.length, expected.length); i++) {
    const a = installed[i] ?? 0n;
    const b = expected[i] ?? 0n;
    if (a !== b) return a < b;
  }
  return false;
}

async function checkCurrentChromeProfile() {
  if (view !== "setup" || probingExtension) return;
  probingExtension = true;
  const runtime = globalThis.chrome?.runtime;
  extensionProfile = null;
  if (typeof runtime?.sendMessage === "function") {
    for (const id of setup.extension_ids ?? []) {
      extensionProfile = await new Promise(resolve => {
        const timer = setTimeout(() => resolve(null), 2000);
        try {
          runtime.sendMessage(id, { type: "halo-settings-check" }, reply => {
            clearTimeout(timer);
            resolve(!runtime.lastError && reply?.installed === true ? reply : null);
          });
        } catch {
          clearTimeout(timer);
          resolve(null);
        }
      });
      if (extensionProfile) break;
    }
  }
  probingExtension = false;
  if (view === "setup") renderSetup();
}

function renderInstructions() {
  const select = $("setup-app");
  select.replaceChildren(new Option("Choose an app…", ""));
  const entries = [...catalog, ...choicesForCustom()];
  for (const [group, options] of groupedApps(entries)) {
    if (!options.length) continue;
    const section = document.createElement("optgroup");
    section.label = group;
    for (const app of options) {
      section.append(new Option(app.name + (isShortcutOnly(app) ? " (Shortcut only)" : ""), app.id));
    }
    select.append(section);
  }
  const app = entries.find(item => item.id === setupApp);
  select.value = app?.id ?? "";
  const box = $("app-instructions");
  box.replaceChildren();
  if (!app) {
    box.append(make("p", "hint", "Start with the AI you use. Halo will show how to add that app."));
    return;
  }
  const shortcut = isShortcutOnly(app);
  if (!shortcut && !prefs.visible.includes(app.id)) {
    box.append(make("p", "hint", "Starting tracking adds " + app.name + " to your widget."));
  }

  const reading = setup.readings[app.id];
  const cli = setup.cli[app.id];
  const cliName = app.id === "claude" ? "Claude Code" : "Codex";
  if (reading && cli) {
    const chatName = app.id === "claude" ? "Claude" : "ChatGPT";
    box.append(make("p", "hint", "Use " + chatName + " in the browser or desktop app? Use Chrome. Use " + cliName +
      " in a terminal? Sign in with " + cliName + ". You can use this method without the extension."));
  }
  if (reading) {
    const site = app.id === "codex" ? "Codex usage" : app.name;
    const description = app.id === "perplexity"
      ? "Use your Perplexity account in Chrome to read the limits available on its website. You can keep working in Comet or the desktop app."
      : "Sign in to " + app.name + " in Chrome. The Halo extension reads usage from that page and sends it to your widget.";
    const card = connectionCard("Use Chrome", description);
    if (cli) card.firstElementChild.append(make("span", "method-recommended", "Recommended"));
    const install = button("primary", "Show extension install steps", () => {
      const extension = $("setup-chrome");
      extension.open = true;
      extension.querySelector("summary").focus({ preventScroll: true });
      extension.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
    });
    install.id = "show-extension-steps";
    const reload = button("primary", "Copy address", () => copyAddress($("chrome-address")));
    reload.id = "copy-extension-address";
    const open = connectionButton("Open " + site + " in Chrome", app, "browser", true);
    open.id = "open-usage-chrome";
    const state = make("p", "reading-note");
    state.id = "browser-reading";
    const syncNote = make("p", "reading-note extension-warning");
    syncNote.id = "browser-sync-error";
    syncNote.hidden = true;
    syncNote.setAttribute("role", "status");
    state.setAttribute("role", "status");
    const actions = make("div", "setup-actions");
    const address = make("input", "usage-address");
    address.readOnly = true;
    address.hidden = true;
    address.value = reading.url;
    address.setAttribute("aria-label", "Usage page address");
    const copy = button("secondary", "Copy usage page", async () => {
      try {
        await navigator.clipboard.writeText(address.value);
        $("setup-result").textContent = "Usage page copied. Paste it in the Chrome window where you installed Halo’s extension.";
      } catch {
        address.hidden = false;
        address.focus();
        address.select();
      }
    });
    actions.append(install, reload, open, copy);
    card.append(state, syncNote, actions, address);
    box.append(card);
  }

  if (cli) {
    const card = connectionCard("Use " + cliName + " in a terminal", "Sign in with the same account you use in the desktop app. Halo reads usage through your command-line (terminal) sign-in.");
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
      const card = connectionCard("Developer API usage", "Only if you pay for API usage separately. You can display it alongside " + app.name + ".");
      card.append(button("secondary", "Set up " + service.name, () => openConnection(service.id)));
      box.append(card);
    }
  }

  if (shortcut) {
    const card = connectionCard("Shortcut only", "Halo can't read usage for " + app.name +
      " yet. It will show as a shortcut you can click to open " + app.name +
      ". If you can export usage, use a local usage file.");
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
  void checkConnection();
}

function renderSetup() {
  const version = extensionVersion(extensionProfile?.version) ?? extensionVersion(setup.chrome_version);
  const bundled = extensionVersion(setup.bundled_extension_version);
  const outdated = extensionProfile !== undefined && version !== null && bundled !== null && isOlderVersion(version, bundled);
  const isChrome = /Chrome\//.test(navigator.userAgent) && !/(Edg|OPR)\//.test(navigator.userAgent);
  let next = "checking";
  if (extensionProfile === null && !isChrome) next = "other-browser";
  else if (outdated) next = "outdated";
  else if (extensionProfile) next = "installed";
  else if (extensionProfile === null) next = "missing";
  if (extensionState !== next) {
    extensionState = next;
    $("setup-chrome").open = next !== "installed";
  }

  const installed = extensionState === "installed";
  const warning = outdated ? "Your Halo extension is out of date (" + version + "; this Halo includes " + bundled +
    "). Open chrome://extensions and click Reload on Halo." : "";
  const outdatedNote = $("extension-outdated");
  outdatedNote.hidden = !outdated;
  if (outdatedNote.textContent !== warning) outdatedNote.textContent = warning;
  $("extension-installed").hidden = !installed;
  $("extension-folder").value = setup.extension_folder ?? "";
  $("copy-folder").disabled = !setup.extension_present;
  $("extension-missing").hidden = setup.extension_present;
  const browser = $("browser-reading");
  if (browser) {
    const syncError = setup.readings[setupApp]?.sync_error;
    const sampled = setup.readings[setupApp]?.sampled_at;
    const time = lastReading(sampled);
    const messages = {
      checking: "Checking for the Halo extension…",
      missing: "Halo extension not detected in this Chrome window.",
      "other-browser": "Open these settings in Chrome to check for the extension.",
      outdated: warning,
      installed: time ? "Last reading from Chrome " + time : "Waiting for the first reading from Chrome.",
    };
    const text = messages[extensionState];
    if (browser.textContent !== text) browser.textContent = text;
    browser.dataset.recent = String(Boolean(!syncError && installed && time && Date.now() / 1000 - sampled < 86400));
    browser.classList.toggle("extension-warning", outdated);
    const note = $("browser-sync-error");
    if (note.textContent !== (syncError ?? "")) note.textContent = syncError ?? "";
    note.hidden = !syncError;
    $("show-extension-steps").hidden = installed || outdated;
    $("copy-extension-address").hidden = !outdated;
    $("open-usage-chrome").className = installed ? "primary" : "secondary";
  }
  const cli = $("cli-reading");
  if (cli) {
    const ready = setup.cli[setupApp]?.signed_in;
    cli.textContent = ready ? "Saved terminal sign-in found." : "Halo is waiting for you to sign in through the terminal.";
    cli.dataset.recent = String(Boolean(ready));
    const name = setupApp === "claude" ? "Claude Code" : "Codex";
    $("cli-connect").textContent = ready ? "Use my " + name + " sign-in" : "Open " + name + " sign-in";
  }
  const api = $("api-reading");
  if (api) {
    const ready = setup.api[setupApp];
    api.textContent = ready ? "API key available to Halo." : "Halo is waiting for the API key.";
    api.dataset.recent = String(Boolean(ready));
  }
}

let pendingConnection;
function renderUpdateBanner() {
  const update = prefs.check_for_updates && setup.update;
  $("update-banner").hidden = !update;
  if (update) {
    $("update-release").textContent = update.label;
    $("update-release").href = update.url;
  }
}

async function checkConnection(refresh = false) {
  void checkCurrentChromeProfile();
  if (pendingConnection && !refresh) return;
  const pending = refresh ? request("api/check-usage", { id: setupApp }) : request("api/setup");
  pendingConnection = pending;
  try {
    const data = await pending;
    if (pending !== pendingConnection) return;
    setup = data;
    renderUpdateBanner();
    if (view === "setup") renderSetup();
    if (view === "widget") {
      for (const app of [...catalog, ...choicesForCustom()]) {
        const row = $("widget-list").querySelector('[data-app="' + CSS.escape(app.id) + '"]');
        if (row) updateWidgetConnection(app, row);
      }
    }
  } catch {
    // The request already reports a closed settings page.
  } finally {
    if (pending === pendingConnection) pendingConnection = undefined;
  }
}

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
        : "Chrome couldn’t open. Copy the usage page and paste it in the Chrome window where you installed Halo’s extension.";
    } else if (method === "local") {
      result.textContent = data.opened
        ? "Finish signing in through the terminal, then click Check connection."
        : data.opened === false ? "Open the terminal and run " + setup.cli[app.id].command + " to sign in."
          : "Halo is tracking " + app.name + " with your terminal sign-in.";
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
    if (!(error instanceof SettingsClosed)) result.textContent = error.message;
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
    if (view === "widget") void checkConnection();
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

class SettingsClosed extends Error {}

$("uninstall").addEventListener("click", async () => {
  const control = $("uninstall");
  control.disabled = true;
  try {
    await request("api/uninstall", {});
    status("Check the Halo confirmation dialog.");
  } catch (error) {
    if (!(error instanceof SettingsClosed)) status(error.message, true);
  } finally {
    control.disabled = false;
  }
});

async function request(route, body) {
  let response, data;
  try {
    response = await fetch(route, body === undefined ? {} : {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    data = route === "api/ping" && response.status === 204 ? null : await response.json();
  } catch (cause) {
    $("load-error").hidden = false;
    throw new SettingsClosed("Settings page closed", { cause });
  }
  $("load-error").hidden = true;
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
    renderUpdateBanner();
    void checkConnection();
    updatePreview();
    if (view === "setup") {
      renderInstructions();
      renderSetup();
    } else {
      renderApps();
    }
  } catch (error) {
    status(error instanceof SettingsClosed ? "Unsaved changes" : error.message, true);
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
    if (!(error instanceof SettingsClosed)) status(error.message, true);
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
    $("first-run-welcome").hidden = !data.first_run;
    status(reload ? "Saved settings restored" : "");
    $("startup").checked = data.startup;
    for (const key of ["layout", "detail", "summary", "alerts"]) $(key).value = prefs[key];
    for (const id of ["check-for-updates", "welcome-updates"]) $(id).checked = prefs.check_for_updates;
    renderUpdateBanner();
    $("topmost").checked = prefs.topmost;
    $("workspace").hidden = false;
    updatePreview();
    switchView(view ?? (data.first_run || !prefs.visible.length ? "setup" : "widget"), reload);
  } catch (error) {
    if (!(error instanceof SettingsClosed)) status(error.message, true);
  }
}

$("search").addEventListener("input", () => {
  if (view === "library") renderApps();
});
for (const control of document.querySelectorAll("[data-view]")) {
  control.addEventListener("click", () => switchView(control.dataset.view));
}
for (const control of document.querySelectorAll("[data-copy]")) {
  control.addEventListener("click", () => copyAddress($(control.dataset.copy)));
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
$("alerts").addEventListener("change", event => {
  prefs.alerts = event.target.value;
  changed();
});
for (const id of ["check-for-updates", "welcome-updates"]) {
  $(id).addEventListener("change", event => {
    prefs.check_for_updates = event.target.checked;
    for (const input of ["check-for-updates", "welcome-updates"]) $(input).checked = event.target.checked;
    changed();
  });
}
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
function refreshPage() {
  if (!prefs || document.visibilityState !== "visible" || !document.hasFocus()) return;
  if (view === "library") void request("api/ping").catch(() => {});
  else void checkConnection();
}

setInterval(refreshPage, 30_000);
window.addEventListener("focus", refreshPage);
document.addEventListener("visibilitychange", refreshPage);
void load();
