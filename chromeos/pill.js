// The optional on-page pill: tiles at the edge of the page, details on hover.
(async () => {
  if (globalThis.__ringletPill || window.top !== window || !document.body) return;
  globalThis.__ringletPill = true;
  const { h, draw, watch } = RingletView;
  const send = message => chrome.runtime.sendMessage(message).catch(() => null);

  let host, ui, watcher, latest;
  const assets = await send({ type: "assets" });
  if (!assets) return;
  const css = assets.css + `
    :host { all: initial; color-scheme: light dark; }
    .wrap { position: fixed; z-index: 2147483647; display: flex; gap: 8px; align-items: flex-start; }
    .wrap.right { right: 12px; flex-direction: row-reverse; } .wrap.left { left: 12px; }
    .wrap.dragging { cursor: grabbing; transition: none; }
    .box { background: var(--card); border: 1px solid var(--line); box-shadow: 0 6px 24px rgb(0 0 0 / .22); }
    .tiles.box { flex-direction: column; padding: 4px; border-radius: 28px; touch-action: none; user-select: none; max-height: 90vh; overflow: hidden auto; scrollbar-width: none; }
    .detail { display: none; width: 300px; border-radius: 16px; overflow: hidden; }
    .detail .cards { overflow-y: auto; scrollbar-width: thin; }
    .wrap:is(:hover, :focus-within):not(.dragging) .detail { display: block; }
    .detail footer { display: flex; justify-content: flex-end; padding: 6px 10px; border-top: 1px solid var(--line); }
    .detail footer button { font: 600 12px var(--font); color: var(--soft); background: none; border: 0; padding: 6px; cursor: pointer; }
    .detail footer button:hover { color: var(--ink); }`;
  const ctx = { icon: name => name && assets.icons[name], open: id => { if (!ui?.dragged) send({ type: "open", id }); } };

  function build() {
    host = document.createElement("div");
    const shadow = host.attachShadow({ mode: "closed" });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    shadow.adoptedStyleSheets = [sheet];
    const tiles = h("div", { class: "tiles box" }), cards = h("div", { class: "cards" });
    const detail = h("div", { class: "detail box" }, cards,
      h("footer", {}, h("button", { type: "button", onclick: () => send({ type: "hide-pill" }) }, "Hide on this site")));
    const wrap = h("div", { class: "wrap right", role: "complementary", "aria-label": "Ringlet" }, tiles, detail);
    shadow.append(wrap);
    ui = { wrap, tiles, cards, detail, dragged: false };
    drag();
    document.documentElement.append(host);
  }

  function place(position) {
    if (ui.wrap.classList.contains("dragging")) return;
    const { side, y } = position ?? { side: "right", y: 0.3 };
    ui.wrap.classList.toggle("left", side === "left");
    ui.wrap.classList.toggle("right", side !== "left");
    ui.wrap.style.left = ui.wrap.style.right = "";
    const height = ui.tiles.offsetHeight;
    const top = Math.max(8, Math.min(innerHeight - height - 8, y * innerHeight));
    ui.wrap.style.top = top + "px";
    // Open the details upwards when the pill sits low on the page.
    const low = top + height / 2 > innerHeight / 2;
    ui.wrap.style.alignItems = low ? "flex-end" : "flex-start";
    if (low) { ui.wrap.style.top = ""; ui.wrap.style.bottom = Math.max(8, innerHeight - top - height) + "px"; }
    else ui.wrap.style.bottom = "";
    ui.cards.style.maxHeight = Math.min(560, (low ? top + height : innerHeight - top) - 60) + "px";
  }

  function drag() {
    let from = null;
    ui.tiles.addEventListener("pointerdown", event => {
      if (event.button !== 0) return;
      const box = ui.tiles.getBoundingClientRect();
      from = { x: event.clientX, y: event.clientY, dx: event.clientX - box.left, dy: event.clientY - box.top, id: event.pointerId };
      ui.dragged = false;
      // Follow on the window: a quick flick leaves the pill before its first move event.
      addEventListener("pointermove", move);
      addEventListener("pointerup", end);
      addEventListener("pointercancel", end);
    });
    const move = event => {
      if (!from || event.pointerId !== from.id) return;
      if (!ui.dragged) {
        if (Math.hypot(event.clientX - from.x, event.clientY - from.y) < 5) return;
        ui.dragged = true;
        ui.tiles.setPointerCapture(from.id);
        ui.wrap.classList.add("dragging");
      }
      Object.assign(ui.wrap.style, { left: event.clientX - from.dx + "px", top: event.clientY - from.dy + "px", right: "auto", bottom: "auto" });
    };
    const end = () => {
      for (const [type, run] of [["pointermove", move], ["pointerup", end], ["pointercancel", end]]) removeEventListener(type, run);
      from = null;
      if (!ui.dragged) return;
      const box = ui.tiles.getBoundingClientRect();
      const position = { side: box.left + box.width / 2 < innerWidth / 2 ? "left" : "right", y: Math.max(0, box.top) / innerHeight };
      ui.wrap.classList.remove("dragging");
      latest = { ...latest, position };
      place(position);
      send({ type: "move-pill", position });
      // The click that ends a drag shouldn't open the app.
      setTimeout(() => { ui.dragged = false; }, 0);
    };
  }

  function show() {
    if (!chrome.runtime?.id) return remove();
    const visible = latest?.apps.length && !latest.hidden.includes(location.hostname) && !document.fullscreenElement;
    if (!visible) { if (host) host.style.display = "none"; return; }
    if (!host) build();
    host.style.display = "";
    if (!host.isConnected) document.documentElement.append(host);
    draw(ui.tiles, latest, "tiles", ctx);
    draw(ui.cards, latest, "cards", ctx);
    place(latest.position);
  }
  function remove() {
    watcher?.stop(); host?.remove();
    removeEventListener("resize", show);
    document.removeEventListener("fullscreenchange", show);
  }
  chrome.runtime.onMessage.addListener(message => { if (message?.type === "pill-off") { remove(); globalThis.__ringletPill = false; } });
  addEventListener("resize", show);
  document.addEventListener("fullscreenchange", show);
  watcher = await watch(view => { latest = view; show(); });
})();
