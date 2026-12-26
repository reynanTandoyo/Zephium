import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { preferences } from "$domain/preferences";
import * as settingsState from "../lib/settings-state.svelte";
import PermissionsPage from "../components/sections/PermissionsPage.svelte";

const native = vi.hoisted(() => ({
  writes: [] as Array<[string, string]>,
  settings: {} as Record<string, string>,
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.writes.push([key, value]);
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
    sitePermissions: async () => ({
      status: "ok" as const,
      data: {
        kinds: [
          "camera",
          "microphone",
          "geolocation",
          "notifications",
          "popups",
          "clipboard_read",
          "midi",
          "sensors",
          "local_fonts",
          "automatic_downloads",
          "downloads",
          "app_links",
        ],
        entries: [],
        private: false,
        complete: true,
      },
    }),
  });
});

afterEach(() => {
  preferences.dispose();
  native.writes = [];
  native.settings = {};
  settingsState.select("general");
});

test("lists default permission selectors and links to the per-site list in Privacy", async () => {
  await preferences.init();
  const screen = await render(PermissionsPage);

  await expect.element(screen.getByRole("heading", { name: "Camera" })).toBeVisible();
  await expect.element(screen.getByRole("heading", { name: "Microphone" })).toBeVisible();
  await expect.element(screen.getByRole("heading", { name: "Location" })).toBeVisible();
  await expect.element(screen.getByRole("heading", { name: "Notifications" })).toBeVisible();
  // Kinds a default is not applied to are not offered (T-1242).
  for (const name of ["Pop-ups", "Downloads", "App links"])
    await expect
      .element(screen.getByRole("heading", { name, exact: true }))
      .not.toBeInTheDocument();

  await screen.getByRole("button", { name: "Manage sites" }).click();
  expect(settingsState.section()).toBe("websites");
});
