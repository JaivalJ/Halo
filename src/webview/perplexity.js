(() => {
  if (location.origin !== "https://www.perplexity.ai" || window.__haloCheckingUsage) return;
  window.__haloCheckingUsage = true;
  const post = value => window.chrome.webview.postMessage(value);
  const fail = (detail, error = "unreadable") => { throw { error, detail }; };
  const signal = AbortSignal.timeout(12_000);
  async function get(path) {
    let response;
    try {
      response = await fetch(path, {
        credentials: "same-origin", redirect: "error", cache: "no-store", signal,
        headers: { accept: "application/json" },
      });
    } catch {
      fail("request_failed");
    }
    if (response.status === 401 || response.status === 403) fail("authentication", "signed_out");
    if (!response.ok) fail("http_status");
    try {
      return await response.json();
    } catch {
      fail("invalid_response");
    }
  }

  (async () => {
    try {
      // Guest quota responses may have a usable shape. Keep the identity check inside the page.
      const session = await get("/api/auth/session");
      if (!session?.user?.id && !session?.user?.email) fail("authentication", "signed_out");
      const data = await get("/rest/rate-limit/all");
      if (!data || typeof data !== "object" || Array.isArray(data)) fail("invalid_response");
      const number = value => typeof value === "number" ? value : value == null ? null : false;
      post({ quota: {
        remaining_pro: number(data.remaining_pro),
        remaining_research: number(data.remaining_research),
        remaining_labs: number(data.remaining_labs),
        remaining_agentic_research: number(data.remaining_agentic_research),
        remaining_free: number(data.free_queries?.remaining_detail?.remaining
          ?? data.free_queries?.remaining ?? data.remaining_free),
      } });
    } catch (error) {
      post({ error: error?.error, detail: error?.detail });
    } finally {
      window.__haloCheckingUsage = false;
    }
  })();
})();
