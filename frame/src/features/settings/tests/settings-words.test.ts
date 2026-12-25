import { beforeAll, describe, expect, it } from "vitest";
import { loadEverydayWords } from "../lib/everyday-words.svelte";
import { searchSettings } from "../lib/settings-model";

// Words a person would type, each with the page it must open.
const words = [
  ["dark mode", "appearance"],
  ["text size", "appearance"],
  ["animations", "appearance"],
  ["swatch", "colours"],
  ["avatar", "profiles"],
  ["automation", "work"],
  ["abilities", "skills"],
  ["forget", "memory"],
  ["allowed websites", "sites"],
  ["claude", "mcp-server"],
  ["connectors", "mcp"],
  ["github", "mcp"],
  ["signature", "mail"],
  ["imap", "mail"],
  ["spam", "mail-rules"],
  ["address book", "mail-contacts"],
  ["pgp", "mail-encryption"],
  ["certificate", "mail-encryption"],
  ["caldav", "calendar"],
  ["holidays", "calendar"],
  ["sign in", "accounts"],
  ["microsoft", "accounts"],
  ["password", "privacy"],
  ["vpn", "privacy"],
  ["passkey", "privacy"],
  ["cookies", "privacy"],
  ["adblock", "privacy"],
  ["history", "privacy"],
  ["hotkey", "shortcuts"],
  ["bookmarks", "general"],
  ["autostart", "general"],
  ["homepage", "general"],
  ["download folder", "general"],
  ["language", "general"],
  ["ram", "performance"],
  ["battery", "performance"],
  ["duckduckgo", "search"],
  ["upgrade", "about"],
  ["magnify", "appearance"],
  ["backup", "general"],
  ["bitwarden", "privacy"],
  ["extension", "privacy"],
  ["incognito", "privacy"],
  ["voice", "ai"],
  ["24-hour", "general"],
  ["working hours", "calendar-time"],
  ["holiday", "calendar"],
] as const;

describe("everyday words", () => {
  beforeAll(loadEverydayWords);
  it.each(words)("%s opens %s", (query, section) => {
    expect(searchSettings(query).map((result) => result.section)).toContain(section);
  });
  it("marks the setting a word belongs to", () => {
    expect(searchSettings("dark mode").map((result) => result.target)).toContain(
      "appearance.theme",
    );
    expect(searchSettings("bookmarks").map((result) => result.target)).toContain("general.import");
  });
});
