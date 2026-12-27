// Picture-in-picture is the one kind of web window ChromeOS keeps above everything else.
const { draw, watch, pageContext } = RingletView;
const widget = document.getElementById("widget");
const tiles = document.getElementById("tiles"), cards = document.getElementById("cards");
const pin = document.getElementById("pin");

watch(view => { draw(tiles, view, "tiles", pageContext); draw(cards, view, "cards", pageContext); });

if (!("documentPictureInPicture" in window)) document.getElementById("pinbar").hidden = true;

pin.onclick = async () => {
  const { size } = await chrome.storage.local.get("size");
  const pip = await documentPictureInPicture.requestWindow({ width: size?.width ?? 320, height: size?.height ?? 380 });
  for (const link of document.querySelectorAll("link[rel=stylesheet]")) {
    const copy = pip.document.createElement("link");
    copy.rel = "stylesheet"; copy.href = link.href;
    pip.document.head.append(copy);
  }
  pip.document.title = "Ringlet";
  pip.document.documentElement.lang = "en";
  pip.document.body.append(widget);

  let timer;
  pip.addEventListener("resize", () => {
    clearTimeout(timer);
    const next = { width: pip.innerWidth, height: pip.innerHeight };
    timer = setTimeout(() => chrome.storage.local.set({ size: next }), 400);
  });
  // The floating window lives as long as this one does, so tuck this one away and close both together.
  pip.addEventListener("pagehide", () => window.close());
  const current = await chrome.windows.getCurrent();
  await chrome.windows.update(current.id, { state: "minimized" });
};
