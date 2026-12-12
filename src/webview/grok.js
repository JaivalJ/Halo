async (get, signedOut) => {
  // The usage endpoint can return guest limits. Confirm an account before reading it.
  const session = await get("/api/auth/session");
  if (session?.status === "unauthenticated" ||
      !(session?.userId || session?.user?.id || session?.user?.email)) signedOut();
  const data = await get("/rest/usage/free-usage-gates");
  const fields = { chat: "Chat", imagine: "Image and video", voice: "Voice", build: "Build" };
  const limits = Object.entries(fields).flatMap(([key, label]) => {
    const gate = data[key] ?? data[key + "_gates"];
    return Number.isSafeInteger(gate?.allowance) && gate.allowance > 0 && Number.isSafeInteger(gate.remaining) && gate.remaining >= 0
      ? [{ label, remaining: gate.remaining, max: gate.allowance }] : [];
  });
  return { limits };
}
