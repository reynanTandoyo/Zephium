import { describe, expect, test } from "vitest";
import type { MenuAction } from "$shared/ui/Menu";
import {
  accountMenu,
  folderMenu,
  messageMenu,
  type MailMenu,
  type MailMenuEntry,
} from "../lib/menus";

type Item = Extract<MailMenuEntry, { kind: "item" }>;

const items = (entries: MailMenuEntry[]): Item[] =>
  entries.filter((entry): entry is Item => entry.kind === "item");
const ids = (entries: MailMenuEntry[]) => items(entries).map((entry) => entry.id);
const actionIds = (actions: MenuAction[]) => actions.map((entry) => entry.id);
const find = (menu: MailMenu, id: string): Item | MenuAction => {
  const found =
    menu.actions.find((entry) => entry.id === id) ??
    items(menu.entries).find((entry) => entry.id === id);
  if (!found) throw new Error(`no entry ${id}`);
  return found;
};

const one = {
  count: 1,
  flagged: false,
  seen: true,
  sameAccount: true,
  ai: false,
  calendar: false,
  tasks: false,
};

describe("message menu", () => {
  test("one message puts quick actions in the top row and the rest in order, with a separator before sender and source", () => {
    const menu = messageMenu(one);
    expect(actionIds(menu.actions)).toEqual([
      "message.reply",
      "message.reply_all",
      "message.forward",
      "message.archive",
      "message.delete",
    ]);
    expect(ids(menu.entries)).toEqual([
      "message.toggle_read",
      "message.toggle_flag",
      "message.move",
      "message.copy",
      "message.junk",
      "message.copy_sender",
      "message.view_source",
      "message.print",
      "message.export_eml",
    ]);
    expect(menu.entries.filter((entry) => entry.kind === "separator")).toHaveLength(1);
    expect(items(menu.entries).some((entry) => entry.id.includes("tab"))).toBe(false);
  });

  test("a single message enables reply, forward, copy sender and view source", () => {
    const menu = messageMenu(one);
    for (const id of [
      "message.reply",
      "message.reply_all",
      "message.forward",
      "message.copy",
      "message.copy_sender",
      "message.view_source",
      "message.print",
      "message.export_eml",
    ]) {
      expect(find(menu, id).disabled).toBeFalsy();
    }
    expect(find(menu, "message.delete").danger).toBe(true);
  });

  test("several chosen messages disable the single-message actions and keep the bulk ones", () => {
    const menu = messageMenu({
      count: 3,
      flagged: false,
      seen: false,
      sameAccount: true,
      ai: false,
      calendar: false,
      tasks: false,
    });
    for (const id of [
      "message.reply",
      "message.reply_all",
      "message.forward",
      "message.copy_sender",
      "message.view_source",
      "message.print",
      "message.export_eml",
    ]) {
      expect(find(menu, id).disabled).toBe(true);
    }
    for (const id of [
      "message.toggle_read",
      "message.toggle_flag",
      "message.move",
      "message.archive",
      "message.junk",
      "message.delete",
    ]) {
      expect(find(menu, id).disabled).toBeFalsy();
    }
  });

  test("copy to is disabled unless every chosen message is in one account", () => {
    const menu = messageMenu({ ...one, sameAccount: false });
    expect(find(menu, "message.copy").disabled).toBe(true);
  });

  test("Ask AI rows show only when AI is usable, as a submenu with the three toolbar actions", () => {
    const off = messageMenu({ ...one, ai: false });
    expect(off.entries.some((entry) => entry.kind === "submenu")).toBe(false);
    expect(off.entries.filter((entry) => entry.kind === "separator")).toHaveLength(1);

    const on = messageMenu({ ...one, ai: true });
    const submenu = on.entries.find((entry) => entry.kind === "submenu");
    expect(submenu).toBeDefined();
    if (submenu?.kind !== "submenu") throw new Error("no Ask AI submenu");
    expect(submenu.id).toBe("message.ask");
    expect(submenu.entries.map((entry) => (entry.kind === "item" ? entry.id : entry.kind))).toEqual(
      ["message.ask.summarize", "message.ask.draft_reply", "message.ask.translate"],
    );
    // The submenu comes after the sender and source rows, behind its own separator.
    expect(on.entries.slice(-2).map((entry) => entry.kind)).toEqual(["separator", "submenu"]);
    // The other rows stay as they were.
    expect(ids(on.entries)).toEqual(ids(off.entries));
  });

  test("Ask AI is offered for several chosen messages too, and its rows are never disabled", () => {
    const several = messageMenu({
      count: 3,
      flagged: false,
      seen: true,
      sameAccount: true,
      ai: true,
      calendar: false,
      tasks: false,
    });
    const submenu = several.entries.find((entry) => entry.kind === "submenu");
    if (submenu?.kind !== "submenu") throw new Error("no Ask AI submenu");
    for (const child of submenu.entries) {
      if (child.kind !== "item") throw new Error("a child is not an item");
      expect(child.disabled).toBeFalsy();
    }
  });

  test("the read and flag rows show the action that applies", () => {
    const unread = messageMenu({ ...one, seen: false, flagged: true });
    const read = messageMenu(one);
    expect(find(unread, "message.toggle_read").label).not.toBe(
      find(read, "message.toggle_read").label,
    );
    expect(find(unread, "message.toggle_flag").label).not.toBe(
      find(read, "message.toggle_flag").label,
    );
  });
});

describe("folder menu", () => {
  test("a system folder shows no rename, move or delete, for every protected role", () => {
    for (const role of ["inbox", "sent", "drafts", "archive", "junk", "trash"] as const) {
      const menu = folderMenu({ role, protected: true, unread: 0 });
      expect(actionIds(menu.actions)).not.toContain("folder.rename");
      expect(ids(menu.entries)).not.toContain("folder.rename");
      expect(ids(menu.entries)).not.toContain("folder.move");
      expect(ids(menu.entries)).not.toContain("folder.delete");
      expect(ids(menu.entries)).toContain("folder.new_sub");
    }
  });

  test("a user folder shows quick actions and move/delete in the list", () => {
    const menu = folderMenu({ role: "other", protected: false, unread: 2 });
    expect(actionIds(menu.actions)).toEqual([
      "folder.mark_read",
      "folder.refresh",
      "folder.new",
      "folder.rename",
    ]);
    expect(ids(menu.entries)).toEqual(["folder.new_sub", "folder.move", "folder.delete"]);
    expect(find(menu, "folder.delete").danger).toBe(true);
    expect(find(menu, "folder.mark_read").disabled).toBeFalsy();
  });

  test("mark all as read is disabled when nothing is unread", () => {
    const menu = folderMenu({ role: "inbox", protected: true, unread: 0 });
    expect(find(menu, "folder.mark_read").disabled).toBe(true);
  });

  test("empty Trash and empty Junk appear only for their own folder, as danger", () => {
    const trash = folderMenu({ role: "trash", protected: true, unread: 0 });
    const junk = folderMenu({ role: "junk", protected: true, unread: 0 });
    expect(find(trash, "folder.empty").danger).toBe(true);
    expect(find(junk, "folder.empty").danger).toBe(true);
    expect(find(trash, "folder.empty").label).not.toBe(find(junk, "folder.empty").label);
    for (const role of ["inbox", "sent", "drafts", "archive", "other"] as const) {
      expect(
        ids(folderMenu({ role, protected: role !== "other", unread: 0 }).entries),
      ).not.toContain("folder.empty");
    }
  });
});

describe("account menu", () => {
  test("puts refresh and settings in the quick row, and toggle, rules and remove in the list", () => {
    const open = accountMenu({ name: "Work", collapsed: false });
    expect(actionIds(open.actions)).toEqual(["account.refresh", "account.settings"]);
    expect(ids(open.entries)).toEqual(["account.toggle", "account.rules", "account.remove"]);
    expect(find(open, "account.remove").danger).toBe(true);
    expect(find(open, "account.settings").danger).toBeFalsy();
  });

  test("the toggle reads Expand while the account is collapsed", () => {
    const open = accountMenu({ name: "Work", collapsed: false });
    const closed = accountMenu({ name: "Work", collapsed: true });
    expect(find(open, "account.toggle").label).not.toBe(find(closed, "account.toggle").label);
  });
});

describe("message menu: event and task (T-713)", () => {
  test("Create event shows only with Calendar on, Create task only where tasks can be added", () => {
    expect(ids(messageMenu(one).entries)).not.toContain("message.create_event");
    const both = messageMenu({ ...one, calendar: true, tasks: true });
    expect(ids(both.entries).slice(-2)).toEqual(["message.create_event", "message.create_task"]);
    expect(both.entries.filter((entry) => entry.kind === "separator")).toHaveLength(2);
    expect(ids(messageMenu({ ...one, tasks: true }).entries)).not.toContain("message.create_event");
  });

  test("both work on one message, so several chosen disable them", () => {
    const several = messageMenu({ ...one, count: 2, calendar: true, tasks: true });
    expect(find(several, "message.create_event").disabled).toBe(true);
    expect(find(several, "message.create_task").disabled).toBe(true);
  });
});

describe("icons", () => {
  const expectAllHaveIcons = (menu: MailMenu) => {
    for (const act of menu.actions) {
      expect(act.icon).toBeDefined();
    }
    const checkEntries = (entries: MailMenuEntry[]) => {
      for (const entry of entries) {
        if (entry.kind === "separator") continue;
        expect(entry.icon).toBeDefined();
        if (entry.kind === "submenu") checkEntries(entry.entries);
      }
    };
    checkEntries(menu.entries);
  };

  test("every action, item and submenu in message, folder and account menus has an icon", () => {
    expectAllHaveIcons(messageMenu({ ...one, ai: true, calendar: true, tasks: true }));
    expectAllHaveIcons(folderMenu({ role: "trash", protected: false, unread: 3 }));
    expectAllHaveIcons(accountMenu({ name: "Work", collapsed: false }));
  });
});
