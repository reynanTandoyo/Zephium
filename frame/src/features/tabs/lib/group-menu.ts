import * as m from "$shared/i18n/messages";
import type { IconSvgElement } from "@hugeicons/svelte";
import type { MenuEntry } from "$shared/ui/Menu";
import { tabGroups } from "$domain/tabs";

const COLOUR_NAMES: readonly (() => string)[] = [
  m.tab_group_colour_0,
  m.tab_group_colour_1,
  m.tab_group_colour_2,
  m.tab_group_colour_3,
  m.tab_group_colour_4,
  m.tab_group_colour_5,
  m.tab_group_colour_6,
  m.tab_group_colour_7,
  m.tab_group_colour_8,
  m.tab_group_colour_9,
];

export const colourId = (index: number) => `colour=${index}`;

/** The colour index a menu id names, or null for any other id. */
export function parseColourId(id: string): number | null {
  const match = /^colour=(\d)$/.exec(id);
  if (!match) return null;
  const index = Number(match[1]);
  return index < tabGroups.GROUP_COLOURS ? index : null;
}

/** The context menu of a group's header row. */
export function groupMenuEntries(
  icons: {
    rename: IconSvgElement;
    colour: IconSvgElement;
    ungroup: IconSvgElement;
    close: IconSvgElement;
  },
  colour: number,
): MenuEntry[] {
  return [
    { kind: "item", id: "rename", label: m.tab_group_rename(), icon: icons.rename },
    {
      kind: "submenu",
      label: m.tab_group_colour(),
      icon: icons.colour,
      entries: COLOUR_NAMES.map((name, index) => ({
        kind: "item" as const,
        id: colourId(index),
        label: name(),
        radio: true,
        checked: index === colour,
      })),
    },
    { kind: "item", id: "ungroup", label: m.tab_group_ungroup(), icon: icons.ungroup },
    { kind: "separator" },
    { kind: "item", id: "close", label: m.tab_group_close(), icon: icons.close, danger: true },
  ];
}
