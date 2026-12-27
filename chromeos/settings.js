const R = Ringlet, { h, pageContext } = RingletView;
const $ = id => document.getElementById(id);
const EVERYWHERE = { origins: ["https://*/*", "http://*/*"] };
let state = {}, keyFormFor = null, busy = new Set();

async function load() {
  const all = await chrome.storage.local.get(null);
  state = { prefs: { ...R.DEFAULTS, ...all.prefs }, all };
  render();
}
async function change(edit) {
  const { prefs } = await chrome.storage.local.get("prefs");
  const next = structuredClone({ ...R.DEFAULTS, ...prefs });
  edit(next);
  await chrome.storage.local.set({ prefs: next });
}
const say = text => { $("live").textContent = text; };

async function check(id) {
  busy.add(id); render();
  await chrome.runtime.sendMessage({ type: "refresh", id }).catch(() => {});
  busy.delete(id);
  await load();
  const app = R.find(id, state.prefs), reading = state.all["r:" + id];
  say(reading?.error ? R.errorText(reading.error, app.name) : `${app.name} connected`);
}

// The permission prompt has to come first: Chrome only shows it straight after a click.
async function connect(app, key) {
  if (!await chrome.permissions.request({ origins: app.origins })) { say(`${app.name} wasn’t connected`); return; }
  if (key) await chrome.storage.local.set({ ["key:" + app.id]: key });
  keyFormFor = null;
  await change(p => { if (!p.order.includes(app.id)) p.order.push(app.id); });
  await load();
  await check(app.id);
}

async function remove(app) {
  await change(p => { p.order = p.order.filter(id => id !== app.id); delete p.options[app.id]; delete p.custom[app.id]; });
  await chrome.storage.local.remove(["r:" + app.id, "key:" + app.id]);
  // The on-page pill relies on access to all sites, so only hand back access when it's off.
  if (app.origins.length && !state.prefs.pill) await chrome.permissions.remove({ origins: app.origins }).catch(() => {});
  await load();
  say(`${app.name} removed`);
}

const logo = app => h("span", { class: "logo" }, app.icon ? h("img", { src: pageContext.icon(app.icon), alt: "" }) : app.name.slice(0, 1).toUpperCase());

function keyForm(app) {
  return h("form", { onsubmit: event => { event.preventDefault(); connect(app, event.target.key.value.trim()); } },
    h("input", { type: "password", name: "key", placeholder: "Paste your key", "aria-label": `${app.name} key`, autocomplete: "off", required: true, spellcheck: "false" }),
    h("button", { class: "btn main" }, "Save key"),
    h("a", { href: app.open, target: "_blank" }, "Get a key"));
}

function mine(app, index, order) {
  const reading = state.all["r:" + app.id] ?? {};
  const working = busy.has(app.id);
  const good = !working && !reading.error && reading.at;
  const text = app.kind === "shortcut" ? "Shortcut" : working ? "Checking…" : reading.error ? R.errorText(reading.error, app.name)
    : reading.at ? `${reading.limits.map(l => `${l.label} ${R.value(l, state.prefs.show)}`).join(", ")}` : "Waiting for a reading";
  const move = by => change(p => { const i = p.order.indexOf(app.id); p.order.splice(i, 1); p.order.splice(i + by, 0, app.id); });
  const fix = { signed_out: "Sign in", open_tab: "Open site" }[reading.error];
  return h("div", { class: "row" }, logo(app),
    h("div", { class: "about" }, h("strong", {}, app.name), h("span", { class: good ? "good" : reading.error && !working ? "bad" : null }, text)),
    h("div", { class: "acts" },
      fix && h("button", { class: "btn main", onclick: () => chrome.tabs.create({ url: app.open }) }, fix),
      reading.error === "no_access" && h("button", { class: "btn main", onclick: () => connect(app) }, "Reconnect"),
      reading.error === "bad_key" && h("button", { class: "btn main", onclick: () => { keyFormFor = app.id; render(); } }, "Change key"),
      app.kind !== "shortcut" && h("button", { class: "btn quiet", disabled: working, onclick: () => check(app.id) }, "Check"),
      h("button", { class: "btn quiet icon", disabled: index === 0, "aria-label": `Move ${app.name} up`, onclick: () => move(-1) }, "↑"),
      h("button", { class: "btn quiet icon", disabled: index === order.length - 1, "aria-label": `Move ${app.name} down`, onclick: () => move(1) }, "↓"),
      h("button", { class: "btn quiet", "aria-label": `Remove ${app.name}`, onclick: () => remove(app) }, "Remove")),
    reading.accounts?.length && reading.error === "choose_account" && h("label", { class: "more" }, "Account",
      h("select", { onchange: async event => { const account = event.target.value; await change(p => { p.options[app.id] = { account }; }); check(app.id); } },
        h("option", { value: "", disabled: true, selected: true }, "Choose one"),
        reading.accounts.map(a => h("option", { value: a.id }, a.name)))),
    keyFormFor === app.id && keyForm(app));
}

function available(app) {
  const wantsKey = app.kind === "api";
  return h("div", { class: "row" }, logo(app),
    h("div", { class: "about" }, h("strong", {}, app.name), (app.hint || app.note) && h("span", {}, app.hint ?? app.note)),
    h("div", { class: "acts" }, h("button", { class: "btn", "aria-label": `Connect ${app.name}`,
      onclick: () => { if (wantsKey) { keyFormFor = keyFormFor === app.id ? null : app.id; render(); } else connect(app); } }, wantsKey ? "Add key" : "Connect")),
    wantsKey && keyFormFor === app.id && keyForm(app));
}

function render() {
  const { prefs, all } = state;
  // Don't wipe a key someone is halfway through pasting.
  const typing = document.activeElement?.name === "key" && document.activeElement.value;
  if (!typing) {
    const connected = prefs.order.map(id => R.find(id, prefs)).filter(Boolean);
    $("yours").hidden = !connected.length;
    $("mine").replaceChildren(...connected.map(mine));
    const rest = kind => R.CATALOG.filter(app => app.kind === kind && !prefs.order.includes(app.id));
    $("sites").replaceChildren(...(rest("web").length ? rest("web").map(available) : [h("p", { class: "empty" }, "Everything here is connected.")]));
    $("apis").replaceChildren(...(rest("api").length ? rest("api").map(available) : [h("p", { class: "empty" }, "Everything here is connected.")]));
  }
  $("pill").checked = prefs.pill;
  $("show").value = prefs.show; $("focus").value = prefs.focus;
  const hidden = all.pill?.hidden ?? [];
  $("hidden").hidden = !hidden.length; $("hidden-list").textContent = hidden.join(", ");
  $("alerts").replaceChildren(...[50, 75, 80, 90, 95].map(n => h("label", {},
    h("input", { type: "checkbox", checked: prefs.alerts.includes(n), onchange: event => {
      const on = event.target.checked;
      change(p => { p.alerts = p.alerts.filter(x => x !== n).concat(on ? n : []).sort((a, b) => a - b); });
    } }), `${n}%`)));
}

$("float").onclick = () => chrome.runtime.sendMessage({ type: "float" });
$("show").onchange = event => { const v = event.target.value; change(p => { p.show = v; }); };
$("focus").onchange = event => { const v = event.target.value; change(p => { p.focus = v; }); };
$("unhide").onclick = async () => {
  const { pill } = await chrome.storage.local.get("pill");
  await chrome.storage.local.set({ pill: { ...pill, hidden: [] } });
};
$("pill").onchange = async event => {
  const on = event.target.checked;
  if (on && !await chrome.permissions.request(EVERYWHERE)) { event.target.checked = false; return; }
  await change(p => { p.pill = on; });
  if (!on) {
    for (const tab of await chrome.tabs.query({})) chrome.tabs.sendMessage(tab.id, { type: "pill-off" }).catch(() => {});
    // Chrome drops the connected sites along with "all sites", so ask for just those again.
    const keep = state.prefs.order.flatMap(id => R.find(id, state.prefs)?.origins ?? []);
    await chrome.permissions.remove(EVERYWHERE).catch(() => {});
    if (keep.length && !await chrome.permissions.request({ origins: keep }).catch(() => false)) say("Reconnect your apps to keep readings coming");
  }
};
$("custom").onsubmit = async event => {
  event.preventDefault();
  const form = event.target, id = "c-" + crypto.randomUUID().slice(0, 8);
  const custom = { name: form.name.value.trim() || "Shortcut", url: form.url.value, color: "#7d8aa0" };
  if (!/^https?:$/.test(new URL(custom.url).protocol)) return;
  await change(p => { p.custom[id] = custom; p.order.push(id); });
  form.reset();
};
chrome.storage.local.onChanged.addListener(load);
load();
