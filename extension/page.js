// Runs inside the muse.ai page. Every 5 minutes it asks Muse's own data layer to refresh
// your plan usage (the numbers in Settings > General > Usage) and passes just those numbers on.
//
// Muse only loads usage when Settings is opened, so the first time per page load we
// remember how Muse fetches it. If you haven't opened Settings yourself, we open and close it
// once with Muse's own Ctrl+, shortcut, but only while the Muse window is in the background,
// so it never flashes in front of you.
(() => {
  const desktop = typeof haloMuseConnection === "undefined" ? null : haloMuseConnection;
  const lifecycle = desktop?.lifecycle ?? new AbortController();
  const deliver = desktop?.send ?? (message => window.postMessage(message, location.origin));
  const { signal } = lifecycle;
  if (!desktop) {
    window.addEventListener("message", (event) => {
      if (event.source === window && event.origin === location.origin && event.data?.__halo === "muse-disconnect") {
        lifecycle.abort();
      }
    }, { signal });
  }

  const EVERY_MS = 5 * 60 * 1000;
  let client = null;
  let fetcher = null; // { fn, key }: Muse's own query for usage
  let primed = false;
  let refreshing = false;
  let unsubscribe;

  const isUsageQuery = (q) => q.queryKey.includes("subscription") && q.queryKey.includes("agreement");

  // Find Muse's data cache (TanStack Query client) by walking the React tree once.
  function findClient() {
    if (client) return client;
    for (const el of [document.getElementById("__next"), document.body, ...document.body.children].filter(Boolean)) {
      const k = Object.keys(el).find((k) => k.startsWith("__reactContainer$") || k.startsWith("__reactFiber$"));
      if (!k) continue;
      let start = el[k];
      if (start && start.stateNode && start.stateNode.current) start = start.stateNode.current;
      const stack = [start];
      for (let n = 0; stack.length && n < 200000; n++) {
        const f = stack.pop();
        if (!f) continue;
        const p = f.memoizedProps;
        if (p && p.client && typeof p.client.getQueryCache === "function") return (client = p.client);
        if (f.sibling) stack.push(f.sibling);
        if (f.child) stack.push(f.child);
      }
    }
    return null;
  }

  function remember(q) {
    if (!fetcher && q && isUsageQuery(q) && q.options && q.options.queryFn) {
      fetcher = { fn: q.options.queryFn, key: q.queryKey };
      unsubscribe?.();
      unsubscribe = undefined;
    }
  }

  function send(d) {
    if (signal.aborted) return;
    const total = Number(d.topupTotal);
    const balance = Number(d.topupBalance);
    const left = /\(([^)]*?)\s+left\)/.exec(d.topupRowValueLabel || "");
    deliver({
      __halo: "muse",
      usage: {
        plan: d.tier && d.tier.name ? String(d.tier.name).replace(/^Muse\s+/, "") : null,
        weekly_used_percent: d.usage.percentUsed,
        weekly_resets_at: d.usage.resetsAt,
        extra_used_percent: total > 0 ? Math.round((1 - balance / total) * 1000) / 10 : null,
        extra_left: left ? left[1] : null,
      },
    });
  }

  function syncError(error, detail) {
    if (!signal.aborted) deliver({ __halo: "muse-sync-error", error, detail });
  }

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const pressKey = (key, opts = {}) => {
    const ev = { key, code: key === "," ? "Comma" : key, bubbles: true, cancelable: true, ...opts };
    document.dispatchEvent(new KeyboardEvent("keydown", ev));
    window.dispatchEvent(new KeyboardEvent("keydown", ev));
  };

  async function primeViaSettings(c) {
    // In the Muse app the window is rarely "hidden" (only when minimized), so there it is enough
    // that you're working in another window.
    const away = document.visibilityState === "hidden" || (desktop && !document.hasFocus());
    if (primed || !away) return;
    primed = true;
    pressKey(",", { ctrlKey: true });
    for (let i = 0; i < 50 && !fetcher && !signal.aborted; i++) {
      c.getQueryCache().getAll().forEach(remember);
      await sleep(100);
    }
    for (let i = 0; i < 5 && !signal.aborted && (document.visibilityState === "hidden" || (desktop && !document.hasFocus()))
        && document.querySelector('[role="dialog"]'); i++) {
      pressKey("Escape");
      await sleep(300);
    }
  }

  async function tick() {
    if (refreshing || signal.aborted) return;
    const c = findClient();
    if (!c) return;
    refreshing = true;
    try {
      if (!fetcher) c.getQueryCache().getAll().forEach(remember);
      if (!fetcher) await primeViaSettings(c);
      if (signal.aborted || !fetcher) return;
      const data = await c.fetchQuery({ queryKey: fetcher.key, queryFn: fetcher.fn, staleTime: 0 });
      if (Number.isFinite(data?.usage?.percentUsed) && data.usage.percentUsed >= 0 && data.usage.percentUsed <= 100) {
        send(data);
      } else {
        syncError("unreadable", "invalid_response");
      }
    } catch (failure) {
      const status = failure?.status ?? failure?.response?.status;
      const signedOut = status === 401 || status === 403;
      syncError(signedOut ? "signed_out" : "unreadable", signedOut ? "authentication" : "request_failed");
    } finally {
      refreshing = false;
    }
  }

  // Wait for Muse to finish loading, then watch its cache so opening Settings yourself is picked up right away.
  const boot = setInterval(() => {
    const c = findClient();
    if (!c) return;
    clearInterval(boot);
    unsubscribe = c.getQueryCache().subscribe((ev) => {
      if (ev && ev.query && !fetcher) {
        remember(ev.query);
        if (fetcher) tick();
      }
    });
    signal.addEventListener("abort", () => unsubscribe?.(), { once: true });
    tick();
  }, 3000);
  const poll = setInterval(tick, EVERY_MS);
  document.addEventListener("visibilitychange", () => {
    if (!fetcher) tick();
  }, { signal });
  if (desktop) window.addEventListener("blur", () => {
    if (!fetcher) tick();
  }, { signal });
  signal.addEventListener("abort", () => {
    clearInterval(boot);
    clearInterval(poll);
  }, { once: true });

// "Finished, not yet seen": tell Halo when Atlas posts a reply (yours finishing, or one of its
// scheduled check-ins) while you're not looking at Muse, and when you come back to it.
// Muse shows a Stop button (data-testid hatch-composer-stop-button) while a reply streams;
// a reply counts as finished once the last message has settled with no Stop button for 2 s.
  const SETTLE_MS = 2000;
  const BUBBLE = ".hatch-chat-groupable-bubble";
  const STOP = '[data-testid="hatch-composer-stop-button"]';
  const chatSelector = BUBBLE + ", " + STOP;
  const lookingAtMuse = () => document.visibilityState === "visible" && document.hasFocus();
  const lastMessage = () => {
    const all = document.querySelectorAll(BUBBLE);
    return all.length ? all[all.length - 1].innerText.trim() : "";
  };

  function fingerprint(text) {
    let hash = 2166136261;
    for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
    return text.length + ":" + hash;
  }

  let seen = null;
  let candidate = null;
  let since = 0;
  let unseen = false;
  let chatTimer;

  const post = (chat_event, label) =>
    deliver({ __halo: "muse-chat", chat_event, label: label || "" });

  function scheduleChat(delay = 150) {
    if (chatTimer !== undefined || signal.aborted) return;
    chatTimer = setTimeout(() => {
      chatTimer = undefined;
      checkChat();
    }, delay);
  }

  function checkChat() {
    if (signal.aborted) return;
    const text = lastMessage();
    const hash = fingerprint(text);
    if (seen === null) {
      if (text) seen = hash;
      return;
    }
    if (lookingAtMuse()) {
      seen = hash;
      candidate = null;
      return;
    }
    if (document.querySelector(STOP) || !text || hash === seen) {
      candidate = null;
      return;
    }
    if (hash !== candidate) {
      candidate = hash;
      since = Date.now();
      scheduleChat(SETTLE_MS);
      return;
    }
    const remaining = SETTLE_MS - (Date.now() - since);
    if (remaining > 0) {
      scheduleChat(remaining);
      return;
    }
    seen = hash;
    candidate = null;
    unseen = true;
    const firstLine = text.indexOf("\n");
    post("done", text.slice(0, firstLine === -1 ? 200 : Math.min(firstLine, 200)) || "Reply ready");
  }

  const containsChat = node => node.nodeType === 1 && (node.matches(chatSelector) || node.querySelector(chatSelector));
  const chatObserver = new MutationObserver(records => {
    const changed = records.some(record => {
      if (record.type === "attributes") return true;
      const target = record.target.nodeType === 1 ? record.target : record.target.parentElement;
      if (target?.closest(chatSelector)) return true;
      return Array.prototype.some.call(record.addedNodes, containsChat)
        || Array.prototype.some.call(record.removedNodes, containsChat);
    });
    if (changed) scheduleChat();
  });
  chatObserver.observe(document.body, {
    subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["data-testid"],
  });
  checkChat();

  const back = () => {
    if (unseen && lookingAtMuse()) {
      unseen = false;
      post("seen");
    }
    scheduleChat();
  };
  window.addEventListener("focus", back, { signal });
  document.addEventListener("visibilitychange", back, { signal });
  signal.addEventListener("abort", () => {
    chatObserver.disconnect();
    clearTimeout(chatTimer);
  }, { once: true });
})();
