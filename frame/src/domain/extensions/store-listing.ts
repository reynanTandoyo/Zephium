/** Presentation-only store URL recognition. Rust revalidates the foreground
 * tab, origin and package before preparing an installation. */
export function chromeStoreListingId(value: string): string | null {
  try {
    const url = new URL(value);
    if (url.protocol !== "https:" || url.username !== "" || url.password !== "" || url.port !== "")
      return null;
    if (!["chromewebstore.google.com", "chrome.google.com"].includes(url.hostname)) return null;
    const path =
      url.hostname === "chrome.google.com"
        ? url.pathname.replace(/^\/webstore\//, "/")
        : url.pathname;
    return /^\/detail\/(?:[^/]+\/)?([a-p]{32})$/.exec(path)?.[1] ?? null;
  } catch {
    return null;
  }
}

export const isChromeStoreListing = (value: string): boolean =>
  chromeStoreListingId(value) !== null;

const EDGE_STORE_TITLE_SUFFIX = " - Microsoft Edge Addons";
const SEARCH_NAME_LIMIT = 100;

/** Presentation-only: the Chrome Web Store search for an Edge add-on page, or null. */
export function edgeStoreSearchUrl(value: string, title: string): string | null {
  try {
    const url = new URL(value);
    if (
      url.protocol !== "https:" ||
      url.hostname !== "microsoftedge.microsoft.com" ||
      url.username !== "" ||
      url.password !== "" ||
      url.port !== ""
    )
      return null;
    const match = /^\/addons\/detail\/(?:([^/]+)\/)?[a-p]{32}$/.exec(url.pathname);
    if (match === null) return null;
    const slugName = match[1] === undefined ? null : match[1].replace(/-/g, " ");
    const trimmedTitle = title.trim();
    const raw = trimmedTitle.endsWith(EDGE_STORE_TITLE_SUFFIX)
      ? trimmedTitle.slice(0, -EDGE_STORE_TITLE_SUFFIX.length)
      : slugName;
    if (raw === null) return null;
    const name = Array.from(raw.trim()).slice(0, SEARCH_NAME_LIMIT).join("").trim();
    if (name === "") return null;
    return `https://chromewebstore.google.com/search/${encodeURIComponent(name)}`;
  } catch {
    return null;
  }
}
