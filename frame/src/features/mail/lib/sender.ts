import type { MailAddressV1 } from "$shared/ipc/bindings";
import { displayName } from "$domain/mail";

/** Hues the avatar tokens offer (`--avatar-0-*` to `--avatar-9-*`). */
export const AVATAR_HUES = 10;

const LETTER = /[\p{L}\p{N}]/u;

/**
 * One or two letters for a sender's avatar in the conversation (T-799): the
 * first letters of the first and last word of the name; for a bare address
 * the words before the `@` (`mihai.bleiziffer@` gives `MB`).
 */
export function senderInitials(address: MailAddressV1 | undefined): string {
  const name = displayName(address);
  const at = name.indexOf("@");
  const base = at > 0 && !/\s/u.test(name) ? name.slice(0, at) : name;
  const words = base.split(/[\s._+-]+/u).filter((word) => LETTER.test(word));
  const first = (word: string | undefined) => [...(word ?? "")].find((c) => LETTER.test(c)) ?? "";
  const letters = words.length >= 2 ? first(words[0]) + first(words.at(-1)) : first(words[0]);
  return letters.toLocaleUpperCase() || "?";
}

/** A steady hue per address, so one person keeps one colour in a conversation. */
export function senderHue(address: MailAddressV1 | undefined): number {
  const key = (address?.email ?? "").trim().toLowerCase();
  let hash = 0;
  for (const char of key) hash = (Math.imul(hash, 31) + (char.codePointAt(0) ?? 0)) >>> 0;
  return hash % AVATAR_HUES;
}
