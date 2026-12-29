import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { preferences } from "$domain/preferences";
import ProtectionControls from "../components/ProtectionControls.svelte";
import { loadEverydayWords } from "../lib/everyday-words.svelte";
import { searchSettings } from "../lib/settings-model";

const native = vi.hoisted(() => ({
  stored: new Map<string, string>(),
  writes: [] as Array<[string, string]>,
}));
vi.mock("$shared/ipc/bindings", async (importOriginal) => {
  const real = await importOriginal<typeof import("$shared/ipc/bindings")>();
  return {
    ...real,
    commands: {
      ...real.commands,
      settingGet: async (key: string) => native.stored.get(key) ?? null,
      settingSet: async (key: string, value: string) => {
        native.writes.push([key, value]);
        native.stored.set(key, value);
        return { accepted: true, operation_id: null };
      },
      searchShortcutDefaults: async () => [],
      blockerUnusedLists: async () => [],
    },
  };
});

vi.mock("$domain/blocker", () => ({
  protection: {
    snapshot: () => ({
      site: null,
      page_counts: { total: 0, ads: 0, trackers: 0, scripts: 0, elements: 0 },
      total_counts: { total: 0, ads: 0, trackers: 0, scripts: 0, elements: 0 },
      page_items: [],
      recent_items: [],
      paused: false,
    }),
    isLoading: () => false,
    hasFailed: () => false,
    reset: vi.fn(),
    refresh: vi.fn().mockResolvedValue(undefined),
  },
  blocker: {
    status: vi.fn(() => ({
      protection: "disabled",
      preference: "authoritative",
      desired_enabled: false,
      can_enable: true,
      can_refresh_sources: true,
      source_phase: "fresh",
      retryable: false,
    })),
    refresh: vi.fn().mockResolvedValue(undefined),
    setEnabled: vi.fn(),
    refreshSources: vi.fn(),
  },
}));

afterEach(() => {
  preferences.dispose();
  native.stored.clear();
  native.writes.length = 0;
  vi.clearAllMocks();
});

test("the cookie banner choice shows Refuse by default", async () => {
  await preferences.init();
  const screen = await render(ProtectionControls);
  await expect.element(screen.getByLabelText("Cookie banners")).toHaveTextContent("Refuse");
  expect(native.writes).toEqual([]);
});

test("the old cookie list switch is gone from Settings", async () => {
  await preferences.init();
  const screen = await render(ProtectionControls);
  await expect.element(screen.getByLabelText("Cookie banners")).toBeVisible();
  expect(screen.container.querySelector('[data-setting="blocker.list.cookies"]')).toBeNull();
  expect(screen.container.textContent).not.toContain("Block cookie notices");
});

test("each choice writes exactly the one banner value", async () => {
  await preferences.init();
  const screen = await render(ProtectionControls);
  const choice = screen.getByLabelText("Cookie banners");
  const picks = [
    ["Only hide", "hide"],
    ["Off", "off"],
    ["Refuse", "refuse"],
  ] as const;
  for (const [name, value] of picks) {
    await choice.click();
    await page.getByRole("option", { name, exact: true }).click();
    await expect.poll(() => preferences.value("blocker.cookie_banners")).toBe(value);
  }
  expect(native.writes).toEqual([
    ["blocker.cookie_banners", "hide"],
    ["blocker.cookie_banners", "off"],
    ["blocker.cookie_banners", "refuse"],
  ]);
});

test("settings search finds the cookie banner choice by cookie, banner and consent", async () => {
  // Zephium loads the everyday words with the first search.
  await loadEverydayWords();
  for (const query of ["cookie", "banner", "consent"]) {
    expect(searchSettings(query).map((result) => result.target)).toContain(
      "blocker.cookie_banners",
    );
  }
});
