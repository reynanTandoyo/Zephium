import { describe, expect, test } from "vitest";
import type { TabMenuContext } from "$shared/ipc/bindings";
import type { MenuEntry } from "$shared/ui/Menu";
import { spaceFixture } from "$shared/testing/fixtures";
import { ESSENTIAL_EDIT, tabMenuActions, tabMenuEntries } from "../lib/tab-menu";

function ctx(overrides: Partial<TabMenuContext> = {}): TabMenuContext {
  return {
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
    ...overrides,
  };
}

function items(entries: MenuEntry[]) {
  return entries.filter(
    (entry): entry is Extract<MenuEntry, { kind: "item" }> => entry.kind === "item",
  );
}

function assertEveryIcon(entries: MenuEntry[]) {
  for (const entry of entries) {
    if (entry.kind === "item") expect(entry.icon, entry.id).toBeDefined();
    if (entry.kind === "submenu") {
      expect(entry.icon, entry.label).toBeDefined();
      assertEveryIcon(entry.entries);
    }
  }
}

describe("tabMenuActions & tabMenuEntries", () => {
  const spaces = [spaceFixture("home", "Home"), spaceFixture("work", "Work")];

  test("web tab has 5 quick actions, full list, Move to Space submenu, and icons on every item", () => {
    const c = ctx();
    const actions = tabMenuActions(c);
    expect(actions.map((a) => a.id)).toEqual([
      "reload",
      "duplicate",
      "copyLink",
      "bookmark",
      "readingList",
      "close",
    ]);
    for (const action of actions) {
      expect(action.icon, action.id).toBeDefined();
      expect(action.disabled).toBeFalsy();
    }

    const entries = tabMenuEntries(c, spaces, "home", false);
    assertEveryIcon(entries);
    const ids = items(entries).map((i) => i.id);
    expect(ids).toEqual(["keep", "split", "mute", "closeOthers", "closeBelow", "clearSiteData"]);
    const move = entries.find((e) => e.kind === "submenu");
    expect(move).toBeDefined();
    if (move?.kind === "submenu") {
      expect(items(move.entries).map((i) => i.id)).toEqual(["space=work"]);
    }
  });

  test("blank tab disables duplicate, copyLink, bookmark, clearSiteData, keep, mute", () => {
    const c = ctx({ page: false, can_split: false, others: false, below: false });
    const actions = tabMenuActions(c);
    const byAction = Object.fromEntries(actions.map((a) => [a.id, a]));
    expect(byAction.reload?.disabled).toBeFalsy();
    expect(byAction.duplicate?.disabled).toBe(true);
    expect(byAction.copyLink?.disabled).toBe(true);
    expect(byAction.bookmark?.disabled).toBe(true);
    expect(byAction.close?.disabled).toBeFalsy();

    const byItem = Object.fromEntries(
      items(tabMenuEntries(c, spaces, "home", false)).map((i) => [i.id, i]),
    );
    expect(byItem.clearSiteData?.disabled).toBe(true);
    expect(byItem.keep?.disabled).toBe(true);
    expect(byItem.split?.disabled).toBe(true);
    expect(byItem.mute?.disabled).toBe(true);
    expect(byItem.closeOthers?.disabled).toBe(true);
    expect(byItem.closeBelow?.disabled).toBe(true);
  });

  test("essential tab shows unkeep and keepAlive checkbox disabled at cap", () => {
    const c = ctx({ essential: true, keep_alive: false, can_keep_alive: false });
    const list = items(tabMenuEntries(c, spaces, "home", false));
    const unkeep = list.find((i) => i.id === "unkeep");
    const keepAlive = list.find((i) => i.id === "keepAlive");
    expect(unkeep).toBeDefined();
    expect(keepAlive).toBeDefined();
    expect(keepAlive?.checked).toBe(false);
    expect(keepAlive?.disabled).toBe(true);
  });

  test("an Essential offers Edit between Remove and keep-running, with its icon", () => {
    const entries = tabMenuEntries(ctx({ essential: true }), spaces, "home", false);
    assertEveryIcon(entries);
    const ids = items(entries).map((i) => i.id);
    expect(ids.slice(0, 3)).toEqual(["unkeep", ESSENTIAL_EDIT, "keepAlive"]);
    const edit = items(entries).find((i) => i.id === ESSENTIAL_EDIT);
    expect(edit?.icon).toBeDefined();
    expect(edit?.disabled).toBeFalsy();
  });

  test("a normal tab has no Edit entry", () => {
    const ids = items(tabMenuEntries(ctx(), spaces, "home", false)).map((i) => i.id);
    expect(ids).not.toContain(ESSENTIAL_EDIT);
  });

  test("a private window offers no Edit, even for an Essential", () => {
    const ids = items(tabMenuEntries(ctx({ essential: true }), spaces, "home", true)).map(
      (i) => i.id,
    );
    expect(ids).not.toContain(ESSENTIAL_EDIT);
    expect(ids).toContain("unkeep");
  });

  test("private profile omits Move to Space submenu", () => {
    const entries = tabMenuEntries(ctx(), spaces, "home", true);
    expect(entries.some((e) => e.kind === "submenu")).toBe(false);
  });

  test("media menu has no quick actions and only stopCapture and mute", () => {
    const c = ctx({
      media_only: true,
      capture: "0000000000000001",
      capture_camera: true,
      capture_microphone: false,
    });
    expect(tabMenuActions(c)).toEqual([]);
    const entries = tabMenuEntries(c, spaces, "home", false);
    assertEveryIcon(entries);
    expect(items(entries).map((i) => i.id)).toEqual(["stopCapture", "mute"]);
  });
});
