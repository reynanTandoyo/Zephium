import { beforeEach, describe, expect, it, vi } from "vitest";

// T-918: the launcher's own settings index offers the Mail pages, each opening
// at its own Settings page, and only while Mail is on.
const off = vi.hoisted(() => new Set<string>());
vi.mock("$domain/preferences", () => ({
  preferences: {
    enabled: (feature: string) => !off.has(feature),
    aiEnabled: () => true,
  },
}));

import { searchLauncherSettings } from "../lib/settings-index";

const sections = (query: string) => searchLauncherSettings(query).map((hit) => hit.section);

beforeEach(() => off.clear());

describe("launcher settings search", () => {
  it("finds the Mail pages by their words", () => {
    expect(sections("openpgp")).toContain("mail-encryption");
    expect(sections("rules")).toContain("mail-rules");
    expect(sections("address book")).toContain("mail-contacts");
    expect(sections("undo send")).toContain("mail-general");
  });

  it("finds the Calendar pages by their words (T-920)", () => {
    expect(sections("working hours")).toContain("calendar-time");
    expect(sections("decline")).toContain("calendar-reminders");
    expect(sections("teams")).toContain("calendar-meetings");
    off.add("calendar");
    expect(sections("working hours")).toEqual([]);
  });

  it("opens the account page for a plain mail search too", () => {
    expect(sections("mail")).toEqual(
      expect.arrayContaining(["mail", "mail-general", "mail-rules", "mail-contacts"]),
    );
  });

  it("offers no Mail page while Mail is off", () => {
    off.add("mail");
    expect(sections("openpgp")).toEqual([]);
    expect(sections("rules")).toEqual([]);
  });

  it("returns nothing for an empty query", () => {
    expect(searchLauncherSettings("   ")).toEqual([]);
  });
});
