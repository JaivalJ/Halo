const { draw, watch, pageContext } = RingletView;
const $ = id => document.getElementById(id);
const popup = location.search === "?popup";
document.querySelector(".panel").classList.toggle("popup", popup);
$("side").hidden = !popup;

watch(view => draw($("cards"), view, "cards", pageContext));
$("float").onclick = async () => { await chrome.runtime.sendMessage({ type: "float" }); if (popup) window.close(); };
$("settings").onclick = () => chrome.runtime.openOptionsPage();
$("refresh").onclick = async event => {
  const button = event.currentTarget;
  button.disabled = true; button.textContent = "Checking…";
  await chrome.runtime.sendMessage({ type: "refresh" }).catch(() => {});
  button.disabled = false; button.textContent = "Refresh";
};
// sidePanel.open must run directly inside the click, so look the window up beforehand.
let windowId;
chrome.windows.getCurrent().then(current => { windowId = current.id; });
$("side").onclick = async () => { await chrome.sidePanel.open({ windowId }); window.close(); };
