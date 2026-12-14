import { describe, expect, test } from "vitest";
import type { MenuEntry } from "$shared/ui/Menu";
import { chromeMenu, SIDEBAR_COMPACT_COMMAND } from "../lib/chrome-menu";

function items(entries: MenuEntry[]) {
  return entries.filter(
    (entry): entry is Extract<MenuEntry, { kind: "item" }> => entry.kind === "item",
  );
}

describe("chromeMenu", () => {
  test("page false disables bookmark and copy link; canSplit false disables split", () => {
    const { actions, entries } = chromeMenu({
      page: false,
      canSplit: false,
      keys: (id) => (id === "pdf.open" ? "Ctrl+O" : undefined),
    });

    expect(actions.map((a) => a.id)).toEqual([
      "tab.new",
      "window.newPrivate",
      "tab.reopen",
      "tool.bookmarks",
      "browser.settings",
    ]);
    for (const action of actions) {
      expect(action.icon, action.id).toBeDefined();
    }

    const list = items(entries);
    for (const item of list) {
      expect(item.icon, item.id).toBeDefined();
    }
    const byId = Object.fromEntries(list.map((i) => [i.id, i]));
    expect(byId["pdf.open"]?.hint).toBe("Ctrl+O");
    expect(byId["bookmark.add"]?.disabled).toBe(true);
    expect(byId["page.copyLink"]?.disabled).toBe(true);
    expect(byId["split.choose"]?.disabled).toBe(true);
    expect(byId[SIDEBAR_COMPACT_COMMAND]?.disabled).toBeFalsy();
  });

  test("page true and canSplit true enable bookmark, copy link and split and forward hints", () => {
    const { entries } = chromeMenu({
      page: true,
      canSplit: true,
      keys: (id) => `key:${id}`,
    });
    const byId = Object.fromEntries(items(entries).map((i) => [i.id, i]));
    expect(byId["bookmark.add"]?.disabled).toBe(false);
    expect(byId["page.copyLink"]?.disabled).toBe(false);
    expect(byId["split.choose"]?.disabled).toBe(false);
    expect(byId["bookmark.add"]?.hint).toBe("key:bookmark.add");
    expect(byId["split.choose"]?.hint).toBe("key:split.choose");
    expect(byId[SIDEBAR_COMPACT_COMMAND]?.hint).toBe(`key:${SIDEBAR_COMPACT_COMMAND}`);
  });

  test("pinning the page as a side panel needs a page and a regular window (fork T-957)", () => {
    const pin = (page: boolean, isPrivate: boolean) =>
      items(
        chromeMenu({ page, private: isPrivate, canSplit: false, keys: () => undefined }).entries,
      ).find((entry) => entry.id === "web_panel.pin");
    expect(pin(true, false)?.disabled).toBe(false);
    expect(pin(false, false)?.disabled).toBe(true);
    expect(pin(true, true)?.disabled).toBe(true);
    const elsewhere = items(
      chromeMenu({ page: true, sidePanels: false, canSplit: false, keys: () => undefined }).entries,
    ).find((entry) => entry.id === "web_panel.pin");
    expect(elsewhere?.disabled).toBe(true);
  });
});
