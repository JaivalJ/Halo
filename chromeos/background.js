importScripts("core.js", "readers.js");
const R = globalThis.Ringlet;
const EVERY = 5; // minutes
const inFlight = new Map();
let publishing = Promise.resolve();
let alerting = Promise.resolve();

// Content scripts may read the finished view, never the keys or settings.
const locked = Promise.all([
  chrome.storage.local.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" }),
  chrome.storage.session.setAccessLevel({ accessLevel: "TRUSTED_AND_UNTRUSTED_CONTEXTS" }),
]).catch(console.warn);

async function getPrefs() {
  const { prefs } = await chrome.storage.local.get("prefs");
  return { ...R.DEFAULTS, ...prefs };
}
const allowed = async app => app.origins.length === 0 || chrome.permissions.contains({ origins: app.origins });

async function refresh(id, { force = false } = {}) {
  if (inFlight.has(id)) return inFlight.get(id);
  const job = readOne(id, force).finally(() => inFlight.delete(id));
  inFlight.set(id, job);
  return job;
}

async function readOne(id, force) {
  const prefs = await getPrefs();
  const app = R.find(id, prefs);
  if (!app || app.kind === "shortcut" || !prefs.order.includes(id)) return;
  const slot = "r:" + id;
  const stored = await chrome.storage.local.get([slot, "key:" + id]);
  const last = stored[slot] ?? {};
  // A provider that asked us to slow down is left alone, even when you press Refresh.
  if (last.retryAt > R.now() && (!force || last.error === "rate_limited")) return;
  const next = result => save(slot, id, last, result);
  if (!await allowed(app)) return next({ error: "no_access" });

  if (app.kind === "api") {
    const key = stored["key:" + id];
    return next(key ? await RingletReaders.run(id, { base: app.base, key }) : { error: "bad_key" });
  }
  const options = prefs.options[id] ?? {};
  let result = await fromTab(app, options);
  if (!result && app.tabOnly) result = { error: "open_tab" };
  result ??= await RingletReaders.run(id, { base: app.base, options });
  return next(result);
}

async function fromTab(app, options) {
  const tabs = (await chrome.tabs.query({ url: app.origins, status: "complete" })).filter(tab => !tab.discarded && !tab.frozen);
  tabs.sort((a, b) => (b.lastAccessed ?? 0) - (a.lastAccessed ?? 0));
  for (const tab of tabs.slice(0, 2)) {
    try {
      const target = { tabId: tab.id };
      await chrome.scripting.executeScript({ target, files: ["readers.js"] });
      const [frame] = await chrome.scripting.executeScript({
        target,
        func: (id, ctx) => globalThis.RingletReaders.run(id, {
          ...ctx, base: location.origin, inTab: true, accountPath: /^\/u\/\d+(?=\/|$)/.exec(location.pathname)?.[0],
        }),
        args: [app.id, { options }],
      });
      if (frame?.result && frame.result.error !== "open_tab") return frame.result;
    } catch { /* The tab is asleep, closing or on an error page. */ }
  }
  return null;
}

async function save(slot, id, last, result) {
  // The app may have been removed while the request was running.
  if (!(await getPrefs()).order.includes(id)) return;
  const at = R.now();
  let reading;
  if (result.limits) {
    reading = { plan: result.plan, limits: result.limits, at };
  } else {
    const fails = (last.fails ?? 0) + 1;
    const wait = result.error === "rate_limited" ? Math.max(result.retry ?? 0, 900 * 2 ** Math.min(fails - 1, 2))
      : Math.min(3600, 300 * 2 ** Math.min(fails - 1, 4));
    reading = { ...last, error: result.error, accounts: result.accounts ?? null, fails, retryAt: at + wait - 30 };
  }
  await chrome.storage.local.set({ [slot]: reading });
}

async function refreshAll(options) {
  const { order } = await getPrefs();
  await Promise.allSettled(order.map(id => refresh(id, options)));
}

async function buildView() {
  const all = await chrome.storage.local.get(null);
  const prefs = { ...R.DEFAULTS, ...all.prefs };
  const apps = prefs.order.flatMap(id => {
    const app = R.find(id, prefs);
    if (!app) return [];
    const { plan = null, limits = [], at = null, error = null } = all["r:" + id] ?? {};
    return [{ id, name: app.name, color: app.color, icon: app.icon, open: app.open, kind: app.kind, plan, limits, at, error }];
  });
  return { apps, show: prefs.show, focus: prefs.focus, position: all.pill?.position ?? null, hidden: all.pill?.hidden ?? [] };
}

function publish() {
  publishing = publishing.catch(() => {}).then(async () => {
    await locked;
    const view = await buildView();
    await chrome.storage.session.set({ view });
    await paintIcon(view);
    return view;
  });
  return publishing;
}

function checkAlerts() {
  alerting = alerting.catch(() => {}).then(async () => {
    const [view, prefs, { fired = {} }] = await Promise.all([buildView(), getPrefs(), chrome.storage.local.get("fired")]);
    const result = R.alerts(view.apps, prefs.alerts, fired);
    await chrome.storage.local.set({ fired: result.fired });
    for (const { app, limit } of result.due) {
      const resets = limit.resets ? ` Resets in ${R.countdown(limit.resets - R.now())}.` : "";
      await chrome.notifications.create(`app:${app.id}:${limit.label}`, {
        type: "basic", iconUrl: "icons/128.png", title: `${app.name}: ${Math.round(R.percent(limit))}% used`,
        message: `${limit.label} limit.${resets}`,
      });
    }
  });
  return alerting;
}

async function paintIcon(view) {
  let top = null;
  for (const app of view.apps) {
    if (!app.at || R.now() - app.at > R.STALE) continue;
    const limit = R.headline(app);
    const used = limit && R.percent(limit);
    if (Number.isFinite(used) && (!top || used > top.used)) top = { used, app, limit };
  }
  const imageData = {};
  for (const size of [16, 32]) {
    const g = new OffscreenCanvas(size, size).getContext("2d");
    const line = size * 0.2, mid = size / 2, radius = mid - line / 2 - size * 0.03;
    g.lineWidth = line; g.lineCap = "round";
    g.strokeStyle = "#8a93a3"; g.globalAlpha = 0.45;
    g.beginPath(); g.arc(mid, mid, radius, 0, Math.PI * 2); g.stroke();
    g.globalAlpha = 1;
    if (top && top.used > 0) {
      g.strokeStyle = { ok: "#12b5a5", warn: "#f2a31b", high: "#ef5350" }[R.level(top.used)];
      g.beginPath(); g.arc(mid, mid, radius, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * Math.min(top.used, 99.9) / 100); g.stroke();
    }
    imageData[size] = g.getImageData(0, 0, size, size);
  }
  await chrome.action.setIcon({ imageData });
  const urgent = top && top.used >= 90;
  await chrome.action.setBadgeText({ text: urgent ? String(Math.round(top.used)) : "" });
  if (urgent) await chrome.action.setBadgeBackgroundColor({ color: "#c62828" });
  await chrome.action.setTitle({ title: top ? `Ringlet: ${top.app.name} ${top.limit.label} ${Math.round(top.used)}% used` : "Ringlet" });
}

// Keep the two on-page scripts in step with what you've connected and allowed.
let syncing = Promise.resolve();
function syncScripts() {
  syncing = syncing.catch(() => {}).then(async () => {
    const prefs = await getPrefs();
    const matches = [];
    for (const id of prefs.order) {
      const app = R.find(id, prefs);
      if (app?.kind === "web" && await allowed(app)) matches.push(...app.origins);
    }
    const wanted = [];
    if (matches.length) wanted.push({ id: "ping", js: ["ping.js"], matches, runAt: "document_idle" });
    const everywhere = ["https://*/*", "http://*/*"];
    if (prefs.pill && await chrome.permissions.contains({ origins: everywhere })) {
      wanted.push({ id: "pill", js: ["core.js", "view.js", "pill.js"], matches: everywhere, runAt: "document_idle" });
    }
    const old = await chrome.scripting.getRegisteredContentScripts();
    const shape = list => JSON.stringify(list.map(s => [s.id, [...s.matches].sort()]).sort());
    if (shape(old) === shape(wanted)) return;
    if (old.length) await chrome.scripting.unregisterContentScripts();
    if (wanted.length) await chrome.scripting.registerContentScripts(wanted);
    // Registered scripts only reach pages loaded later, so show the pill on the current page now.
    if (wanted.some(s => s.id === "pill") && !old.some(s => s.id === "pill")) {
      for (const tab of await chrome.tabs.query({ url: everywhere, status: "complete" })) {
        if (!tab.discarded) chrome.scripting.executeScript({ target: { tabId: tab.id }, files: ["core.js", "view.js", "pill.js"] }).catch(() => {});
      }
    }
  });
  return syncing;
}

async function openFloat() {
  const url = chrome.runtime.getURL("float.html");
  const [existing] = await chrome.runtime.getContexts({ contextTypes: ["TAB"], documentUrls: [url] });
  if (existing) return chrome.windows.update(existing.windowId, { state: "normal", focused: true });
  return chrome.windows.create({ url, type: "popup", width: 340, height: 420 });
}

let assets;
async function pillAssets() {
  assets ??= (async () => {
    const css = await (await fetch("view.css")).text();
    const icons = {};
    for (const name of new Set(R.CATALOG.map(app => app.icon))) {
      const bytes = new Uint8Array(await (await fetch(`brands/${name}.png`)).arrayBuffer());
      icons[name] = "data:image/png;base64," + btoa(String.fromCharCode(...bytes));
    }
    return { css, icons };
  })();
  return assets;
}

async function start() {
  await locked;
  await chrome.alarms.create("refresh", { periodInMinutes: EVERY });
  await syncScripts();
  await publish();
  await refreshAll();
}

chrome.runtime.onInstalled.addListener(({ reason }) => {
  start();
  if (reason === "install") chrome.runtime.openOptionsPage();
});
chrome.runtime.onStartup.addListener(start);
chrome.alarms.onAlarm.addListener(async () => { await refreshAll(); await publish(); });
chrome.permissions.onRemoved.addListener(syncScripts);
chrome.permissions.onAdded.addListener(syncScripts);
chrome.commands.onCommand.addListener(command => { if (command === "float") openFloat(); });

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local") return;
  const keys = Object.keys(changes);
  if (keys.some(key => key === "prefs" || key === "pill" || key.startsWith("r:"))) publish();
  if (keys.some(key => key.startsWith("r:")) || changes.prefs) checkAlerts();
  if (changes.prefs) syncScripts();
});

chrome.notifications.onClicked.addListener(async note => {
  const app = R.find(note.split(":")[1], await getPrefs());
  chrome.notifications.clear(note);
  if (app) chrome.tabs.create({ url: app.open });
});

const lastVisit = new Map();
const pageMessages = {
  async visited(_, sender) {
    const app = R.CATALOG.find(a => a.kind === "web" && a.origins.includes(sender.origin + "/*"));
    if (!app || Date.now() - (lastVisit.get(app.id) ?? 0) < 60000) return;
    lastVisit.set(app.id, Date.now());
    await refresh(app.id, { force: true });
  },
  assets: pillAssets,
  view: publish,
  async open({ id }) {
    const app = R.find(id, await getPrefs());
    if (app) await chrome.tabs.create({ url: app.open });
  },
  async "move-pill"({ position }) {
    if (!Number.isFinite(position?.y) || !["left", "right"].includes(position.side)) return;
    const { pill } = await chrome.storage.local.get("pill");
    await chrome.storage.local.set({ pill: { ...pill, position: { side: position.side, y: Math.min(1, Math.max(0, position.y)) } } });
  },
  async "hide-pill"(_, sender) {
    const { pill } = await chrome.storage.local.get("pill");
    const hidden = new Set(pill?.hidden).add(new URL(sender.origin).hostname);
    await chrome.storage.local.set({ pill: { ...pill, hidden: [...hidden] } });
  },
};
const extensionMessages = {
  ...pageMessages,
  refresh: ({ id }) => id ? refresh(id, { force: true }) : refreshAll({ force: true }),
  float: openFloat,
};

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  const own = sender.origin === location.origin;
  const handler = Object.hasOwn(own ? extensionMessages : pageMessages, message?.type) && (own ? extensionMessages : pageMessages)[message.type];
  if (!handler || (!own && sender.frameId !== 0)) return;
  Promise.resolve(handler(message, sender)).then(respond, error => { console.warn(error); respond(null); });
  return true;
});
