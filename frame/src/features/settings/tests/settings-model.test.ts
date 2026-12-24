import { beforeAll, describe, expect, it, vi } from "vitest";
import { searchSections } from "../lib/settings-model";

describe("settings discovery", () => {
  it("finds nested preferences by their localized vocabulary", () => {
    expect(searchSections("interface language").map((section) => section.id)).toContain("general");
    expect(searchSections("motion").map((section) => section.id)).toContain("appearance");
    expect(searchSections("download").map((section) => section.id)).toContain("general");
  });
  it("matches every search word and distinguishes no results", () => {
    expect(searchSections("  WINDOW tint  ").map((section) => section.id)).toEqual(["appearance"]);
    expect(searchSections("accent downloads")).toEqual([]);
    expect(searchSections("unfindablephrase")).toEqual([]);
  });
});

it("finds the agent destinations without exposing unimplemented controls", async () => {
  const { searchSettings, searchSections, sections } = await import("../lib/settings-model");
  expect(sections.some((section) => String(section.id) === "plugins")).toBe(false);
  expect(searchSections("models").some((section) => section.id === "ai")).toBe(true);
  expect(searchSections("site access").some((section) => section.id === "sites")).toBe(true);
  expect(searchSections("MCP").some((section) => section.id === "mcp")).toBe(true);
  for (const query of ["API key", "Jev", "TypeSafe"]) {
    expect(searchSettings(query).map(({ section, target }) => ({ section, target }))).toEqual([
      { section: "ai", target: "work.decisions.key" },
    ]);
  }
  expect(searchSettings("Decisions").some((result) => result.section === "work")).toBe(false);
  expect(searchSettings("reset settings").some((result) => result.target === "about.reset")).toBe(
    true,
  );
});

it("has no Account page: every section belongs to a group", async () => {
  const { groups, sections, searchSettings } = await import("../lib/settings-model");
  expect(sections.some((section) => String(section.id) === "account")).toBe(false);
  expect(sections.every((section) => groups.some((group) => group.id === section.group))).toBe(
    true,
  );
  expect(searchSettings("account").some((result) => String(result.section) === "account")).toBe(
    false,
  );
});

it("groups sections as Profiles, Features, App, Browser, AI, Work, Mail, Calendar and Tools with stable ids", async () => {
  const { groups, sections } = await import("../lib/settings-model");
  const listed = (group: string) =>
    sections.filter((section) => section.group === group).map((section) => section.id);
  expect(groups.map((group) => group.id)).toEqual([
    "profiles",
    "features",
    "app",
    "browser",
    "ai",
    "work",
    "mail",
    "calendar",
    "tools",
  ]);
  expect(listed("mail")).toEqual([
    "mail",
    "mail-general",
    "mail-rules",
    "mail-contacts",
    "mail-encryption",
  ]);
  expect(listed("calendar")).toEqual([
    "calendar",
    "calendar-time",
    "calendar-reminders",
    "calendar-meetings",
  ]);
  expect(listed("profiles")).toEqual(["profiles"]);
  expect(listed("features")).toEqual(["features", "notifications", "permissions", "accounts"]);
  expect(listed("app")).toEqual([
    "general",
    "appearance",
    "colours",
    "privacy",
    "performance",
    "shortcuts",
    "about",
  ]);
  expect(listed("browser")).toEqual(["tabs", "newtab", "search"]);
  expect(listed("ai")).toEqual(["ai", "skills", "memory", "sites", "mcp-server"]);
  expect(listed("work")).toEqual(["work", "mcp"]);
  expect(listed("tools")).toEqual(["focus"]);
  expect(sections).toHaveLength(new Set(sections.map((section) => section.id)).size);
});
it("finds every real tab option", async () => {
  const { searchSettings } = await import("../lib/settings-model");
  for (const [query, target] of [
    ["archive", "tabs.archive"],
    ["other apps", "tabs.external"],
    ["close buttons", "tabs.close-button"],
    ["login", "general.login"],
  ]) {
    expect(searchSettings(query!).some((result) => result.target === target)).toBe(true);
  }
});

it("finds the page zoom options", async () => {
  const { searchSettings } = await import("../lib/settings-model");
  for (const [query, target] of [
    ["default zoom", "appearance.zoom"],
    ["zoom levels", "appearance.zoom-levels"],
  ]) {
    expect(searchSettings(query!).some((result) => result.target === target)).toBe(true);
  }
});

it("takes each feature's pages out of navigation and search while its switch is off", async () => {
  const off = new Set<string>();
  vi.resetModules();
  vi.doMock("$domain/preferences", async (actual) => {
    const real = (await actual()) as typeof import("$domain/preferences");
    return {
      preferences: {
        ...real.preferences,
        aiEnabled: () => !off.has("ai"),
        enabled: (feature: string) => !off.has(feature),
      },
    };
  });
  const model = await import("../lib/settings-model");
  const { shownSections, shownGroups, effectiveSection, searchSettings, searchSections } = model;
  const shown = () => shownSections().map((section) => section.id);
  const tree = () => shownGroups().map((group) => [group.id, group.items.map((item) => item.id)]);
  expect(tree()).toEqual([
    ["profiles", ["profiles"]],
    ["features", ["features", "notifications", "permissions", "accounts"]],
    ["app", ["general", "appearance", "colours", "privacy", "performance", "shortcuts", "about"]],
    ["browser", ["tabs", "newtab", "search"]],
    ["ai", ["ai", "skills", "memory", "sites", "mcp-server"]],
    ["work", ["work", "mcp"]],
    ["mail", ["mail", "mail-general", "mail-rules", "mail-contacts", "mail-encryption"]],
    ["calendar", ["calendar", "calendar-time", "calendar-reminders", "calendar-meetings"]],
    ["tools", ["focus"]],
  ]);

  off.add("ai");
  const aiPages = new Set(["ai", "skills", "memory", "sites", "mcp-server"]);
  expect(shown().filter((id) => aiPages.has(id))).toEqual([]);
  expect(shown()).toEqual(expect.arrayContaining(["work", "mcp", "focus"]));
  expect(tree().map(([id]) => id)).not.toContain("ai");
  for (const query of ["models", "skills", "memory", "site access", "API key", "dictation"])
    expect(searchSettings(query).some((result) => aiPages.has(result.section))).toBe(false);
  expect(searchSections("models").some((section) => aiPages.has(section.id))).toBe(false);
  expect(effectiveSection("skills").id).toBe("features");

  off.delete("ai");
  off.add("work");
  expect(shown()).not.toContain("work");
  expect(shown()).not.toContain("mcp");
  expect(shown()).toEqual(
    expect.arrayContaining(["ai", "skills", "memory", "sites", "mcp-server"]),
  );
  expect(tree().map(([id]) => id)).not.toContain("work");
  expect(searchSettings("connections").some((result) => result.section === "mcp")).toBe(false);
  expect(effectiveSection("mcp").id).toBe("features");

  off.add("ai");
  off.add("time");
  expect(tree()).toEqual([
    ["profiles", ["profiles"]],
    ["features", ["features", "notifications", "permissions", "accounts"]],
    ["app", ["general", "appearance", "colours", "privacy", "performance", "shortcuts", "about"]],
    ["browser", ["tabs", "newtab", "search"]],
    ["mail", ["mail", "mail-general", "mail-rules", "mail-contacts", "mail-encryption"]],
    ["calendar", ["calendar", "calendar-time", "calendar-reminders", "calendar-meetings"]],
  ]);
  expect(effectiveSection("focus").id).toBe("features");
  expect(effectiveSection("general").id).toBe("general");
  // Features and its switches stay findable, so a feature can be switched back on.
  expect(searchSettings("AI").map((result) => result.target)).toContain("ai.enabled");

  // Mail and Calendar rows leave search with their switches.
  expect(searchSettings("reminder").some((result) => result.target === "calendar.reminders")).toBe(
    true,
  );
  expect(
    searchSettings("notifications").find((result) => result.target === "mail.notifications")
      ?.section,
  ).toBe("mail-general");
  expect(
    searchSettings("reminder").find((result) => result.target === "calendar.reminders")?.section,
  ).toBe("calendar-reminders");
  off.add("calendar");
  off.add("mail");
  expect(searchSettings("reminder").some((result) => result.target === "calendar.reminders")).toBe(
    false,
  );
  expect(
    searchSettings("notifications").some((result) => result.target === "mail.notifications"),
  ).toBe(false);
  // The mail switches' own rows moved to Reading and sending (T-917).
  expect(searchSettings("notifications").some((result) => result.section === "mail-general")).toBe(
    false,
  );
  expect(searchSettings("calendar").map((result) => result.target)).toContain("calendar.enabled");
  expect(tree().map(([id]) => id)).toEqual(["profiles", "features", "app", "browser"]);
  expect(effectiveSection("mail").id).toBe("features");
  expect(effectiveSection("mail-rules").id).toBe("features");
  expect(effectiveSection("calendar").id).toBe("features");
  expect(searchSections("accounts").some((s) => s.id === "mail" || s.id === "calendar")).toBe(
    false,
  );
  // One list for both features: Accounts follows Mail or Calendar, whichever is on (T-234).
  expect(shown()).not.toContain("accounts");
  expect(effectiveSection("accounts").id).toBe("features");
  expect(searchSections("accounts").some((section) => section.id === "accounts")).toBe(false);
  off.delete("mail");
  expect(tree().map(([id]) => id)).toEqual(["profiles", "features", "app", "browser", "mail"]);
  expect(effectiveSection("mail").id).toBe("mail");
  expect(effectiveSection("accounts").id).toBe("accounts");
  off.add("mail");
  off.delete("calendar");
  expect(tree().map(([id]) => id)).toEqual(["profiles", "features", "app", "browser", "calendar"]);
  off.delete("mail");
  off.add("calendar");
  vi.doUnmock("$domain/preferences");
});
it("offers SmartScreen search results only on Windows", async () => {
  for (const windows of [false, true]) {
    vi.resetModules();
    vi.doMock("$shared/platform", () => ({ IS_WINDOWS: windows, IS_MAC: !windows }));
    const model = await import("../lib/settings-model");
    expect(
      model.searchSettings("SmartScreen").some((field) => field.target === "privacy.smartscreen"),
    ).toBe(windows);
    expect(model.searchSections("SmartScreen").some((section) => section.id === "privacy")).toBe(
      windows,
    );
  }
  vi.doUnmock("$shared/platform");
});

describe("About localization", () => {
  beforeAll(async () => {
    await import("svelte/server");
    await import("../components/sections/AboutPage.svelte");
  }, 30_000);

  it.each([true, false])(
    "About localizes update reasons and install timing (mac=%s)",
    async (mac) => {
      vi.resetModules();
      vi.doMock("$shared/platform", () => ({ IS_MAC: mac, IS_WINDOWS: !mac }));
      let reason: "previousInstallIncomplete" | "workNotSaved" | "activityCheckFailed" =
        "previousInstallIncomplete";
      vi.doMock("$domain/updates", () => ({
        updates: {
          status: () => ({ state: "ready", version: "1.0.5", retry_reason: reason }),
          pendingRelaunch: () => false,
        },
        releaseNotesUrl: () => "",
        systemUpdateTarget: () => null,
      }));
      try {
        const { render } = await import("svelte/server");
        const { default: AboutPage } = await import("../components/sections/AboutPage.svelte");
        for (const [value, message] of [
          [
            "previousInstallIncomplete",
            "The previous update did not finish. Your downloaded update is still ready to install.",
          ],
          ["activityCheckFailed", "Couldn’t check for active downloads. Try again."],
          [
            "workNotSaved",
            "Your work could not be saved. The update is still ready; try again after saving.",
          ],
        ] as const) {
          reason = value;
          const html = render(AboutPage).body;
          expect(html).toContain(message);
          expect(html).toContain(
            "New versions download in the background and install when you relaunch.",
          );
        }
      } finally {
        vi.doUnmock("$shared/platform");
        vi.doUnmock("$domain/updates");
        vi.resetModules();
      }
    },
  );
});

it.each([
  ["macOS 26.1.0", true],
  ["Windows 11", false],
  [undefined, true],
] as const)(
  "update install timing uses native OS %s despite the user agent",
  async (os, windows) => {
    vi.resetModules();
    vi.doMock("$shared/platform", () => ({ IS_WINDOWS: windows, IS_MAC: !windows }));
    try {
      const { fields } = await import("../lib/catalog");
      expect(fields["updates.auto-check"].description(os)).toBe(
        os?.startsWith("macOS")
          ? "New versions download in the background and install when you relaunch or quit."
          : "New versions download in the background and install when you relaunch.",
      );
    } finally {
      vi.doUnmock("$shared/platform");
      vi.resetModules();
    }
  },
);
