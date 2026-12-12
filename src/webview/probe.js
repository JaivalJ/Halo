(read => {
  if (window.__haloCheckingUsage) return;
  window.__haloCheckingUsage = true;
  const fail = (detail, error = "unreadable") => { throw { error, detail }; };
  const signedOut = () => fail("authentication", "signed_out");
  const signal = AbortSignal.timeout(12_000);

  async function get(path, headers = {}, body) {
    let response;
    try {
      response = await fetch(path, {
        credentials: "same-origin", redirect: "manual", cache: "no-store", signal,
        headers: { accept: "application/json", ...headers },
        ...(body ? { method: "POST", body } : {}),
      });
    } catch {
      fail("request_failed");
    }
    if (response.status === 401 || response.status === 403 || response.type === "opaqueredirect") signedOut();
    if (!response.ok) fail("http_status");
    try {
      return await response.json();
    } catch {
      fail("invalid_response");
    }
  }

  (async () => {
    try {
      const quota = await read(get, signedOut);
      window.chrome.webview.postMessage({ quota });
    } catch (error) {
      window.chrome.webview.postMessage({ error: error?.error ?? "unreadable", detail: error?.detail ?? "invalid_response" });
    } finally {
      window.__haloCheckingUsage = false;
    }
  })();
})
