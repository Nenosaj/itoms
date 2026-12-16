export function filtersFromHash<T extends Record<string, string>>(
  route: string,
  defaults: T,
): T {
  const params = new URLSearchParams(route.split("?")[1]);
  const values = Object.fromEntries(
    Object.keys(defaults).map((key) => [key, params.get(key) ?? defaults[key]]),
  );
  if (params.get("active") === "true" && !params.has("status"))
    values.status = "active";
  if (params.get("mine") === "true" && !params.has("assignee"))
    values.assignee = "mine";
  return values as T;
}

export function listQuery(filters: Record<string, string>) {
  const query = new URLSearchParams();
  for (const [key, raw] of Object.entries(filters)) {
    const value = raw.trim();
    if (!value) continue;
    if (key === "status" && value === "active") query.set("active", "true");
    else if (key === "assignee" && value === "mine") query.set("mine", "true");
    else query.set(key, value);
  }
  return query;
}

export function updateListHash(
  module: string,
  route: string,
  query: URLSearchParams,
) {
  if (!route.includes("?")) return false;
  const hash = `#${module}${query.size ? `?${query}` : ""}`;
  if (window.location.hash === hash) return false;
  window.location.hash = hash;
  return true;
}
