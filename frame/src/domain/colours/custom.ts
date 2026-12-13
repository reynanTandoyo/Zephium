/** Most custom colours the person may keep. Mirrors `zephium_core::colours`. */
export const MAX_CUSTOM_COLOURS = 24;
/** Longest custom colour name, in characters. */
export const MAX_COLOUR_NAME = 40;

export type CustomColour = { hex: string; name: string };

const STORED_LINE = /^(#[0-9a-f]{6}) (.+)$/u;

function nameFits(name: string) {
  const length = [...name].length;
  return (
    length >= 1 &&
    length <= MAX_COLOUR_NAME &&
    name === name.trim() &&
    // eslint-disable-next-line no-control-regex -- control characters are refused on purpose
    !/[\u0000-\u001f\u007f-\u009f]/u.test(name)
  );
}

/** Whether a trimmed name may be stored. */
export const validName = nameFits;

/** The stored `ui.custom-colours` text as a list. Bad lines are dropped, the
 *  first of a repeated colour is kept, and the list stops at 24. */
export function parseCustom(value: string): CustomColour[] {
  const list: CustomColour[] = [];
  if (value === "") return list;
  for (const line of value.split("\n")) {
    if (list.length === MAX_CUSTOM_COLOURS) break;
    const match = STORED_LINE.exec(line);
    if (!match) continue;
    const hex = match[1]!;
    const name = match[2]!;
    if (!nameFits(name) || list.some((entry) => entry.hex === hex)) continue;
    list.push({ hex, name });
  }
  return list;
}

/** The list as the text Rust stores: `#rrggbb Name` lines. */
export function serializeCustom(list: CustomColour[]): string {
  return list.map((entry) => `${entry.hex} ${entry.name}`).join("\n");
}

/** `#abc`, `ABCDEF` and `#AABBCC` as lowercase `#rrggbb`; null when not a colour. */
export function normalizeHex(text: string): string | null {
  const bare = text.trim().replace(/^#/u, "").toLowerCase();
  if (/^[0-9a-f]{3}$/u.test(bare)) return `#${[...bare].map((digit) => digit + digit).join("")}`;
  if (/^[0-9a-f]{6}$/u.test(bare)) return `#${bare}`;
  return null;
}
