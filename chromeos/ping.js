// Runs only on the AI sites you connect. Tells Ringlet you're there so it can take a fresh reading.
(() => {
  if (globalThis.__ringletPing) return;
  globalThis.__ringletPing = true;
  const ping = () => {
    if (document.visibilityState !== "visible" || !chrome.runtime?.id) return;
    chrome.runtime.sendMessage({ type: "visited" }).catch(() => {});
  };
  document.addEventListener("visibilitychange", ping);
  setTimeout(ping, 2500);
})();
