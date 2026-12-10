/**
 * Links in HTML mail open on click (DEC-067). The one case that asks first is
 * a link whose visible text names a web address other than where it really
 * goes, the usual disguise of a phishing mail ("paypal.com" leading elsewhere).
 */

const ADDRESS_TEXT =
  /^(?:https?:\/\/)?((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63})(?::\d{1,5})?(?:[/?#]\S*)?$/iu;

/** Longest visible text that is looked at; longer text is not an address. */
const MAX_TEXT = 2048;

function bareHost(host: string): string {
  const lower = host.toLowerCase().replace(/\.$/u, "");
  return lower.startsWith("www.") ? lower.slice(4) : lower;
}

/** The host a visible link text names, or null when the text is not a web address. */
export function hostInLinkText(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > MAX_TEXT || /\s/u.test(trimmed)) return null;
  const match = ADDRESS_TEXT.exec(trimmed);
  const host = match?.[1];
  return host === undefined ? null : bareHost(host);
}

/**
 * True when the text shows a web address whose host is not the target's host
 * (nor a parent or child domain of it). A target that is not http(s) never
 * mismatches: mail addresses open Mail's own compose.
 */
export function linkTextMismatch(text: string, target: string): boolean {
  const shown = hostInLinkText(text);
  if (shown === null) return false;
  let real: string;
  try {
    const url = new URL(target);
    if (url.protocol !== "https:" && url.protocol !== "http:") return false;
    real = bareHost(url.hostname);
  } catch {
    return true;
  }
  if (shown === real) return false;
  return !(real.endsWith(`.${shown}`) || shown.endsWith(`.${real}`));
}
