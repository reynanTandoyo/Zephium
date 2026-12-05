import { describe, expect, it } from "vitest";
import type { MailFolderRoleV1, MailFolderV1 } from "$shared/ipc/bindings";
import { splitFolders } from "../lib/folder-groups";

function folder(name: string, role: MailFolderRoleV1 = "other"): MailFolderV1 {
  return {
    path: role === "inbox" ? "INBOX" : `[Gmail]/${name}`,
    name,
    delimiter: "/",
    role,
    unread: 0,
    total: 0,
    selectable: true,
    counts_known: true,
  };
}

const SYSTEM: MailFolderV1[] = [
  folder("Inbox", "inbox"),
  folder("Drafts", "drafts"),
  folder("Sent Mail", "sent"),
  folder("All Mail", "archive"),
  folder("Spam", "junk"),
  folder("Trash", "trash"),
];

describe("splitFolders", () => {
  it("puts the six Gmail system folders first in role order and the labels after", () => {
    const labels = Array.from({ length: 12 }, (_, i) => folder(`Label ${i + 1}`));
    const groups = splitFolders([...SYSTEM, ...labels]);
    expect(groups.system.map((f) => f.role)).toEqual([
      "inbox",
      "drafts",
      "sent",
      "archive",
      "junk",
      "trash",
    ]);
    expect(groups.labels).toHaveLength(12);
    expect(groups.labels.map((f) => f.name)).toEqual(labels.map((f) => f.name));
  });

  it("keeps the given order inside each group", () => {
    const groups = splitFolders([
      folder("Inbox", "inbox"),
      folder("Zeta"),
      folder("Sent", "sent"),
      folder("Alpha"),
    ]);
    expect(groups.system.map((f) => f.name)).toEqual(["Inbox", "Sent"]);
    expect(groups.labels.map((f) => f.name)).toEqual(["Zeta", "Alpha"]);
  });

  it("gives an empty labels group to an account without labels", () => {
    const groups = splitFolders(SYSTEM);
    expect(groups.system).toHaveLength(6);
    expect(groups.labels).toEqual([]);
  });

  it("puts the only own folder of a non-Gmail account in labels", () => {
    const groups = splitFolders([
      folder("Inbox", "inbox"),
      folder("Sent", "sent"),
      folder("Projects"),
    ]);
    expect(groups.labels.map((f) => f.name)).toEqual(["Projects"]);
    expect(groups.system.map((f) => f.name)).toEqual(["Inbox", "Sent"]);
  });

  it("handles no folders", () => {
    expect(splitFolders([])).toEqual({ system: [], labels: [] });
  });
});
