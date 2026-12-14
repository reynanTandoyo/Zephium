import { describe, expect, test } from "vitest";
import type { TabMenuContext } from "$shared/ipc/bindings";
import type { MenuEntry } from "$shared/ui/Menu";
import { spaceFixture } from "$shared/testing/fixtures";
import { GROUP_NEW, GROUP_OUT, parseGroupId, tabMenuEntries } from "../lib/tab-menu";
import { colourId, groupMenuEntries, parseColourId } from "../lib/group-menu";

const ctx: TabMenuContext = {
  page: true,
  can_split: true,
  essential: false,
  keep_alive: false,
  can_keep_alive: true,
  others: true,
  below: true,
  muted: false,
  capture: null,
  capture_camera: false,
  capture_microphone: false,
  media_only: false,
};
const spaces = [spaceFixture("home", "Home")];
const groups = [
  { id: "g1", name: "Work" },
  { id: "g2", name: "Reading" },
];
const ids = (entries: MenuEntry[]) =>
  entries.flatMap((entry) => (entry.kind === "item" ? [entry.id] : []));
const submenu = (entries: MenuEntry[], label: string) =>
  entries.find(
    (entry): entry is Extract<MenuEntry, { kind: "submenu" }> =>
      entry.kind === "submenu" && entry.label === label,
  );

describe("tab menu: groups", () => {
  test("an open tab offers a new group and the space's groups to move to", () => {
    const entries = tabMenuEntries(ctx, spaces, "home", false, true, {
      groupable: true,
      groups,
      current: null,
    });
    expect(ids(entries)).toContain(GROUP_NEW);
    expect(ids(entries)).not.toContain(GROUP_OUT);
    const move = submenu(entries, "Move to group");
    expect(move?.entries.map((entry) => (entry.kind === "item" ? entry.id : ""))).toEqual([
      "group=g1",
      "group=g2",
    ]);
  });

  test("a member can leave its group and moves only to the other groups", () => {
    const entries = tabMenuEntries(ctx, spaces, "home", false, true, {
      groupable: true,
      groups,
      current: "g1",
    });
    expect(ids(entries)).toContain(GROUP_OUT);
    const move = submenu(entries, "Move to group");
    expect(move?.entries.map((entry) => (entry.kind === "item" ? entry.id : ""))).toEqual([
      "group=g2",
    ]);
  });

  test("the only group has no move target for its own member", () => {
    const entries = tabMenuEntries(ctx, spaces, "home", false, true, {
      groupable: true,
      groups: [groups[0]!],
      current: "g1",
    });
    expect(submenu(entries, "Move to group")).toBeUndefined();
    expect(ids(entries)).toContain(GROUP_OUT);
  });

  test("an Essential, a pinned tab and the media menu offer no group entries", () => {
    const off = { groupable: false, groups, current: null };
    for (const context of [ctx, { ...ctx, essential: true }]) {
      const entries = tabMenuEntries(context, spaces, "home", false, true, off);
      expect(ids(entries)).not.toContain(GROUP_NEW);
      expect(submenu(entries, "Move to group")).toBeUndefined();
    }
    const media = tabMenuEntries({ ...ctx, media_only: true }, spaces, "home", false, true, {
      groupable: true,
      groups,
      current: null,
    });
    expect(ids(media)).not.toContain(GROUP_NEW);
  });

  test("callers that name no groups keep the menu as it was", () => {
    expect(ids(tabMenuEntries(ctx, spaces, "home", false))).not.toContain(GROUP_NEW);
  });

  test("a menu id names a group, no group, or something else", () => {
    expect(parseGroupId("group=g1")).toBe("g1");
    expect(parseGroupId(GROUP_OUT)).toBeNull();
    for (const other of [GROUP_NEW, "group=", "space=x", "close", "mute"]) {
      expect(parseGroupId(other), other).toBeUndefined();
    }
  });
});

describe("group menu", () => {
  const icon = {} as never;
  const icons = { rename: icon, colour: icon, ungroup: icon, close: icon };

  test("renames, colours, ungroups and closes, the close one marked as dangerous", () => {
    const entries = groupMenuEntries(icons, 3);
    expect(ids(entries)).toEqual(["rename", "ungroup", "close"]);
    const close = entries.at(-1);
    expect(close?.kind === "item" && close.danger).toBe(true);
  });

  test("the colour submenu lists every colour with the group's own checked", () => {
    const colour = submenu(groupMenuEntries(icons, 3), "Group colour");
    const rows = (colour?.entries ?? []).flatMap((entry) => (entry.kind === "item" ? [entry] : []));
    expect(rows).toHaveLength(10);
    expect(rows.map((row) => row.id)).toEqual(Array.from({ length: 10 }, (_, i) => colourId(i)));
    expect(rows.filter((row) => row.checked).map((row) => row.id)).toEqual([colourId(3)]);
    expect(rows.every((row) => row.radio === true && row.label !== "")).toBe(true);
  });

  test("a colour id is read back, and nothing else is", () => {
    expect(parseColourId(colourId(0))).toBe(0);
    expect(parseColourId(colourId(9))).toBe(9);
    for (const other of ["colour=10", "colour=", "colour=-1", "rename", "colour=1x"]) {
      expect(parseColourId(other), other).toBeNull();
    }
  });
});
