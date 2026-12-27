// Draws the tiles and the detail cards. Used by the popup, side panel, floating window and on-page pill.
(() => {
  const R = globalThis.Ringlet;
  const SVG = "http://www.w3.org/2000/svg";

  function h(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (value === null || value === undefined || value === false) continue;
      if (key === "style") for (const [name, v] of Object.entries(value)) node.style.setProperty(name, v);
      else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
      else node.setAttribute(key, value === true ? "" : value);
    }
    node.append(...children.flat().filter(child => child !== null && child !== undefined && child !== false));
    return node;
  }

  function ring(app, used, icon) {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 40 40");
    svg.setAttribute("aria-hidden", "true");
    for (const kind of ["track", "arc"]) {
      if (kind === "arc" && !(used > 0)) continue;
      const circle = document.createElementNS(SVG, "circle");
      for (const [k, v] of Object.entries({ cx: 20, cy: 20, r: 17.5, pathLength: 100, class: kind })) circle.setAttribute(k, v);
      if (kind === "arc") circle.style.strokeDasharray = `${Math.min(used, 100)} 100`;
      svg.append(circle);
    }
    const face = icon
      ? h("img", { src: icon, alt: "", draggable: "false" })
      : h("b", {}, app.name.trim().slice(0, 1).toUpperCase());
    return h("span", { class: `ring ${R.level(used)}`, style: { "--app": app.color } }, svg, h("span", { class: "face" }, face));
  }

  const isStale = (app, t) => app.kind !== "shortcut" && (!app.at || t - app.at > R.STALE);

  function tile(app, view, ctx, t) {
    const limit = R.headline(app, view.focus, t);
    const used = limit ? R.percent(limit) : null;
    let sub = null, main = "–";
    if (app.kind === "shortcut") { main = app.name; }
    else if (limit) {
      main = R.value(limit, view.show, false);
      sub = limit.resets ? R.countdown(limit.resets - t) : R.ago(app.at, t);
    } else sub = app.error === "signed_out" ? "sign in" : app.at ? "waiting" : "no data";
    const label = limit ? `${app.name}, ${limit.label} ${R.value(limit, view.show)}. Open ${app.name}` : `Open ${app.name}`;
    return h("button", {
      class: "tile" + (isStale(app, t) ? " stale" : ""), type: "button", "aria-label": label, title: ctx.titles ? label : null,
      onclick: () => ctx.open(app.id),
    }, ring(app, used, ctx.icon(app.icon)), h("span", { class: "text" }, h("strong", {}, main), sub && h("small", {}, sub)));
  }

  function meter(app, limit, view, t) {
    const gone = R.expired(limit, t);
    const used = gone ? null : R.percent(limit);
    const pace = gone ? null : R.pace(limit, app.at, t);
    const shown = used === null ? null : view.show === "left" ? 100 - used : used;
    const mark = pace && (view.show === "left" ? 100 - pace.mark : pace.mark);
    return h("div", { class: `meter ${R.level(used)}` },
      h("div", { class: "line" },
        h("span", {}, limit.label),
        h("strong", {}, gone ? "Reset, waiting for a new reading" : R.value(limit, view.show))),
      used !== null && h("div", { class: "bar" },
        h("i", { style: { width: shown + "%" } }),
        mark !== null && mark !== undefined && h("em", { style: { left: mark + "%" }, title: "Where even use would put you right now" })),
      !gone && limit.resets && h("div", { class: "foot" },
        h("span", {}, `Resets in ${R.countdown(limit.resets - t)}`),
        pace?.runsOut && h("span", { class: "soon" }, `At this pace, runs out in ${R.countdown(pace.runsOut - t)}`)));
  }

  function card(app, view, ctx, t) {
    const limit = R.headline(app, view.focus, t);
    const status = app.kind === "shortcut" ? "Shortcut"
      : app.error ? R.errorText(app.error, app.name) + (app.at ? ` (last reading ${R.ago(app.at, t)})` : "")
      : app.at ? `Updated ${R.ago(app.at, t)}` : "Getting the first reading";
    return h("section", { class: "card" + (isStale(app, t) ? " stale" : ""), style: { "--app": app.color } },
      h("button", { class: "head", type: "button", title: `Open ${app.name}`, onclick: () => ctx.open(app.id) },
        ring(app, limit ? R.percent(limit) : null, ctx.icon(app.icon)),
        h("span", { class: "name" }, app.name), app.plan && h("span", { class: "plan" }, app.plan)),
      (app.limits ?? []).map(l => meter(app, l, view, t)),
      h("p", { class: "status" + (app.error ? " bad" : "") }, status));
  }

  function draw(node, view, mode, ctx) {
    const t = R.now();
    // Keep keyboard focus in place across redraws.
    const root = node.getRootNode();
    const index = [...node.querySelectorAll("button")].indexOf(root.activeElement);
    if (!view.apps.length) {
      node.replaceChildren(h("p", { class: "empty" }, "No apps connected yet. Add one in Settings."));
      return;
    }
    node.replaceChildren(...view.apps.map(app => (mode === "tiles" ? tile : card)(app, view, ctx, t)));
    if (index >= 0) node.querySelectorAll("button")[index]?.focus({ preventScroll: true });
  }

  // Loads the view, redraws on change, and keeps the countdowns moving.
  async function watch(update) {
    let view = (await chrome.storage.session.get("view")).view ?? await chrome.runtime.sendMessage({ type: "view" });
    const redraw = () => { if (view) update(view); };
    const changed = changes => { if (changes.view?.newValue) { view = changes.view.newValue; redraw(); } };
    chrome.storage.session.onChanged.addListener(changed);
    const timer = setInterval(redraw, 30000);
    redraw();
    return { redraw, stop() { clearInterval(timer); chrome.storage.session.onChanged.removeListener(changed); } };
  }

  const pageContext = {
    titles: true,
    icon: name => name && chrome.runtime.getURL(`brands/${name}.png`),
    open: id => chrome.runtime.sendMessage({ type: "open", id }),
  };
  globalThis.RingletView = { h, draw, watch, pageContext };
})();
