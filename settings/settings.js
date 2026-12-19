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
  webview: "Sign in inside Halo", "muse-app": "Muse app",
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
let firstRun;
let view;
let setup;
const chromeLeg = Symbol("chrome");
const doneLeg = Symbol("done");
let pickedLeg;
let shownLeg;
let setupApp = "";
let advanceSetup;
let railLegs = [];
let asideApps = [];
let extensionState = "checking";
let extensionProfile;
let probingExtension = false;
let expanded;
let editing;
let optionsApp;
let syncPassMethod;
let shownMethod;
const webviewSignins = new Map();

const svgPaths = {
  check: "M4 10l4 4 8-8",
  alert: "M10 7v4m0 3v.1M10 2l8 15H2z",
  up: "M10 16V4m-5 5 5-5 5 5",
  down: "M10 4v12m-5-5 5 5 5-5",
  external: "M11 4h5v5m0-5-7 7m6 0v5H4V5h5",
  copy: "M7 7h9v9H7zM13 7V4H4v9h3",
  plus: "M10 4v12M4 10h12",
  search: "M13 13l4 4M14 9A5 5 0 1 1 4 9a5 5 0 0 1 10 0Z",
  chevron: "m8 5 5 5-5 5",
  x: "m5 5 10 10M15 5 5 15",
  browser: "M3 4h14v12H3zM3 8h14m-11-2h.1m2 0h.1",
};

function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.75");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", svgPaths[name]);
  svg.append(path);
  return svg;
}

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
  const message = $(dirty ? "save-status" : "page-status");
  message.textContent = text;
  message.dataset.error = String(error);
  if (!dirty) message.hidden = !text;
}

function showSaveBar() {
  $("save-controls").hidden = !dirty;
  document.body.classList.toggle("has-unsaved", dirty);
  if (dirty) $("page-status").hidden = true;
}

async function copyAddress(input) {
  const result = $("setup-result");
  try {
    await navigator.clipboard.writeText(input.value);
    result.textContent = "Copied to clipboard";
  } catch {
    if (input.closest("[hidden]")) openConnection(chromeLeg);
    input.focus();
    input.select();
    result.textContent = "Press Ctrl+C to copy";
  }
}

function changed() {
  dirty = true;
  showSaveBar();
  $("save").disabled = saving;
  status("You have unsaved changes");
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

function logo(app, preview = false) {
  const icon = make("span", "logo");
  icon.setAttribute("aria-hidden", "true");
  icon.style.setProperty("--app-color", accent(app));
  if (app.group === "Custom") {
    icon.textContent = app.name.charAt(0).toUpperCase();
  } else {
    const image = make("span", "brand-art");
    image.style.setProperty("--brand-index", -app.logo);
    if (preview && app.mono_logo != null) {
      icon.classList.add("mono-logo");
      image.style.setProperty("--mono-index", -app.mono_logo);
    }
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

const stampLabels = {
  connected: "Connected",
  waiting: "Waiting",
  attention: "Needs attention",
  shortcut: "Shortcut only",
  disconnected: "Not connected",
  notNeeded: "Not needed",
};

const miniStampLabels = {
  connected: "Connected", waiting: "Waiting", attention: "Fix", shortcut: "Shortcut",
  now: "Now", next: "Next", later: "Later", off: "Off",
};

const methodNames = {
  browser: "Chrome", local: "terminal sign-in", webview: "sign-in inside Halo", "muse-app": "Muse app",
  api: "API key", file: "local usage file", shortcut: "shortcut",
};

function localSigninName(id) {
  return id === "claude" ? "Claude Code" : "Codex";
}

function localSignin(id) {
  return setup.local_signins?.[id]?.available ?? Boolean(setup.cli[id]?.signed_in);
}

function activeSource(app) {
  const chosen = selectedSource(app);
  if (chosen !== "automatic") return chosen;
  if (localSignin(app.id)) return "local";
  const embedded = setup.webview?.[app.id];
  const browser = setup.readings[app.id];
  if (app.sources.includes("webview") && (embedded?.session_present && embedded.sync_error !== "signed_out"
      || embedded?.sync_error && (!browser?.sampled_at || browser.sync_error)
      || extensionState !== "installed" && !setup.chrome_version && !browser?.sampled_at)) return "webview";
  if (app.id === "muse" && setup.muse_app?.enabled && setup.muse_app.automatic === "muse-app") return "muse-app";
  if (app.sources.includes("browser")) return "browser";
  if (app.sources.includes("api")) return "api";
  return "shortcut";
}

function appConnection(app, source = activeSource(app)) {
  const reading = setup.preview[source]?.[app.id];
  if (source === "browser") {
    const browser = setup.readings[app.id];
    if (browser?.sync_error) {
      const miniNote = browser.sync_error.startsWith("Sign in to ") ? "Signed out" : "Couldn’t read usage";
      return { state: "attention", note: browser.sync_error, miniNote };
    }
    if (extensionState === "outdated") return { state: "attention", note: "Reload Halo’s Chrome extension" };
    if (browser?.sampled_at) return { state: "connected", sampled: browser.sampled_at };
    if (!setup.extension_present && extensionState !== "installed") {
      return { state: "attention", note: "Chrome extension folder missing" };
    }
  }
  if (source === "muse-app") {
    const desktop = setup.muse_app;
    if (!desktop?.enabled) return { state: "waiting", note: "Turn on usage from the Muse app." };
    if (!desktop.reachable) return { state: "waiting", note: "Restart Muse to connect.", miniNote: "Waiting for Muse" };
    if (desktop.sync_error) return { state: "attention", note: desktop.sync_error };
    if (desktop.sampled_at) return { state: "connected", sampled: desktop.sampled_at };
    return { state: "waiting", note: "Open Muse Settings once to load usage.", miniNote: "Waiting for usage" };
  }
  if (source === "webview") {
    const attempt = webviewSignins.get(app.id);
    const session = setup.webview?.[app.id];
    if (attempt?.ticket) return { state: "waiting", note: "Waiting for you to sign in inside Halo.", miniNote: "Waiting for sign-in" };
    if (attempt?.error) return { state: "attention", note: attempt.error, miniNote: "Sign-in needs attention" };
    if (session?.sync_error === "signed_out") {
      return { state: "attention", note: "Sign in inside Halo again.", miniNote: "Signed out" };
    }
    if (session?.sync_error) {
      const recovery = session.session_present ? "Try Check usage." : "Sign in inside Halo again.";
      return { state: "attention", note: "Halo couldn’t read usage. " + recovery, miniNote: "Couldn’t read usage" };
    }
    if (attempt?.save) return { state: "waiting", note: "Saving your connection…", miniNote: "Saving connection" };
    if (session?.session_present && session.sampled_at) return { state: "connected", sampled: session.sampled_at };
    if (session?.session_present) return { state: "waiting", note: "Waiting for the first reading inside Halo.", miniNote: "Waiting for usage" };
    return { state: "disconnected", note: attempt?.note ?? "Ready to sign in inside Halo." };
  }
  if (source === "local" && localSignin(app.id)) {
    if (reading?.sampled_at) return { state: "connected", sampled: reading.sampled_at };
    const name = localSigninName(app.id);
    return {
      state: "waiting",
      note: "Found your " + name + " sign-in. Waiting for the first reading.",
      miniNote: "Using " + name + " sign-in",
    };
  }
  if (source === "api" && setup.api[app.id]) return { state: "connected", note: "Using your API key" };
  if (source === "file" && setup.files[app.id]) {
    return { state: "connected", note: "Reading a local usage file", sampled: reading?.sampled_at };
  }
  if (source === "shortcut") return { state: "shortcut", note: "Opens the app" };
  if (selectedSource(app) !== "automatic") {
    const waitingFor = { browser: "the first Chrome reading", local: "your terminal sign-in", api: "an API key", file: "a usage file" };
    return { state: "waiting", note: "Waiting for " + waitingFor[source] };
  }
  return { state: "disconnected", note: "Ready to set up" };
}

function stamp(node, state, animate = false, labels = stampLabels) {
  if (node.dataset.state === state) return;
  const landing = animate && node.dataset.state && state === "connected";
  node.classList.toggle("landing", Boolean(landing));
  node.dataset.state = state;
  node.textContent = labels[state];
}

function updateMiniPass(app, row, progress, animate = false) {
  const source = activeSource(app);
  const { state, note, miniNote, sampled } = appConnection(app, source);
  const position = progress.get(app.id);
  const displayed = state === "disconnected" ? position.state : state;
  const compactNote = source !== "browser" || row.closest("#setup-app-list") ? miniNote : undefined;
  const text = sampled ? "Updated " + readingAge(sampled)
    : state === "disconnected" ? "Step " + position.step : compactNote ?? note;
  const status = row.querySelector(".app-source");
  if (status.textContent !== text) status.textContent = text;
  status.dataset.state = displayed;
  status.title = lastReading(sampled);
  const badge = row.querySelector(".stamp");
  stamp(badge, displayed, animate, miniStampLabels);
  const connect = row.querySelector(".widget-connect");
  if (connect) connect.hidden = state === "connected" || state === "shortcut";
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
  const hover = $("preview-hover");
  const focused = pill.contains(document.activeElement) ? document.activeElement.dataset.app : undefined;
  hover.hidden = true;
  pill.replaceChildren();
  const entries = visibleApps().map(app => ({ app, limits: usageLimits(app) }));
  for (const entry of entries) {
    const { app, limits } = entry;
    const selected = previewWindows(limits);
    const readings = selected.map(limit => {
      const name = limit.window?.label ?? limit.label;
      return name + " " + limit.pill_value + (limit.kind === "spend" ? " spent" : " left");
    });
    const showDetails = () => renderPreviewHover(prefs.detail === "hovered" ? [entry] : entries);
    const tile = button("preview-tile", "", showDetails);
    tile.dataset.app = app.id;
    tile.title = [app.name, ...readings].join("\n");
    tile.setAttribute("aria-label", ["Preview usage for " + app.name, ...readings].join(", "));
    tile.setAttribute("aria-controls", "preview-hover");
    tile.addEventListener("pointerenter", showDetails);
    tile.addEventListener("focus", showDetails);
    const ring = make("span", "preview-ring");
    ring.append(logo(app, true));
    tile.append(ring);
    if (prefs.pill_windows.length) {
      const label = make("span", "preview-label");
      label.append(make("span", "preview-name", app.name));
      const value = selected.length ? selected.map(limit => limit.pill_value).join(" · ")
        : activeSource(app) === "shortcut" ? "↗" : "–";
      label.append(make("span", "preview-value", value));
      tile.append(label);
    }
    pill.append(tile);
    if (focused === app.id) tile.focus({ preventScroll: true });
  }
  if (!pill.childElementCount) pill.append(make("span", "preview-empty", "No apps on the widget"));
  const count = prefs.visible.length;
  $("visible-summary").textContent = count + (count === 1 ? " app" : " apps");
  updateWindowOptions(entries);
}

function usageLimits(app) {
  const source = activeSource(app);
  const reading = setup.preview[source]?.[app.id];
  if (!reading && source === "local" && selectedSource(app) === "automatic") {
    return setup.preview.browser[app.id]?.limits ?? [];
  }
  return reading?.limits ?? [];
}

function previewWindows(limits) {
  if (!prefs.pill_windows.length) return [];
  const now = Date.now() / 1000;
  const current = limits.filter(limit => !limit.resets_at || limit.resets_at > now);
  const closest = current.reduce((best, limit) =>
    limit.used_percent != null && (!best || limit.used_percent > best.used_percent) ? limit : best, null);
  const selected = new Set(prefs.pill_windows.map(key =>
    key === "closest" ? closest : current.find(limit => limit.window?.key === key)).filter(Boolean));
  return selected.size ? [...selected] : current.slice(0, 1);
}

const standardWindows = [
  { key: "session", label: "5-hour", minutes: 300 },
  { key: "daily", label: "Daily", minutes: 1440 },
  { key: "weekly", label: "Weekly", minutes: 10080 },
  { key: "monthly", label: "Monthly", minutes: 43200 },
];
const closestWindow = { key: "closest", label: "Closest to its limit" };

function orderedWindows(entries) {
  const visibleWindows = entries.flatMap(({ limits }) => limits.map(limit => limit.window)).filter(Boolean);
  const windows = new Map();
  for (const option of [standardWindows[0], standardWindows[2], ...visibleWindows]) {
    if (!windows.has(option.key)) windows.set(option.key, option);
  }
  // Saved choices stay available to turn off when a source is hidden or stops reporting them.
  for (const key of prefs.pill_windows) {
    if (windows.has(key) || key === closestWindow.key) continue;
    const duration = /^(\d+)([mhd])$/.exec(key);
    const minutes = duration ? Number(duration[1]) * { m: 1, h: 60, d: 1440 }[duration[2]] : null;
    windows.set(key, standardWindows.find(window => window.key === key) ??
      { key, label: key[0].toUpperCase() + key.slice(1), minutes });
  }
  return [...windows.values()].sort((a, b) => {
    const difference = (a.minutes ?? Infinity) - (b.minutes ?? Infinity);
    return difference || (a.key < b.key ? -1 : Number(a.key > b.key));
  }).concat(closestWindow);
}

function checkboxChoice(text, value, checked, onChange) {
  const choice = make("div", "display-choice");
  const label = make("label", "");
  const checkbox = make("input", "");
  checkbox.type = "checkbox";
  checkbox.value = value;
  checkbox.checked = checked;
  checkbox.addEventListener("change", () => onChange(checkbox.checked));
  label.append(checkbox, make("span", "", text));
  choice.append(label);
  return choice;
}

function updateWindowOptions(entries) {
  const options = orderedWindows(entries);
  const group = $("pill-windows-options");
  const summary = options.filter(option => prefs.pill_windows.includes(option.key)).map(option => option.label);
  const text = summary.join(", ") || "Icons only";
  if ($("pill-windows-summary").textContent !== text) $("pill-windows-summary").textContent = text;
  const signature = JSON.stringify(options);
  if (signature === group.dataset.options) {
    for (const input of group.querySelectorAll("input")) input.checked = prefs.pill_windows.includes(input.value);
    return;
  }
  const focused = group.contains(document.activeElement) ? document.activeElement.value : null;
  group.dataset.options = signature;
  group.replaceChildren(...options.map(({ key, label }) => checkboxChoice(
    label, key, prefs.pill_windows.includes(key), checked => {
      const selected = new Set(prefs.pill_windows);
      if (checked) selected.add(key);
      else selected.delete(key);
      prefs.pill_windows = options.map(option => option.key).filter(value => selected.has(value));
      updatePreview();
      changed();
    },
  )));
  if (focused) {
    const match = [...group.querySelectorAll("input")].find(input => input.value === focused);
    (match ?? $("pill-windows-toggle")).focus({ preventScroll: true });
  }
}

function updateAlertSummary() {
  const thresholds = prefs.alerts.map(threshold => threshold + "%").join(", ");
  $("alerts-summary").textContent = thresholds ? thresholds + " used" : "Off";
}

function updateAlertOptions() {
  const options = [80, 90, ...prefs.custom_alerts].sort((a, b) => a - b);
  $("alerts-options").replaceChildren(...options.map(threshold => {
    const label = threshold + "% used";
    const choice = checkboxChoice(label, threshold, prefs.alerts.includes(threshold), checked => {
      prefs.alerts = checked ? [...prefs.alerts, threshold].sort((a, b) => a - b)
        : prefs.alerts.filter(value => value !== threshold);
      updateAlertSummary();
      changed();
    });
    if (prefs.custom_alerts.includes(threshold)) {
      const remove = button("quiet", "Remove", () => {
        prefs.alerts = prefs.alerts.filter(value => value !== threshold);
        prefs.custom_alerts = prefs.custom_alerts.filter(value => value !== threshold);
        updateAlertOptions();
        alertError("");
        $("alert-threshold").focus({ preventScroll: true });
        changed();
      });
      remove.setAttribute("aria-label", "Remove alert at " + label);
      choice.append(remove);
    }
    return choice;
  }));
  updateAlertSummary();
}

function alertError(message) {
  $("alert-error").textContent = message;
  $("alert-threshold").setAttribute("aria-invalid", String(Boolean(message)));
}

function addAlert() {
  const control = $("alert-threshold");
  const input = control.value.trim();
  const value = Number(input);
  if (!/^\d+$/.test(input) || value < 1 || value > 99) {
    alertError("Enter a whole number from 1 to 99.");
    control.focus();
    return;
  }
  if (value === 80 || value === 90 || prefs.custom_alerts.includes(value)) {
    alertError("");
    control.value = "";
    control.focus();
    return;
  }
  if (prefs.custom_alerts.length >= 6) {
    alertError("Remove a custom alert to add another.");
    control.focus();
    return;
  }
  prefs.custom_alerts.push(value);
  prefs.custom_alerts.sort((a, b) => a - b);
  prefs.alerts.push(value);
  prefs.alerts.sort((a, b) => a - b);
  updateAlertOptions();
  alertError("");
  control.value = "";
  control.focus();
  changed();
}

function luminance(hex) {
  const weights = [0.2126, 0.7152, 0.0722];
  return weights.reduce((sum, weight, i) => {
    const srgb = parseInt(hex.slice(1 + 2 * i, 3 + 2 * i), 16) / 255;
    const linear = srgb <= 0.04045 ? srgb / 12.92 : ((srgb + 0.055) / 1.055) ** 2.4;
    return sum + linear * weight;
  }, 0);
}

function updatePillColour() {
  const colour = prefs.pill_color.toLowerCase();
  const brightness = luminance(colour);
  const light = 1.05 / (brightness + 0.05) < 4.5;
  const ink = "#16233a";
  const text = !light ? "#ffffff" : (brightness + 0.05) / (luminance(ink) + 0.05) >= 4.5 ? ink : "#000000";
  const stage = $("preview-stage");
  stage.style.setProperty("--pill-background", colour);
  stage.style.setProperty("--pill-text", text);
  stage.dataset.light = String(light);
  if ($("pill-color").value !== colour) $("pill-color").value = colour;
  let name = "Custom " + colour.toUpperCase();
  for (const swatch of $("pill-colours").querySelectorAll(".swatch")) {
    const selected = swatch.dataset.pillColor === colour;
    swatch.setAttribute("aria-pressed", String(selected));
    if (selected) name = swatch.getAttribute("aria-label");
  }
  const summary = $("pill-colour-summary");
  if (summary.textContent !== name) summary.textContent = name;
}

function changePillColour(colour) {
  if (prefs.pill_color.toLowerCase() === colour) return;
  prefs.pill_color = colour.toUpperCase();
  updatePillColour();
  changed();
}

function meterValue(limit) {
  if (limit.resets_at && limit.resets_at <= Date.now() / 1000) return "Waiting for an updated reading";
  const amount = limit.amount.toLocaleString(undefined, { maximumFractionDigits: limit.kind === "percent" ? 0 : 2 });
  if (limit.kind === "percent") return amount + "% left";
  if (limit.kind === "credits") return amount + " credits left";
  if (limit.kind === "count") return amount + " left";
  const money = (limit.amount / 100).toLocaleString(undefined, { style: "currency", currency: limit.currency });
  return money + (limit.kind === "spend" ? " spent" : " left");
}

function renderPreviewHover(entries) {
  const hover = $("preview-hover");
  hover.replaceChildren(...entries.map(({ app, limits }) => {
    const group = make("section", "");
    const heading = make("div", "preview-ring preview-hover-heading");
    heading.append(logo(app, true), make("strong", "", app.name));
    group.append(heading);
    const meters = make("ul", "");
    for (const limit of limits) {
      const row = make("li", "");
      const name = limit.window?.minutes != null ? limit.window.label : limit.label;
      row.append(make("span", "", name), make("span", "", meterValue(limit)));
      if (limit.resets_at > Date.now() / 1000) row.append(make("span", "preview-reset", "Resets " + lastReading(limit.resets_at)));
      meters.append(row);
    }
    if (limits.length) group.append(meters);
    return group;
  }));
  hover.hidden = false;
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

function providerOptions(app, mark) {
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
      sourceNote.textContent = "Add or replace your provider key in Set up.";
    } else if (source === "muse-app") {
      sourceNote.textContent = "Reads usage from your signed-in Muse app.";
    } else if (source === "automatic" && app.id === "muse") {
      sourceNote.textContent = "Uses the Muse app when connected, then falls back to Chrome.";
    } else if (source === "webview") {
      sourceNote.textContent = "Halo reads usage through a separate sign-in on this PC.";
    } else if (source === "automatic" && app.sources.includes("webview")) {
      sourceNote.textContent = "Uses your sign-in inside Halo when available, then falls back to Chrome.";
    } else if (source === "browser" || (source === "automatic" && app.sources.includes("browser"))) {
      sourceNote.textContent = "Halo’s extension reads usage from your signed-in Chrome tab. See Set up for instructions.";
      if (source === "automatic" && ["claude", "codex"].includes(app.id)) {
        const name = app.id === "claude" ? "Claude Code" : "Codex";
        sourceNote.textContent = "Uses your " + name + " sign-in on this PC first, then Chrome if needed.";
      }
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
    updateConnections();
    updatePreview();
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
  if (app.id === "muse") usageControl.append(museAppControl());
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
    mark.style.setProperty("--app-color", accent(app));
    $("preview-pill").querySelector('[data-app="' + CSS.escape(app.id) + '"] .logo')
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
        if ($("app-options-dialog").open) $("app-options-dialog").close();
        if (view === "setup") renderSetup(true);
        else renderApps();
        if (view !== "setup") $(view === "library" ? "add-custom" : "apps-title").focus();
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

function connectLink(app, className) {
  const link = make("a", className, "Connect");
  link.href = "#view-setup";
  link.setAttribute("aria-label", "Connect " + app.name);
  link.addEventListener("click", event => {
    event.preventDefault();
    openConnection(app.id);
  });
  return link;
}

function miniPass(app, row) {
  row.classList.add("mini-pass", "surface");
  const body = make("span", "mini-body");
  const label = make("span", "app-label");
  label.append(make("span", "app-name", app.name), make("span", "app-source"));
  const mark = logo(app);
  body.append(mark, label);
  const stub = make("span", "mini-stub");
  stub.append(make("span", "stamp"));
  row.append(body, stub);
  row.dataset.app = app.id;
  return { body, mark };
}

function providerRow(app, index, progress) {
  const item = make("div", "app");
  const row = make("div", "app-row");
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
    } else if (view === "library") {
      updateLibraryPass(app, row);
    }
  });

  const { body, mark } = miniPass(app, row);
  if (view === "widget") {
    const options = button("quiet app-open", "Options", () => {
      expanded = expanded === app.id ? undefined : app.id;
      renderApps();
      $("button-" + app.id)?.focus();
    });
    options.id = "button-" + app.id;
    options.setAttribute("aria-label", "Options for " + app.name);
    options.setAttribute("aria-expanded", String(expanded === app.id));
    if (expanded === app.id) options.setAttribute("aria-controls", "options-" + app.id);
    const controls = make("span", "widget-actions");
    const order = make("span", "order-buttons");
    for (const [distance, direction, boundary] of [
      [-1, "up", 0], [1, "down", prefs.visible.length - 1],
    ]) {
      const move = button("icon-button", "", () => moveApp(app.id, distance));
      move.append(icon(direction));
      move.id = "order-" + app.id + "-" + distance;
      move.setAttribute("aria-label", "Move " + app.name + " " + direction);
      move.title = "Move " + direction;
      move.disabled = index === boundary;
      order.append(move);
    }
    controls.append(options, connectLink(app, "provider-link widget-connect"), order, toggle);
    body.append(controls);
    updateMiniPass(app, row, progress);
  } else {
    row.classList.add("library-pass");
    body.append(toggle, make("span", "library-action"));
    updateLibraryPass(app, row);
  }
  item.append(row);
  if (view === "widget" && expanded === app.id) item.append(providerOptions(app, mark));
  return item;
}

function updateLibraryPass(app, row, animate = false) {
  const { state } = appConnection(app);
  const connected = state === "connected";
  const source = activeSource(app);
  const status = row.querySelector(".app-source");
  const visible = prefs.visible.includes(app.id);
  const text = connected || visible && state === "shortcut" ? capitalize(methodNames[source]) : availability(app);
  if (status.textContent !== text) status.textContent = text;
  stamp(row.querySelector(".stamp"), !visible ? "off" : state === "disconnected" ? "waiting" : state, animate, miniStampLabels);
  const action = row.querySelector(".library-action");
  if (action.dataset.connected === String(connected)) return;
  action.dataset.connected = String(connected);
  const options = connected ? button("quiet app-open", "Options", () => openAppOptions(app.id))
    : connectLink(app, "provider-link setup-open");
  if (connected) options.setAttribute("aria-label", "Options for " + app.name);
  const focused = action.contains(document.activeElement);
  action.replaceChildren(options);
  if (focused) options.focus({ preventScroll: true });
}

function isShortcutOnly(app) {
  return !app.sources.some(source => ["muse-app", "browser", "local", "api"].includes(source));
}

function availability(app) {
  const methods = ["muse-app", "browser", "local", "api"].filter(source => app.sources.includes(source)).map(source => methodNames[source]);
  if (!methods.length) return "Shortcut or local usage file";
  return capitalize(new Intl.ListFormat("en", { type: "disjunction" }).format(methods));
}

function capitalize(text) {
  return text[0].toUpperCase() + text.slice(1);
}

function renderApps() {
  const all = [...catalog, ...choicesForCustom()];
  if (view === "widget") {
    const list = $("widget-list");
    const entries = visibleApps(all);
    list.replaceChildren();
    if (!entries.length) {
      list.append(make("p", "empty", "Your widget is empty. Turn on an app in Apps to get started."));
      return;
    }
    const rows = make("div", "group widget-group");
    const legs = setupLegs(entries);
    const progress = miniProgress(legs, currentRailLeg(legs));
    rows.append(...entries.map((app, index) => providerRow(app, index, progress)));
    list.append(rows);
    return;
  }
  const query = $("search").value.trim().toLowerCase();
  $("clear-search").hidden = !$("search").value;
  const entries = all.filter(app =>
    (!query || app.name.toLowerCase().includes(query) || app.id.includes(query)),
  );
  const list = $("app-list");
  list.replaceChildren();
  for (const [group, apps] of groupedApps(entries)) {
    if (!apps.length) continue;
    const rows = make("div", "group");
    rows.append(...apps.map(app => providerRow(app)));
    list.append(make("h2", "section-title", group), rows);
  }
  if (!entries.length) list.append(make("p", "empty", "No apps match your search."));
}

function lastReading(seconds) {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  return new Date(seconds * 1000).toLocaleString([], {dateStyle: "medium", timeStyle: "short"});
}

function openConnection(leg, focus = true) {
  if (saving) return;
  pickedLeg = leg;
  clearTimeout(advanceSetup);
  advanceSetup = undefined;
  $("setup-result").textContent = "";
  if (view === "setup") {
    renderSetup();
    if (focus) $("setup-title").focus();
    void checkConnection();
  } else {
    switchView("setup", focus);
  }
}

function connectionCard(title) {
  const card = make("section", "setup-method");
  card.append(make("h3", "", title));
  return card;
}

function connectionLink(label, url) {
  const link = make("a", "provider-link", label);
  link.append(icon("external"));
  link.href = url;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  return link;
}

function connectionButton(label, app, method, className = "primary step-action") {
  return button(className, label, () => connectApp(app, method));
}

function steps(...items) {
  const list = make("ol", "setup-steps");
  list.append(...items.map(item => make("li", "", item)));
  return list;
}

function disclosure(label, className = "") {
  const box = make("details", className);
  const summary = make("summary", "");
  summary.append(icon("chevron"), document.createTextNode(label));
  box.append(summary);
  return box;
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
  if (probingExtension) return;
  probingExtension = true;
  const runtime = globalThis.chrome?.runtime;
  let profile = null;
  if (typeof runtime?.sendMessage === "function") {
    for (const id of setup.extension_ids ?? []) {
      profile = await new Promise(resolve => {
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
      if (profile) break;
    }
  }
  extensionProfile = profile;
  probingExtension = false;
  updateConnections();
}

function renderPicker(entries) {
  const select = $("setup-app");
  select.replaceChildren(new Option("Choose an app…", ""));
  for (const [group, options] of groupedApps(entries)) {
    if (!options.length) continue;
    const section = document.createElement("optgroup");
    section.label = group;
    for (const app of options) {
      section.append(new Option(app.name + (isShortcutOnly(app) ? " (Shortcut only)" : ""), app.id));
    }
    select.append(section);
  }
}

let changingMuseApp = false;

function museAppControl() {
  const control = make("div", "muse-app-control");
  const toggle = make("input", "switch");
  toggle.type = "checkbox";
  toggle.setAttribute("role", "switch");
  const label = make("label", "muse-app-label");
  label.append(toggle, document.createTextNode("Read usage from the Muse app"));
  const status = make("p", "source-note muse-app-status");
  status.setAttribute("role", "status");
  const help = make("p", "source-note",
    "This lets programs on this PC control the Muse window while it?s on. Restart Muse after changing this setting.");
  control.append(label, help, status);
  updateMuseAppControl(control);
  toggle.addEventListener("change", async () => {
    if (changingMuseApp) return;
    changingMuseApp = true;
    toggle.disabled = true;
    try {
      const state = await request("api/muse-app", { enabled: toggle.checked });
      setup.muse_app = { ...setup.muse_app, ...state };
      changingMuseApp = false;
      updateConnections();
      updatePreview();
      void checkConnection(false, true);
    } catch (error) {
      changingMuseApp = false;
      updateMuseAppControl(control);
      if (!(error instanceof SettingsClosed)) status.textContent = error.message;
    } finally {
      changingMuseApp = false;
      toggle.disabled = false;
    }
  });
  return control;
}

function updateMuseAppControl(control) {
  if (changingMuseApp) return;
  const toggle = control.querySelector("input");
  const state = setup.muse_app;
  toggle.checked = Boolean(state?.enabled);
  const status = control.querySelector(".muse-app-status");
  const port = state?.reachable ? "Debug port reachable." : "Debug port not reachable.";
  const text = (state?.enabled ? "On. " : "Off. ") + port;
  if (status.textContent !== text) status.textContent = text;
}

function renderInstructions(app) {
  const box = $("app-instructions");
  box.replaceChildren();
  syncPassMethod = undefined;
  shownMethod = undefined;
  if (!app) return;

  const shortcut = isShortcutOnly(app);
  if (!shortcut && !prefs.visible.includes(app.id)) {
    box.append(make("p", "hint", "Connecting adds " + app.name + " to your widget."));
  }

  const reading = setup.readings[app.id];
  const cli = setup.cli[app.id];
  const cliName = app.id === "claude" ? "Claude Code" : "Codex";
  const methods = new Map();
  const more = make("div", "more-methods");
  more.append(make("h3", "", "More ways to connect"));
  if (reading) {
    const site = app.id === "codex" ? "ChatGPT usage" : app.name;
    const card = connectionCard("Use Chrome");
    const continueUsing = app.id === "perplexity" ? " You can keep working in Comet or the desktop app." : "";
    card.append(steps("Open " + site + " in Chrome and sign in if needed.",
      "Keep the tab open while Halo reads your usage." + continueUsing));
    const install = button("primary step-action", "Show extension install steps", () => openConnection(chromeLeg));
    install.id = "show-extension-steps";
    const reload = button("primary step-action", "Copy address", () => copyAddress($("chrome-address")));
    reload.id = "copy-extension-address";
    reload.prepend(icon("copy"));
    const open = connectionButton("Open " + site + " in Chrome", app, "browser");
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
    const copy = button("quiet copy-usage", "Copy usage page", async () => {
      try {
        await navigator.clipboard.writeText(address.value);
        $("setup-result").textContent = "Usage page copied. Paste it in the Chrome window where you installed Halo’s extension.";
      } catch {
        address.hidden = false;
        address.focus();
        address.select();
      }
    });
    copy.prepend(icon("copy"));
    actions.append(install, reload, open, copy);
    card.append(state, syncNote, actions, address);
    methods.set("browser", card);
  }

  if (app.id === "muse") {
    const card = connectionCard("Use the Muse app");
    const connect = connectionButton("Use the Muse app for usage", app, "muse-app");
    const state = make("p", "reading-note");
    state.id = "muse-app-reading";
    state.setAttribute("role", "status");
    card.append(museAppControl(), state, connect);
    methods.set("muse-app", card);
  }

  if (app.sources.includes("webview")) {
    const card = connectionCard("Sign in inside Halo");
    card.append(steps("Sign in to " + app.name + " in the Halo window.",
      "Halo adds the app to your widget when it reads your usage."));
    const help = make("p", "reading-note step-note", setup.webview?.[app.id]?.google_signin_message);
    help.id = "webview-google";
    const runtime = connectionLink("Get the Microsoft Edge WebView2 Runtime", setup.webview?.[app.id]?.runtime_download_url);
    runtime.id = "webview-runtime";
    const actions = make("div", "setup-actions");
    const signIn = button("primary step-action", "Sign in inside Halo", () => startWebviewSignin(app));
    signIn.id = "webview-signin";
    const saveConnection = button("primary step-action", "Save connection", () => saveWebviewConnection(app));
    saveConnection.id = "webview-save";
    const check = button("secondary", "Check usage", () => webviewAction(app, "api/check-usage"));
    check.id = "webview-check";
    const signOut = button("quiet", "Sign out", () => webviewAction(app, "api/webview-signout"));
    signOut.id = "webview-signout";
    actions.append(signIn, saveConnection, check, signOut, runtime);
    card.append(help, actions);
    methods.set("webview", card);
  }

  if (cli) {
    const card = connectionCard("Use " + cliName + " in a terminal");
    card.id = "cli-method";
    card.append(steps("Sign in with the same account you use in the desktop app.",
      "Come back and choose Check connection so Halo can find your terminal sign-in."));
    const state = make("p", "reading-note");
    state.id = "cli-reading";
    const actions = make("div", "setup-actions");
    const connect = connectionButton("Open " + cliName + " sign-in", app, "local");
    connect.id = "cli-connect";
    const install = app.id === "claude" ? "https://code.claude.com/docs/en/setup" : "https://learn.chatgpt.com/docs/cli";
    actions.append(connect, connectionLink("Install " + cliName, install), make("code", "", cli.command));
    card.append(state, actions);
    methods.set("local", card);
  }

  if (app.api_key) {
    const card = connectionCard("Use an API key");
    card.append(steps(app.api_note || "Get an API key from your provider account.",
      "Paste it below. Windows protects the key on this PC."));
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
    const connect = make("button", "primary step-action", "Connect with API key");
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
    if (reading || cli) {
      connect.classList.replace("primary", "secondary");
      connect.classList.remove("step-action");
      const extra = disclosure("Use an API key");
      extra.append(card);
      more.append(extra);
    } else {
      methods.set("api", card);
    }
  }

  if (app.related_api) {
    const service = catalog.find(item => item.id === app.related_api);
    if (service) {
      const extra = disclosure("Developer API usage");
      extra.append(make("p", "hint", "Only if you pay for API usage separately. You can display it alongside " + app.name + "."),
        button("quiet", "Set up " + service.name, () => openConnection(service.id)));
      more.append(extra);
    }
  }

  if (shortcut) {
    const card = connectionCard("Open " + app.name + " from the widget");
    card.append(steps("Add the shortcut to your widget.", "Click the app’s icon to open its website."),
      make("p", "hint", "Halo can't read usage for " + app.name +
        " yet. It will show as a shortcut you can click to open " + app.name +
        ". If you can export usage, use a local usage file."),
      connectionButton("Add shortcut", app, "shortcut"));
    methods.set("shortcut", card);
  }

  const manual = disclosure("Use a local usage file", "setup-manual");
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
  actions.append(importReading, connectionButton("Use the script’s file", app, "file", "secondary"));
  manual.append(file,
    make("pre", "usage-example", JSON.stringify({ limits: [{ label: "Weekly", used_percent: 25 }] }, null, 2)),
    fileLabel, actions);
  more.append(manual);

  box.append(...methods.values());
  const alternate = $("pass-alternate");
  let manualMethod;
  const alternateMethod = methods.has("muse-app") ? "muse-app"
    : methods.has("local") ? "local" : methods.has("webview") ? "webview" : undefined;
  const source = selectedSource(app);
  manual.open = source === "file";
  manual.addEventListener("toggle", () => {
    if (manual.isConnected) renderPassFields(app, manual.open ? "file" : shownMethod);
  });
  function showMethod(method) {
    if (shownMethod === method) return;
    shownMethod = method;
    for (const [key, card] of methods) card.hidden = key !== method;
    if (reading && alternateMethod) {
      const other = alternateMethod === "muse-app" ? "Use the Muse app instead"
        : alternateMethod === "webview" ? "Sign in inside Halo instead"
        : app.id === "claude" ? "Use Claude Code instead" : "Use the Codex terminal instead";
      alternate.textContent = method === "browser" ? other : "Use Chrome instead";
    }
    renderPassFields(app, manual.open ? "file" : method);
  }
  if (reading && alternateMethod) {
    alternate.hidden = false;
    alternate.onclick = () => {
      manual.open = false;
      manualMethod = shownMethod === "browser" ? alternateMethod : "browser";
      renderSetup();
    };
  }
  box.append(more);
  syncPassMethod = () => {
    const preferred = manualMethod ?? (webviewSignins.has(app.id) ? "webview" : activeSource(app));
    showMethod(methods.has(preferred) ? preferred : methods.keys().next().value);
  };
}

function extensionConnection() {
  if (extensionState === "outdated") return { state: "attention" };
  if (!setup.extension_present) return { state: "attention" };
  if (extensionState === "installed") return { state: "connected", note: "Detected in this Chrome profile" };
  if (Object.values(setup.readings).some(reading => reading.sampled_at)) {
    return { state: "connected", note: "A reading arrived from Chrome" };
  }
  return { state: "disconnected" };
}

function appName(app) {
  return app.id === "codex" ? "ChatGPT" : app.name;
}

const knownMeters = {
  codex: "5-hour and weekly limits", claude: "5-hour and weekly limits", gemini: "5-hour and weekly limits",
  perplexity: "Remaining searches", cursor: "Included usage", muse: "Weekly limit and extra tokens",
  grok: "Chat, image, video and voice limits", "le-chat": "Message and research limits", kimi: "Membership credits",
  "openai-api": "Monthly API spend", "anthropic-api": "Monthly API spend", "ideogram-api": "Monthly API spend",
  "runway-api": "Credit balance", "luma-api": "Credit balance", "stability-api": "Credit balance",
  "fal-api": "Credit balance", "bfl-api": "Credit balance", "recraft-api": "Credit balance",
  "vercel-ai-gateway": "Credit balance and lifetime spend", "tavily-api": "Included credits", "firecrawl-api": "Remaining credits",
  "xai-api": "Prepaid balance", "deepseek-api": "Prepaid balance", "openrouter-key": "Budget and monthly spend",
  "elicit-api": "Research usage and reset time", "context7-api": "Included requests and extra costs",
  openrouter: "Credit balance", elevenlabs: "Subscription credits", poe: "Available points",
  "kimi-code": "Coding plan limits", zai: "Coding plan limits", minimax: "Coding plan limits",
};

function renderPassFields(app, method) {
  let values;
  if (app) {
    const limits = knownMeters[app.id] || "Available usage limits";
    const fields = {
      browser: ["Chrome", limits, "This PC only"],
      local: ["Your " + localSigninName(app.id) + " sign-in", limits, "This PC only"],
      webview: ["Your sign-in inside Halo", limits, "This PC only"],
      "muse-app": ["Muse app", limits, "This PC only"],
      api: ["Your provider’s API", knownMeters[app.id] || "Available usage and spend", "Key on this PC"],
      file: ["Local usage file", "Limits in your file", "This PC only"],
      shortcut: ["App website", "A shortcut", "Your widget"],
    };
    values = fields[method];
  } else if (shownLeg === chromeLeg) {
    values = ["Chrome", "Usage from signed-in apps", "This PC only"];
  }
  $("pass-fields").replaceChildren(...(values ?? []).map((value, index) => {
    const field = make("div", "");
    field.append(make("dt", "field-name", ["Reads from", "Shows", "Stays on"][index]), make("dd", "", value));
    return field;
  }));
}

function visibleApps(entries = [...catalog, ...choicesForCustom()]) {
  const byId = new Map(entries.map(app => [app.id, app]));
  return prefs.visible.map(id => byId.get(id)).filter(Boolean);
}

function setupLegs(apps) {
  const extension = apps.some(app => activeSource(app) === "browser") ? extensionConnection()
    : { state: "notNeeded", note: "Your apps connect without Chrome." };
  const legs = [{
    id: chromeLeg, name: "Chrome extension", connection: extension,
    done: extension.state === "connected" || extension.state === "notNeeded",
  }];
  for (const app of apps) {
    const { state } = appConnection(app);
    legs.push({ id: app.id, name: appName(app), done: state === "connected" || state === "shortcut", shortcut: state === "shortcut" });
  }
  legs.push({ id: doneLeg, name: "Done", done: legs.every(leg => leg.done) });
  return legs;
}

function currentRailLeg(legs) {
  return legs.some(leg => leg.id === pickedLeg) ? pickedLeg : legs.find(leg => !leg.done)?.id ?? doneLeg;
}

function miniProgress(legs, currentLeg) {
  const next = legs.slice(legs.findIndex(leg => leg.id === currentLeg) + 1).find(leg => !leg.done)?.id;
  return new Map(legs.map((leg, index) => [leg.id, {
    step: index + 1, state: leg.id === currentLeg ? "now" : leg.id === next ? "next" : "later",
  }]));
}

function updateRailEdges() {
  const rail = $("itinerary");
  const wrap = $("itinerary-wrap");
  wrap.dataset.moreLeft = String(rail.scrollLeft > 1);
  wrap.dataset.moreRight = String(rail.scrollLeft < rail.scrollWidth - rail.clientWidth - 1);
}

function bringCurrentLegIntoView() {
  const rail = $("itinerary");
  const current = rail.querySelector("[aria-current]");
  if (current && rail.scrollWidth > rail.clientWidth) {
    const left = current.getBoundingClientRect().left;
    const lastLabel = (current.nextElementSibling ?? current).querySelector(".leg-name");
    const viewport = rail.getBoundingClientRect();
    const inset = parseFloat(getComputedStyle(rail).scrollPaddingLeft);
    const visibleLeft = viewport.left + (rail.scrollLeft > 1 ? inset : 0);
    const canScrollRight = rail.scrollLeft < rail.scrollWidth - rail.clientWidth - 1;
    const visibleRight = viewport.right - (canScrollRight ? inset : 0);
    if (left < visibleLeft - 1 || lastLabel.getBoundingClientRect().right > visibleRight + 1) {
      rail.scrollLeft += left - viewport.left - inset;
    }
  }
  updateRailEdges();
}

function renderRail(legs, currentLeg, progress, rebuild) {
  const rail = $("itinerary");
  const previous = rail.querySelector("[aria-current]");
  if (legs.length !== railLegs.length || legs.some((leg, i) => leg.id !== railLegs[i].id || leg.name !== railLegs[i].name)) {
    railLegs = legs;
    rail.replaceChildren(...legs.map(leg => {
      const control = button("leg", "", () => openConnection(leg.id));
      control.append(make("span", "leg-dot"), make("span", "rail-caption"), make("span", "leg-name", leg.name));
      return control;
    }));
  }
  legs.forEach((leg, i) => {
    const control = rail.children[i];
    const current = leg.id === currentLeg;
    control.dataset.done = String(leg.done);
    control.dataset.current = String(current);
    if (current) control.setAttribute("aria-current", "step");
    else control.removeAttribute("aria-current");
    const step = leg.id === doneLeg ? "Finish" : "Step " + (i + 1);
    const suffix = leg.connection?.state === "notNeeded" ? "Not needed" : leg.shortcut ? "Shortcut"
      : current && !leg.done ? "Now" : leg.done ? "Done" : progress.get(leg.id).state === "next" ? "Next" : "";
    const caption = suffix ? step + " · " + suffix : step;
    if (control.children[1].textContent !== caption) control.children[1].textContent = caption;
  });
  if (rebuild || previous !== rail.querySelector("[aria-current]")) bringCurrentLegIntoView();
  else updateRailEdges();
}

function renderAside(apps, progress, rebuild) {
  const list = $("setup-app-list");
  if (rebuild || apps.length !== asideApps.length || apps.some((app, i) => app.id !== asideApps[i])) {
    asideApps = apps.map(app => app.id);
    list.replaceChildren(...apps.map(app => {
      const control = button("", "", () => openConnection(app.id));
      miniPass(app, control);
      return control;
    }));
  }
  apps.forEach((app, i) => {
    const row = list.children[i];
    row.querySelector(".logo").style.setProperty("--app-color", accent(app));
    updateMiniPass(app, row, progress, true);
  });
}

function renderSetup(rebuild = false) {
  const entries = [...catalog, ...choicesForCustom()];
  const byId = new Map(entries.map(app => [app.id, app]));
  const visible = visibleApps(entries);
  const legs = setupLegs(visible);
  const allDone = legs.at(-1).done;
  if (typeof pickedLeg === "string" && !byId.has(pickedLeg)) pickedLeg = undefined;
  const current = currentRailLeg(legs);
  const wanted = pickedLeg ?? current;
  const oldApp = byId.get(shownLeg);
  const oldState = oldApp && appConnection(oldApp).state;
  const badge = $("pass-stamp");
  // Let the current app show its first connected stamp before moving on.
  if (!rebuild && !pickedLeg && advanceSetup === undefined && shownLeg !== wanted && oldState === "connected" &&
      badge.dataset.state !== "connected" && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    advanceSetup = setTimeout(() => {
      advanceSetup = undefined;
      if (view === "setup") renderSetup();
    }, 400);
  }
  const leg = advanceSetup === undefined ? wanted : shownLeg;
  const changedLeg = shownLeg !== leg;
  const currentRail = legs.some(item => item.id === leg) ? leg : current;
  const progress = miniProgress(legs, currentRail);
  renderRail(legs, currentRail, progress, rebuild);
  renderAside(visible, progress, rebuild);
  const app = byId.get(leg);
  const chrome = leg === chromeLeg;
  const finished = leg === doneLeg;
  const onPass = $("setup-title").closest("section").contains(document.activeElement);
  const restoreFocus = changedLeg && onPass && document.activeElement !== $("setup-app");
  if (rebuild) renderPicker(entries);
  if (changedLeg || rebuild) {
    badge.classList.remove("landing");
    shownLeg = leg;
    setupApp = app?.id ?? "";
    $("setup-result").textContent = "";
    const mark = app ? logo(app) : make("span", "logo");
    if (!app) mark.append(icon(chrome ? "browser" : "check"));
    $("pass-mark").replaceChildren(mark);
    $("pass-name").textContent = app?.name ?? (chrome ? "Chrome extension" : allDone ? "Setup complete" : "Finish setup");
    const alternate = $("pass-alternate");
    alternate.hidden = !chrome;
    alternate.onclick = chrome ? () => openConnection(prefs.visible[0] ?? doneLeg) : null;
    if (chrome) alternate.textContent = "My apps don't use Chrome";
    renderInstructions(app);
    if (!app) renderPassFields();
  }
  syncPassMethod?.();
  const connection = app ? appConnection(app, shownMethod === "webview" ? "webview" : undefined)
    : chrome ? legs[0].connection : { state: allDone ? "connected" : "waiting" };
  const settled = connection.state === "connected" &&
    (shownMethod === "webview" || shownMethod === "local" && activeSource(app) === "local");
  const readingStatus = connection.sampled ? "Updated " + readingAge(connection.sampled) : connection.note ?? "";
  // A connected pass has nothing left to finish, so drop the terminal sign-in prompt.
  if (settled && $("setup-result").textContent.startsWith("Finish signing in")) $("setup-result").textContent = "";
  if ($("setup-app").value !== setupApp) $("setup-app").value = setupApp;
  $("setup-title").textContent = app ? settled ? appName(app) + " is connected" : "Connect " + appName(app)
    : chrome ? "Add the Chrome extension" : allDone ? "You're all set" : "Finish setup";
  $("first-run-welcome").hidden = !firstRun || settled;
  $("setup-guidance").textContent = app
    ? settled ? readingStatus : isShortcutOnly(app) ? "Open this app straight from your widget."
      : shownMethod === "browser" ? "Halo can read usage from the page where you’re already signed in."
        : "Connect your account to see usage on the widget."
    : chrome ? "Add it once in the Chrome profile where you sign in to your apps."
      : allDone ? "Your widget is ready. You can connect more apps or change what it shows any time."
        : "Choose an unfinished step above to finish setting up your widget.";
  if (finished) $("pass-name").textContent = allDone ? "Setup complete" : "Finish setup";
  $("setup-chrome").hidden = !chrome;
  $("app-instructions").hidden = !app;
  $("setup-done").hidden = !finished;
  $("pass-status").textContent = readingStatus;
  $("auto-check").hidden = finished;
  $("check-connection").hidden = finished || shownMethod === "webview";
  const options = $("setup-options");
  options.hidden = !app;
  if (app) options.setAttribute("aria-label", "Options for " + app.name);
  badge.closest(".pass").dataset.current = String(leg === currentRail && !finished && !legs.find(item => item.id === leg).done);
  stamp(badge, connection.state, Boolean(app && !changedLeg && !rebuild));
  renderMethodStatus(settled);
  if (restoreFocus) $("setup-title").focus();
}

function updateExtensionState() {
  const version = extensionVersion(extensionProfile?.version) ?? extensionVersion(setup.chrome_version);
  const bundled = extensionVersion(setup.bundled_extension_version);
  const outdated = extensionProfile !== undefined && version !== null && bundled !== null && isOlderVersion(version, bundled);
  const isChrome = /Chrome\//.test(navigator.userAgent) && !/(Edg|OPR)\//.test(navigator.userAgent);
  if (extensionProfile === null && !isChrome) extensionState = "other-browser";
  else if (outdated) extensionState = "outdated";
  else if (extensionProfile) extensionState = "installed";
  else extensionState = extensionProfile === null ? "missing" : "checking";

  const warning = outdated ? "Your Halo extension is out of date (" + version + "; this Halo includes " + bundled +
    "). Open chrome://extensions and click Reload on Halo." : "";
  const note = $("extension-outdated");
  note.hidden = !outdated;
  if (note.textContent !== warning) note.textContent = warning;
  $("extension-installed").hidden = extensionState !== "installed";
  $("extension-folder").value = setup.extension_folder ?? "";
  $("copy-folder").disabled = !setup.extension_present;
  $("extension-missing").hidden = setup.extension_present;
}

function renderMethodStatus(settled) {
  const outdated = extensionState === "outdated";
  const warning = $("extension-outdated").textContent;
  const installed = extensionState === "installed";
  const desktop = $("muse-app-reading");
  if (desktop) {
    const connection = appConnection(catalog.find(app => app.id === "muse"), "muse-app");
    const text = connection.sampled ? "Last reading from the Muse app " + lastReading(connection.sampled) : connection.note;
    if (desktop.textContent !== text) desktop.textContent = text;
  }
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
    browser.classList.toggle("step-note", extensionState === "missing" || extensionState === "other-browser");
    const note = $("browser-sync-error");
    if (note.textContent !== (syncError ?? "")) note.textContent = syncError ?? "";
    note.hidden = !syncError;
    $("show-extension-steps").hidden = installed || outdated;
    $("copy-extension-address").hidden = !outdated;
    $("open-usage-chrome").className = installed ? "primary step-action" : "secondary";
  }
  const cli = $("cli-reading");
  if (cli) {
    const ready = localSignin(setupApp);
    const connected = settled && shownMethod === "local";
    const label = ready ? "Saved terminal sign-in found." : "Halo is waiting for you to sign in through the terminal.";
    if (cli.textContent !== label) cli.textContent = label;
    cli.dataset.recent = String(Boolean(ready));
    const card = $("cli-method");
    const name = localSigninName(setupApp);
    const heading = card.querySelector("h3");
    // A found sign-in that is already the source (or picked by Automatic) needs no action while waiting.
    const source = prefs.providers[setupApp]?.source ?? "automatic";
    const inUse = ready && (source === "local" || source === "automatic");
    heading.hidden = connected || inUse;
    heading.textContent = ready ? "Use your " + name + " sign-in" : "Use " + name + " in a terminal";
    card.querySelector(".setup-steps").hidden = ready;
    for (const node of card.querySelectorAll(".setup-actions a, .setup-actions code")) node.hidden = ready;
    cli.hidden = connected || ready && prefs.providers[setupApp]?.source !== "local";
    const action = $("cli-connect");
    action.hidden = connected || inUse;
    action.textContent = ready ? "Use my " + name + " sign-in" : "Open " + name + " sign-in";
  }
  const signIn = $("webview-signin");
  if (signIn) {
    const session = setup.webview?.[setupApp];
    const attempt = webviewSignins.get(setupApp);
    const waiting = attempt?.starting || Boolean(attempt?.ticket);
    const signedIn = session?.session_present && session.sync_error !== "signed_out";
    const card = signIn.closest(".setup-method");
    card.querySelector("h3").hidden = settled && shownMethod === "webview";
    card.querySelector(".setup-steps").hidden = settled && shownMethod === "webview";
    signIn.hidden = Boolean(signedIn || attempt?.save);
    signIn.disabled = Boolean(waiting);
    $("webview-save").hidden = !attempt?.save;
    $("webview-save").disabled = Boolean(attempt?.saving);
    $("webview-google").hidden = Boolean(signedIn || !session?.google_signin_message);
    $("webview-check").hidden = !session?.session_present;
    $("webview-signout").hidden = !session?.session_present;
    $("webview-runtime").hidden = !attempt?.runtimeMissing;
  }
  const api = $("api-reading");
  if (api) {
    const ready = setup.api[setupApp];
    const label = ready ? "API key available to Halo." : "Halo is waiting for the API key.";
    if (api.textContent !== label) api.textContent = label;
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

function updateConnections() {
  for (const control of document.querySelectorAll(".muse-app-control")) updateMuseAppControl(control);
  updateExtensionState();
  if (view === "setup") renderSetup();
  if (view === "widget") {
    const apps = visibleApps();
    const legs = setupLegs(apps);
    const progress = miniProgress(legs, currentRailLeg(legs));
    for (const app of apps) {
      const row = $("widget-list").querySelector('[data-app="' + CSS.escape(app.id) + '"]');
      if (row) updateMiniPass(app, row, progress, true);
    }
  } else if (view === "library") {
    for (const app of [...catalog, ...choicesForCustom()]) {
      const row = $("app-list").querySelector('[data-app="' + CSS.escape(app.id) + '"]');
      if (row) updateLibraryPass(app, row, true);
    }
  }
}

async function checkConnection(refresh = false, supersede = false) {
  if (!prefs) return;
  void checkCurrentChromeProfile();
  if (pendingConnection && !refresh && !supersede) return;
  const pending = refresh && setupApp ? request("api/check-usage", { id: setupApp }) : request("api/setup");
  pendingConnection = pending;
  try {
    const data = await pending;
    if (pending !== pendingConnection) return;
    const previewChanged = setup.muse_app?.automatic !== data.muse_app?.automatic
      || JSON.stringify([setup.preview, setup.local_signins]) !== JSON.stringify([data.preview, data.local_signins]);
    setup = data;
    renderUpdateBanner();
    updateConnections();
    if (previewChanged) updatePreview();
    finishWebviewSignins();
  } catch {
    // The request already reports a closed settings page.
  } finally {
    if (pending === pendingConnection) pendingConnection = undefined;
  }
}

async function startWebviewSignin(app) {
  const source = selectedSource(app) === "automatic" ? "automatic" : "webview";
  const attempt = { starting: true, source };
  webviewSignins.set(app.id, attempt);
  updateConnections();
  try {
    const data = await request("api/webview-signin", { id: app.id });
    if (!data.opened || !data.ticket) throw new Error("Halo could not open the sign-in window.");
    attempt.ticket = data.ticket;
    attempt.expires = Date.now() + 16 * 60 * 1000;
  } catch (error) {
    attempt.error = error.message;
  } finally {
    attempt.starting = false;
    updateConnections();
  }
  if (attempt.ticket) void checkConnection(false, true);
}

function finishWebviewSignins() {
  for (const [id, attempt] of webviewSignins) {
    if (!attempt.ticket) continue;
    const session = setup.webview?.[id];
    const result = session?.signin?.ticket === attempt.ticket && session.signin.status;
    const connected = result === "connected" && session.session_present && session.sampled_at;
    if ((!result || result === "pending" || result === "connected" && !connected) && Date.now() < attempt.expires) continue;
    delete attempt.ticket;
    if (connected) {
      attempt.save = true;
      const app = catalog.find(app => app.id === id);
      if (!saving) void saveWebviewConnection(app);
    } else if (result === "cancelled") {
      attempt.note = "Sign-in cancelled.";
    } else {
      attempt.runtimeMissing = result === "runtime_missing";
      attempt.error = {
        runtime_missing: "Install the Microsoft Edge WebView2 Runtime to sign in inside Halo.",
        loader_missing: "Halo couldn’t load WebView2. Extract all the files from the Halo ZIP and try again.",
        busy: "Wait for the usage check to finish, then try signing in again.",
      }[result] ?? "Halo couldn’t finish signing in. Try again.";
    }
    updateConnections();
  }
}

async function saveWebviewConnection(app) {
  const attempt = webviewSignins.get(app.id);
  if (saving || !attempt?.save) return;
  saving = true;
  attempt.saving = true;
  $("save").disabled = true;
  $("discard").disabled = true;
  try {
    for (let retry = 0; ; retry++) {
      const current = await request("api/state");
      const session = current.setup.webview?.[app.id];
      if (!session?.session_present || session.sync_error === "signed_out") {
        attempt.save = false;
        throw new Error("Sign in inside Halo again to save this connection.");
      }
      const connect = preferences => {
        if (!preferences.visible.includes(app.id)) preferences.visible.push(app.id);
        preferences.providers[app.id] = { ...preferences.providers[app.id], source: attempt.source };
      };
      connect(current.preferences);
      try {
        const saved = await request("api/preferences", { revision: current.revision, preferences: current.preferences });
        if (dirty) {
          connect(prefs);
          // Keep an older draft revision if another tab changed its base.
          if (current.revision === revision) revision = saved.revision;
        } else {
          prefs = saved.preferences;
          revision = saved.revision;
        }
        webviewSignins.delete(app.id);
        // Resume the itinerary after this pass lands its first Connected stamp.
        if (view === "setup" && shownMethod === "webview" && shownLeg === app.id && pickedLeg === app.id) pickedLeg = undefined;
        if (view === "widget" || view === "library") renderApps();
        updatePreview();
        break;
      } catch (error) {
        if (error.httpStatus !== 409 || retry) throw error;
      }
    }
  } catch (error) {
    attempt.error = error.message;
  } finally {
    attempt.saving = false;
    saving = false;
    $("save").disabled = !dirty;
    $("discard").disabled = false;
    updateConnections();
  }
}

async function webviewAction(app, route) {
  try {
    const data = await request(route, { id: app.id, source: "webview" });
    pendingConnection = undefined;
    setup = data;
    if (route === "api/webview-signout") webviewSignins.delete(app.id);
    updateConnections();
    updatePreview();
    if (setupApp === app.id) {
      $("setup-result").textContent = route === "api/check-usage" ? "Checking usage inside Halo…" : "Signed out inside Halo.";
    }
  } catch (error) {
    if (setupApp === app.id && !(error instanceof SettingsClosed)) $("setup-result").textContent = error.message;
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
    } else if (method === "muse-app") {
      result.textContent = "Halo will read usage from Muse when the app is connected.";
    } else if (method === "file") {
      result.textContent = reading ? "Reading imported. Halo will display it in the widget."
        : "Halo will read usage from the file shown above.";
    } else {
      result.textContent = app.name + " shortcut added to your widget.";
    }
    void checkConnection(false, true);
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
  if (!prefs || saving) return;
  view = next;
  expanded = undefined;
  clearTimeout(advanceSetup);
  advanceSetup = undefined;
  $("app-list").replaceChildren();
  $("widget-list").replaceChildren();
  for (const section of ["widget", "library", "setup"]) $("view-" + section).hidden = section !== view;
  $("itinerary-wrap").hidden = view !== "setup";
  for (const tab of document.querySelectorAll(".navigation button")) {
    if (tab.dataset.view === view) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  }
  if (view === "setup") {
    updateExtensionState();
    renderSetup(true);
    void checkConnection();
  } else {
    renderApps();
    if (view === "widget") updatePreview();
    void checkConnection();
  }
  if (focus) {
    window.scrollTo(0, 0);
    $("view-" + view).querySelector("h1").focus();
  }
}

function openAppOptions(id) {
  const app = [...catalog, ...choicesForCustom()].find(entry => entry.id === id);
  const mark = view === "setup" ? $("pass-mark").querySelector(".logo")
    : $("app-list").querySelector('[data-app="' + CSS.escape(id) + '"] .logo');
  if (!app || !mark) return;
  optionsApp = id;
  $("app-options-title").textContent = "Options for " + app.name;
  $("app-options-body").replaceChildren(providerOptions(app, mark));
  const dialog = $("app-options-dialog");
  if (!dialog.open) dialog.showModal();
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
  if (view === "setup") renderSetup(true);
  else renderApps();
  if (view === "widget") $("button-" + id)?.focus();
  else openAppOptions(id);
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
    // A 403 means the page is still live but refused this request (for example, more than 64 KB of preferences).
    if (response?.status === 403) {
      const error = new Error("Halo refused the change. It may be too large to save.");
      error.httpStatus = 403;
      throw error;
    }
    $("load-error").hidden = false;
    throw new SettingsClosed("Settings page closed", { cause });
  }
  $("load-error").hidden = true;
  if (!response.ok) {
    const error = new Error(data.error ?? "Halo could not save the change.");
    error.httpStatus = response.status;
    throw error;
  }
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
    showSaveBar();
    status("Saved to Halo");
    updateAlertOptions();
    updatePillColour();
    renderUpdateBanner();
    void checkConnection();
    updatePreview();
    if (view === "setup") {
      renderSetup(true);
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
    if (!dirty) document.querySelector(".navigation [aria-current]")?.focus();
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
    showSaveBar();
    document.querySelector(".navigation").hidden = false;
    firstRun = data.first_run;
    status(reload ? "Saved settings restored" : "");
    $("startup").checked = data.startup;
    for (const key of ["layout", "detail"]) $(key).value = prefs[key];
    updateAlertOptions();
    updatePillColour();
    $("alert-threshold").value = "";
    alertError("");
    $("check-for-updates").checked = prefs.check_for_updates;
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
$("clear-search").addEventListener("click", () => {
  $("search").value = "";
  $("search").focus();
  renderApps();
});
for (const control of document.querySelectorAll("[data-view]")) {
  control.addEventListener("click", () => switchView(control.dataset.view));
}
for (const control of document.querySelectorAll("[data-copy]")) {
  control.addEventListener("click", () => copyAddress($(control.dataset.copy)));
}
for (const key of ["layout", "detail"]) {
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
for (const id of ["pill-windows", "alerts"]) {
  const toggle = $(id + "-toggle");
  toggle.value = "hide";
  toggle.addEventListener("change", () => {
    const expanded = toggle.value === "show";
    $(id + "-group").hidden = !expanded;
    toggle.setAttribute("aria-expanded", String(expanded));
  });
}
$("add-alert").addEventListener("click", addAlert);
$("alert-threshold").addEventListener("input", () => alertError(""));
$("alert-threshold").addEventListener("keydown", event => {
  if (event.key === "Enter") addAlert();
});
for (const swatch of $("pill-colours").querySelectorAll(".swatch")) {
  const colour = swatch.dataset.pillColor;
  swatch.style.setProperty("--swatch", colour);
  swatch.addEventListener("click", () => changePillColour(colour));
}
$("pill-color").addEventListener("input", event => changePillColour(event.target.value));
$("check-for-updates").addEventListener("change", event => {
  prefs.check_for_updates = event.target.checked;
  changed();
});
$("add-another-app").addEventListener("click", event => {
  const picker = $("setup-app");
  picker.hidden = !picker.hidden;
  event.currentTarget.setAttribute("aria-expanded", String(!picker.hidden));
  if (!picker.hidden) {
    picker.value = "";
    picker.focus();
  }
});
$("setup-app").addEventListener("change", event => openConnection(event.target.value || undefined));
$("check-connection").addEventListener("click", () => checkConnection(true));
$("setup-options").addEventListener("click", () => {
  pickedLeg = setupApp;
  openAppOptions(setupApp);
});
$("close-app-options").addEventListener("click", () => $("app-options-dialog").close());
$("app-options-dialog").addEventListener("close", () => {
  if (view === "setup") {
    ($("setup-options").hidden ? $("setup-title") : $("setup-options")).focus();
  } else if (view === "library") {
    const action = $("app-list").querySelector('[data-app="' + CSS.escape(optionsApp) + '"] .library-action > *');
    (action ?? $("add-custom")).focus();
  }
  $("app-options-body").replaceChildren();
});
$("itinerary").addEventListener("scroll", updateRailEdges);
window.addEventListener("resize", () => {
  if (view === "setup") bringCurrentLegIntoView();
});
const previewStage = $("preview-stage");
let previewPointerDown = false;
function hideUnfocusedPreview() {
  if (!previewPointerDown && !previewStage.contains(document.activeElement) && !previewStage.matches(":hover")) {
    $("preview-hover").hidden = true;
  }
}
document.addEventListener("pointerdown", () => { previewPointerDown = true; }, true);
for (const event of ["pointerup", "pointercancel"]) {
  document.addEventListener(event, () => {
    previewPointerDown = false;
    // Closing the card moves the controls below it. Let the click land first.
    setTimeout(hideUnfocusedPreview, 0);
  }, true);
}
previewStage.addEventListener("pointerleave", hideUnfocusedPreview);
previewStage.addEventListener("focusout", () => queueMicrotask(hideUnfocusedPreview));
for (const placeholder of document.querySelectorAll("[data-icon]")) {
  placeholder.append(icon(placeholder.dataset.icon));
}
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
  void checkConnection();
}

setInterval(() => {
  if (view === "setup") refreshPage();
}, 5000);
setInterval(() => {
  if ([...webviewSignins.values()].some(attempt => attempt.ticket)) void checkConnection();
}, 1200);
setInterval(() => {
  if (view !== "setup") refreshPage();
}, 30_000);
window.addEventListener("focus", refreshPage);
document.addEventListener("visibilitychange", refreshPage);
void load();
