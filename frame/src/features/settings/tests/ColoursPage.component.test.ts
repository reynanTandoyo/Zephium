import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { preferences } from "$domain/preferences";
import * as settings from "../lib/settings-state.svelte";
import SettingsLookStage from "./SettingsLookStage.svelte";

const native = vi.hoisted(() => ({
  settings: {} as Record<string, string>,
  writes: [] as [string, string][],
}));
vi.mock("$shared/ipc/bindings", async () => {
  const known: Record<string, (...args: never[]) => Promise<unknown>> = {
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.writes.push([key, value]);
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
    keymapEntries: async () => [],
  };
  return {
    commands: new Proxy(known, {
      get: (target, key) =>
        typeof key === "string"
          ? (target[key] ?? (async () => ({ status: "error", error: "unavailable" })))
          : undefined,
    }),
  };
});

afterEach(() => {
  preferences.dispose();
  native.settings = {};
  native.writes = [];
});

test("Colours lists the named defaults and keeps own colours that save to the setting", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("colours");
  const screen = await render(SettingsLookStage);
  await expect.element(screen.getByRole("radio", { name: "Colours", exact: true })).toBeChecked();
  await expect.element(screen.getByText("Tomato", { exact: true })).toBeVisible();
  await expect.element(screen.getByText("Storm", { exact: true })).toBeVisible();
  await expect.element(screen.getByText("No custom colours yet.")).toBeVisible();

  await screen.getByRole("button", { name: "Add colour", exact: true }).click();
  const hex = screen.getByRole("textbox", { name: "Colour code" });
  await hex.fill("1188aa");
  await hex.element().blur();
  await screen.getByRole("textbox", { name: "Name", exact: true }).fill("Sea");
  await screen.getByRole("button", { name: "Add colour", exact: true }).click();
  await expect.element(screen.getByRole("button", { name: "Rename Sea" })).toBeVisible();
  expect(native.writes).toEqual([["ui.custom-colours", "#1188aa Sea"]]);

  await screen.getByRole("button", { name: "Rename Sea" }).click();
  await screen.getByRole("textbox", { name: "Name", exact: true }).fill("Ocean");
  await screen.getByRole("button", { name: "Save", exact: true }).click();
  await expect.element(screen.getByRole("button", { name: "Rename Ocean" })).toBeVisible();
  expect(native.writes.at(-1)).toEqual(["ui.custom-colours", "#1188aa Ocean"]);

  await screen.getByRole("button", { name: "Delete Ocean" }).click();
  await expect.element(screen.getByText(/switch to Eucalyptus\./u)).toBeVisible();
  await screen.getByRole("button", { name: "Keep", exact: true }).click();
  expect(native.writes).toHaveLength(2);
  await screen.getByRole("button", { name: "Delete Ocean" }).click();
  await screen.getByRole("button", { name: "Delete Ocean" }).click();
  await expect.element(screen.getByText("No custom colours yet.")).toBeVisible();
  expect(native.writes.at(-1)).toEqual(["ui.custom-colours", ""]);
});
