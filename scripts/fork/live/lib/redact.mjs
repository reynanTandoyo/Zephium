// Fork-owned live QA runner. Everything the runner prints goes through here, so
// no address and no secret value reaches a report (AGENTS.md: never log full
// browsing URLs or credentials).

const ADDRESS = /\b[a-z][a-z0-9+.-]*:\/\/[^\s"'<>)\]]*/gi;
const SECRET_PAIR = /\b(token|secret|password|passwd|pwd|api[_-]?key|key|authorization|cookie|bearer)(\s*[=:]\s*)("[^"]*"|'[^']*'|\S+)/gi;

export const MAX_LINE = 300;

export function redact(value, max = MAX_LINE) {
  let text = String(value ?? "");
  text = text.replace(ADDRESS, "<address>").replace(SECRET_PAIR, "$1$2<hidden>");
  // Playwright errors carry a multi-line call log; keep the first useful lines.
  text = text.replace(/\s+\n/g, "\n");
  return text.length > max ? `${text.slice(0, max)}...` : text;
}

export function redactError(error, max = 600) {
  const message = error instanceof Error ? error.message : String(error);
  const lines = message.split("\n").map((line) => line.trim()).filter(Boolean).slice(0, 6);
  return redact(lines.join(" | "), max);
}
