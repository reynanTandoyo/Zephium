/** Matches `MAX_MEETING_URL_BYTES` in `desktop/src/lib.rs`. */
export const MAX_PLACE_URL_BYTES = 2048;

const MAPS_SEARCH_PREFIX = "https://www.google.com/maps/search/?api=1&query=";

const ONLINE_MEETING_ONLY =
  /^(?:(?:microsoft\s+|ms\s+)?teams(?:\s+meeting|-besprechung)?|zoom(?:\s+(?:meeting|call))?|google\s+meet(?:\s+(?:meeting|call))?|(?:cisco\s+)?webex(?:\s+meeting)?|online(?:\s+meeting)?|virtual(?:\s+meeting)?|remote)$/iu;

export type PlaceLink = {
  kind: "maps" | "link";
  url: string;
};

const utf8Encoder = new TextEncoder();

/**
 * Turns an event's location text into an `https` link that `browser_open_meeting_url`
 * accepts:
 * - `null` for empty text or text that only names an online meeting service
 * - the address itself when the whole text is one `https` URL within the byte limit
 * - otherwise a Google Maps search URL trimmed, single-lined, percent-encoded, and
 *   bounded to `MAX_PLACE_URL_BYTES` without splitting a Unicode character.
 */
export function placeLink(location: string): PlaceLink | null {
  const trimmed = location.trim();
  if (trimmed === "") return null;

  // Half a character (a lone surrogate) cannot be percent-encoded and would throw.
  const singleLine = trimmed.replace(/(?:\s*[\r\n]\s*)+/gu, " ").replace(/\p{Surrogate}/gu, "");
  if (ONLINE_MEETING_ONLY.test(singleLine)) return null;

  if (!/\s/u.test(trimmed) && /^https:\/\//iu.test(trimmed)) {
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === "https:" && parsed.hostname !== "") {
        const href = parsed.href;
        if (utf8Encoder.encode(href).length <= MAX_PLACE_URL_BYTES) {
          return { kind: "link", url: href };
        }
        return null;
      }
    } catch {
      // Fall through to Google Maps search if it is not a valid URL.
    }
  }

  let url = MAPS_SEARCH_PREFIX;
  for (const ch of singleLine) {
    const encoded = encodeURIComponent(ch);
    if (url.length + encoded.length > MAX_PLACE_URL_BYTES) break;
    url += encoded;
  }

  return url.length > MAPS_SEARCH_PREFIX.length ? { kind: "maps", url } : null;
}
