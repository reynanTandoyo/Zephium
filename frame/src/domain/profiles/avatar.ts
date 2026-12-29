import type { ProfileEntryView } from "$shared/ipc/bindings";
import { IS_MAC } from "$shared/platform";

const ID = /^[0-9A-HJKMNP-TV-Z]{26}$/;
const base = IS_MAC
  ? "zephium-media://localhost/avatar/"
  : "http://zephium-media.localhost/avatar/";

/** A saved photo, by revision so a new picture is never served from cache. */
const photoUrl = (profile: string, revision: number) =>
  ID.test(profile) ? `${base}${profile}/${revision}` : null;
/** A picked photo not yet saved, staged natively under its token. */
export const stagedUrl = (token: string) => (ID.test(token) ? `${base}staged/${token}` : null);

/** One or two letters for a profile's name. */
export function initialsOf(name: string): string {
  // Every word is read, not only the first and last: a name decorated with
  // emoji at both ends still keeps the letters of the words between them.
  const marks = name
    .trim()
    .split(/\s+/u)
    .filter(Boolean)
    .map((word) => [...word].find((c) => /\p{L}|\p{N}/u.test(c)))
    .filter((mark): mark is string => mark !== undefined);
  const first = marks[0] ?? "";
  const last = marks.length > 1 ? marks[marks.length - 1] : "";
  return (first + last).toLocaleUpperCase();
}

type AvatarStyle = ProfileEntryView["avatar"]["style"];
export type DrawnAvatar = {
  style: AvatarStyle;
  color: number;
  symbol: number;
  initials: string;
  src: string | null;
  tint: number | null;
};

/** What a profile's avatar draws; display-only, for `ProfileAvatar`. */
export function drawn(profile: Pick<ProfileEntryView, "id" | "name" | "avatar">): DrawnAvatar {
  const { style, color, symbol, revision, tint } = profile.avatar;
  return {
    style,
    color,
    symbol,
    initials: initialsOf(profile.name),
    src: style === "photo" ? photoUrl(profile.id, revision) : null,
    tint,
  };
}
