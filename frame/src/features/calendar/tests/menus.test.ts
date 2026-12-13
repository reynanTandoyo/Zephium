import { describe, expect, it } from "vitest";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";
import { calendarMenu, eventMenu, slotMenu } from "../lib/menus";

function assertAllHaveIcons(actions: MenuAction[], entries: MenuEntry[]) {
  for (const action of actions) {
    expect(action.icon, `action ${action.id} should have an icon`).toBeTruthy();
  }
  for (const entry of entries) {
    if (entry.kind === "separator") continue;
    expect(entry.icon, `entry ${entry.id} should have an icon`).toBeTruthy();
    if (entry.kind === "submenu") {
      assertAllHaveIcons([], entry.entries);
    }
  }
}

describe("calendar menu builders (T-903)", () => {
  it("disables edit and delete for read-only events", () => {
    const menu = eventMenu({
      editable: false,
      canCreate: true,
      meeting: false,
      tasks: false,
      moveTargets: [],
    });

    const edit = menu.actions.find((a) => a.id === "edit");
    const del = menu.actions.find((a) => a.id === "delete");
    const dup = menu.actions.find((a) => a.id === "duplicate");

    expect(edit?.disabled).toBe(true);
    expect(del?.disabled).toBe(true);
    expect(del?.danger).toBe(true);
    expect(dup?.disabled).toBe(false);
    assertAllHaveIcons(menu.actions, menu.entries);
  });

  it("omits join when there is no meeting link and includes it when present", () => {
    const without = eventMenu({
      editable: true,
      canCreate: true,
      meeting: false,
      tasks: false,
      moveTargets: [],
    });
    expect(without.actions.some((a) => a.id === "join")).toBe(false);

    const withMeeting = eventMenu({
      editable: true,
      canCreate: true,
      meeting: true,
      tasks: false,
      moveTargets: [],
    });
    expect(withMeeting.actions.some((a) => a.id === "join")).toBe(true);
    assertAllHaveIcons(withMeeting.actions, withMeeting.entries);
  });

  it("omits move and copy submenus when there are no move targets", () => {
    const without = eventMenu({
      editable: true,
      canCreate: true,
      meeting: false,
      tasks: true,
      moveTargets: [],
    });
    expect(without.entries.some((e) => e.kind === "submenu")).toBe(false);
    expect(without.entries.some((e) => e.kind === "item" && e.id === "task")).toBe(true);
    expect(without.entries.some((e) => e.kind === "item" && e.id === "copy_title")).toBe(true);
    assertAllHaveIcons(without.actions, without.entries);

    const withTargets = eventMenu({
      editable: true,
      canCreate: true,
      meeting: false,
      tasks: true,
      moveTargets: [
        { id: "work", name: "Work" },
        { id: "home", name: "Home" },
      ],
    });
    const move = withTargets.entries.find((e) => e.kind === "submenu" && e.id === "move");
    const copy = withTargets.entries.find((e) => e.kind === "submenu" && e.id === "copy");
    expect(move?.kind).toBe("submenu");
    expect(copy?.kind).toBe("submenu");
    if (move?.kind === "submenu") {
      expect(move.entries.map((e) => (e.kind === "item" ? e.id : ""))).toEqual([
        "move:work",
        "move:home",
      ]);
    }
    if (copy?.kind === "submenu") {
      expect(copy.entries.map((e) => (e.kind === "item" ? e.id : ""))).toEqual([
        "copy:work",
        "copy:home",
      ]);
    }
    assertAllHaveIcons(withTargets.actions, withTargets.entries);
  });

  it("disables new event in slot menu when nothing is writable", () => {
    const readonly = slotMenu({ canCreate: false });
    expect(readonly.actions.find((a) => a.id === "new")?.disabled).toBe(true);
    expect(readonly.actions.find((a) => a.id === "day")?.disabled).toBeUndefined();
    assertAllHaveIcons(readonly.actions, readonly.entries);

    const writable = slotMenu({ canCreate: true });
    expect(writable.actions.find((a) => a.id === "new")?.disabled).toBe(false);
    assertAllHaveIcons(writable.actions, writable.entries);
  });

  it("toggles hide/show label and disables show-only when there are no other calendars", () => {
    const visibleOnly = calendarMenu({ visible: true, others: false });
    expect(visibleOnly.entries).toEqual([]);
    expect(visibleOnly.actions.find((a) => a.id === "only")?.disabled).toBe(true);
    const hideLabel = visibleOnly.actions.find((a) => a.id === "toggle")?.label;
    assertAllHaveIcons(visibleOnly.actions, visibleOnly.entries);

    const hiddenWithOthers = calendarMenu({ visible: false, others: true });
    expect(hiddenWithOthers.actions.find((a) => a.id === "only")?.disabled).toBe(false);
    const showLabel = hiddenWithOthers.actions.find((a) => a.id === "toggle")?.label;
    expect(showLabel).not.toBe(hideLabel);
    assertAllHaveIcons(hiddenWithOthers.actions, hiddenWithOthers.entries);
  });
});
