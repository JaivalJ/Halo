async (get, signedOut) => {
  const data = await get("/api/trpc/user.limits");
  function unauthorized(node) {
    const error = node?.error?.json ?? node?.error;
    return error?.code === -32001 || error?.code === -32003 ||
      ["UNAUTHORIZED", "FORBIDDEN"].includes(error?.data?.code) ||
      [401, 403].includes(error?.data?.httpStatus);
  }
  if ((Array.isArray(data) ? data : [data]).some(unauthorized)) signedOut();
  const fields = {
    message_send: "Messages",
    fast_reasoning: "Fast reasoning",
    deep_research: "Deep research",
    fast_deep_research: "Fast deep research",
    connector_tool_call: "Connector calls",
  };
  function quotaMap(node, depth) {
    if (!node || typeof node !== "object" || depth > 7) return null;
    if (Object.keys(fields).some(key => Number.isSafeInteger(node[key]?.remainingPoints))) return node;
    for (const child of Object.values(node)) {
      const match = quotaMap(child, depth + 1);
      if (match) return match;
    }
    return null;
  }
  const quotas = quotaMap(data, 0);
  const limits = Object.entries(fields).flatMap(([key, label]) => {
    const remaining = quotas?.[key]?.remainingPoints;
    const max = quotas?.[key]?.points;
    if (!Number.isSafeInteger(remaining) || remaining < 0) return [];
    return [{ label, remaining, ...(Number.isSafeInteger(max) && max > 0 ? { max } : {}) }];
  });
  return { limits };
}
