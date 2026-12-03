import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { SitePermissionsView } from "$shared/ipc/bindings";
import { preferences } from "$domain/preferences";
import NotificationsPage from "../components/sections/NotificationsPage.svelte";

const native = vi.hoisted(() => ({
  writes: [] as [string, string][],
  sites: {
    entries: [
      {
        origin: "https://teams.microsoft.com",
        kind: "notifications" as const,
        decision: "allow" as const,
        scheme: null,
      },
      {
        origin: "https://web.whatsapp.com",
        kind: "notifications" as const,
        decision: "block" as const,
        scheme: null,
      },
      {
        origin: "https://meet.example",
        kind: "camera" as const,
        decision: "allow" as const,
        scheme: null,
      },
    ],
  } as SitePermissionsView,
  setPermission: vi.fn(async () => true),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async () => null,
    settingSet: async (key: string, value: string) => {
      native.writes.push([key, value]);
      return { accepted: true, operation_id: null };
    },
  });
});

vi.mock("$domain/permissions", () => ({
  sitePermissions: {
    list: async () => native.sites,
    set: native.setPermission,
  },
}));

beforeEach(async () => {
  await page.viewport(900, 700);
  await preferences.init();
  native.writes = [];
  native.setPermission.mockClear();
});

afterEach(async () => {
  await cleanup();
  preferences.dispose();
  vi.clearAllMocks();
});

test("renders master switch, enabled sources, and notification sites without shifting layout", async () => {
  const screen = await render(NotificationsPage);

  const master = screen.getByRole("switch", { name: "Allow notifications" });
  await expect.element(master).toBeVisible();
  await expect
    .element(screen.getByRole("switch", { name: "New-mail notifications" }))
    .toBeVisible();
  await expect.element(screen.getByRole("switch", { name: "Calendar reminders" })).toBeVisible();
  await expect.element(screen.getByRole("switch", { name: "Time & focus alerts" })).toBeVisible();
  await expect.element(screen.getByRole("switch", { name: "Work alerts" })).toBeVisible();

  const teamsSwitch = screen.getByRole("switch", { name: "https://teams.microsoft.com" });
  await expect.element(teamsSwitch).toBeVisible();
  await expect
    .element(screen.getByRole("switch", { name: "https://web.whatsapp.com" }))
    .toBeVisible();
  // Non-notification permissions are excluded.
  expect(screen.container.textContent).not.toContain("https://meet.example");

  const beforeRect = teamsSwitch.element().getBoundingClientRect();
  await master.click();
  expect(native.writes).toContainEqual(["notifications.enabled", "false"]);
  const afterRect = teamsSwitch.element().getBoundingClientRect();
  expect(afterRect.top).toBeCloseTo(beforeRect.top, 0);
  expect(afterRect.left).toBeCloseTo(beforeRect.left, 0);

  await teamsSwitch.click();
  expect(native.setPermission).toHaveBeenCalledExactlyOnceWith(
    "https://teams.microsoft.com",
    "notifications",
    "block",
  );
});
