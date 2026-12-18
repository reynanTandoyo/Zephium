// Checklist module contract of the live QA runner.

/** A checklist module exports `checks` (and optionally `name`, `finalLogCheck`), or a default object with them. */
export function normalizeChecklist(module) {
  const source = module.default && typeof module.default === "object" ? module.default : module;
  const checks = source.checks;
  if (!Array.isArray(checks) || checks.length === 0) throw new Error("the checklist exports no checks");
  const seen = new Set();
  for (const check of checks) {
    if (!check || typeof check.name !== "string" || typeof check.run !== "function") {
      throw new Error("every check needs a name and a run function");
    }
    if (seen.has(check.name)) throw new Error(`duplicate check name: ${check.name}`);
    seen.add(check.name);
  }
  return { name: source.name ?? "checklist", checks, finalLogCheck: source.finalLogCheck !== false };
}
