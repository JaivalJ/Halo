async (get, signedOut) => {
  const fields = { totalPercentUsed: "Included usage", autoPercentUsed: "Cursor models", apiPercentUsed: "Other models" };
  function limitsFor(data, end) {
    const ms = typeof end === "string" ? Date.parse(end) : NaN;
    const resets_at = Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
    return Object.entries(fields).flatMap(([key, label]) => {
      const used = data?.[key];
      if (typeof used !== "number" || !Number.isFinite(used) || used < 0) return [];
      return [{ label, used_percent: Math.min(100, used), resets_at }];
    });
  }
  let currentError;
  try {
    const data = await get("/api/dashboard/get-current-period-usage", { "content-type": "application/json" }, "{}");
    const limits = limitsFor(data.planUsage, data.billingCycleEnd);
    if (limits.length) return { limits };
  } catch (error) {
    // Some plans return their meters only from the account summary.
    currentError = error;
  }
  const summary = await get("/api/usage-summary");
  const limits = limitsFor(summary.individualUsage?.plan, summary.billingCycleEnd);
  if (!limits.length && currentError?.error === "signed_out" && !summary.membershipType) signedOut();
  const plan = typeof summary.membershipType === "string" ? summary.membershipType : undefined;
  return { plan, limits };
}
