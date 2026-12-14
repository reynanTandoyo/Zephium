/**
 * Fork (T-957): which sites a profile has pinned as side panels. Pure rules,
 * kept apart from the store so they are tested without a window.
 *
 * The list is the frame's to remember: one `ui.remembered` entry per profile,
 * holding at most `MAX_PANELS` [address, title] pairs. The privileged frame
 * gets a fresh WebView2 profile on every run, so this is the only place a
 * pin survives a restart. Rust refuses a remembered value over 4096
 * characters, so the bounds here keep the whole list under it.
 */

export const MAX_PANELS = 8;
/** An address longer than this cannot be pinned; it would not fit the stored value. */
export const MAX_URL_CHARS = 300;
export const MAX_TITLE_CHARS = 40;
/** Mirrors `zephium_core::remembered`'s bounds on one value. */
export const MAX_STORED_CHARS = 4096;
const KEY_PREFIX = "zephium.webpanels.v1:";
const MAX_KEY_CHARS = 64;

export type PanelEntry = { url: string; title: string };
export type PinResult = "added" | "exists" | "full" | "invalid";

/** The `ui.remembered` key of a profile's panels, in the characters a key may use. */
export function panelsKey(profile: string): string {
  const safe = profile.toLowerCase().replace(/[^a-z0-9._:-]/g, "-");
  return (KEY_PREFIX + safe).slice(0, MAX_KEY_CHARS);
}

/** The address a panel may show: an ordinary web address without credentials, fragment dropped. */
export function panelUrl(input: string): string | null {
  if (input.length > MAX_URL_CHARS * 2) return null;
  let parsed: URL;
  try {
    parsed = new URL(input.trim());
  } catch {
    return null;
  }
  if (!(parsed.protocol === "https:" || parsed.protocol === "http:")) return null;
  if (!parsed.host || parsed.username || parsed.password) return null;
  parsed.hash = "";
  const url = parsed.toString();
  return url.length <= MAX_URL_CHARS ? url : null;
}

/** A title for the dock: printable, one line, bounded; the host when the page has none. */
export function panelTitle(title: string, url: string): string {
  const clean = Array.from(title, (char) => {
    const code = char.codePointAt(0) ?? 0;
    return code < 32 || code === 127 ? " " : char;
  })
    .join("")
    .replace(/\s+/g, " ")
    .trim();
  const shown = clean || new URL(url).host;
  return Array.from(shown).slice(0, MAX_TITLE_CHARS).join("");
}

/** The usable panels of a stored value; anything unreadable gives none. */
export function parsePanels(raw: string | null | undefined): PanelEntry[] {
  if (!raw) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(parsed)) return [];
  const found: PanelEntry[] = [];
  for (const item of parsed) {
    if (!Array.isArray(item) || typeof item[0] !== "string" || typeof item[1] !== "string")
      continue;
    const url = panelUrl(item[0]);
    if (url === null || found.some((entry) => entry.url === url)) continue;
    found.push({ url, title: panelTitle(item[1], url) });
    if (found.length === MAX_PANELS) break;
  }
  return found;
}

/** The text to store for `list`, within Rust's bound on one remembered value. */
export function serializePanels(list: readonly PanelEntry[]): string {
  const kept = list.slice(0, MAX_PANELS);
  const text = () => JSON.stringify(kept.map((entry) => [entry.url, entry.title]));
  let out = text();
  while (out.length > MAX_STORED_CHARS && kept.length > 0) {
    kept.pop();
    out = text();
  }
  return out;
}

/** Pins `url` last. A site already pinned stays where it is. */
export function pinPanel(
  list: readonly PanelEntry[],
  url: string,
  title: string,
): { list: PanelEntry[]; result: PinResult } {
  const address = panelUrl(url);
  if (address === null) return { list: [...list], result: "invalid" };
  if (list.some((entry) => entry.url === address)) return { list: [...list], result: "exists" };
  if (list.length >= MAX_PANELS) return { list: [...list], result: "full" };
  return {
    list: [...list, { url: address, title: panelTitle(title, address) }],
    result: "added",
  };
}

export function unpinPanel(list: readonly PanelEntry[], url: string): PanelEntry[] {
  return list.filter((entry) => entry.url !== url);
}
