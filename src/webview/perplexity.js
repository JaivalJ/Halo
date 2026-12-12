async (get, signedOut) => {
  // Guest quota responses may have a usable shape. Keep identity inside the page.
  const session = await get("/api/auth/session");
  if (!session?.user?.id && !session?.user?.email) signedOut();
  const data = await get("/rest/rate-limit/all");
  if (!data || typeof data !== "object" || Array.isArray(data)) throw new TypeError();
  const number = value => typeof value === "number" ? value : value == null ? null : false;
  return {
    remaining_pro: number(data.remaining_pro),
    remaining_research: number(data.remaining_research),
    remaining_labs: number(data.remaining_labs),
    remaining_agentic_research: number(data.remaining_agentic_research),
    remaining_free: number(data.free_queries?.remaining_detail?.remaining
      ?? data.free_queries?.remaining ?? data.remaining_free),
  };
}
