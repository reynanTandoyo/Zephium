import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { flushSync } from "svelte";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { preferences } from "$domain/preferences";
import { emitNativeEvent } from "$shared/testing/native-events";
import * as settings from "../lib/settings-state.svelte";
import SettingsLookStage from "./SettingsLookStage.svelte";

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const native = vi.hoisted(() => ({ settings: {} as Record<string, string> }));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000001", kind: "regular" }) },
}));
const mail = (id: string, email: string, oauth: boolean) => ({
  id,
  display_name: email.split("@")[0]!,
  email,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: email,
  colour: "#3b6fd4",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
  ...(oauth ? { oauth: { provider: "google", client_id: "c", tenant: null } } : {}),
});
vi.mock("$shared/ipc/bindings", async () => {
  const known: Record<string, (...args: never[]) => Promise<unknown>> = {
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    keymapEntries: async () => [],
    oauthBuiltinProviders: async () => [],
    mailAccounts: async () =>
      ok([
        mail("m1", "me@gmail.com", true),
        mail("m2", "ein.sehr.langer.name@beispiel-unternehmen.example", false),
      ]),
    calendarAccounts: async () =>
      ok([
        {
          id: "c1",
          kind: "google",
          name: "Google Calendar",
          server_url: "https://www.googleapis.com/calendar/v3",
          username: "me@gmail.com",
          oauth: { client_id: "c", tenant: null },
        },
      ]),
  };
  return {
    commands: new Proxy(known, {
      get: (target, key) =>
        typeof key === "string" ? (target[key] ?? (async () => null)) : undefined,
    }),
  };
});

afterEach(() => {
  preferences.dispose();
  native.settings = {};
});

const rect = (el: Element) => {
  const { x, y, width } = el.getBoundingClientRect();
  return [x, y, width].map((n) => Math.round(n * 10) / 10);
};

test("Settings > Accounts lists every account once, with the Mail and Calendar switches", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("accounts");
  const screen = await render(SettingsLookStage);
  await expect.element(screen.getByRole("heading", { name: "Accounts", level: 2 })).toBeVisible();
  // It sits under Features in the navigation and is the current page.
  const current = [...screen.container.querySelectorAll('[aria-current="page"]')].map(
    (item) => item.textContent,
  );
  expect(current).toEqual(["Accounts"]);
  await expect.element(screen.getByText("me@gmail.com", { exact: false }).first()).toBeVisible();
  const rows = [...document.querySelectorAll<HTMLElement>(".entry:not(.add-entry)")];
  // The Google mailbox and calendar are one row; the password mailbox is another.
  expect(rows.map((row) => row.dataset.kind)).toEqual(["google", "imap"]);
  // The switches live in each account's detail view, opened from its row.
  const open = async (row: HTMLElement) => {
    row.querySelector<HTMLButtonElement>(".row-button")!.click();
    await expect.poll(() => document.querySelector(".detail")).not.toBeNull();
    return document.querySelector<HTMLElement>(".detail")!;
  };
  const google = await open(rows[0]!);
  expect(google.querySelectorAll('[role="switch"][aria-checked="true"]')).toHaveLength(2);
  google.querySelector<HTMLButtonElement>(".detail-bar button")!.click();
  await expect.poll(() => document.querySelector(".detail")).toBeNull();
  const password = await open(document.querySelectorAll<HTMLElement>(".entry:not(.add-entry)")[1]!);
  const calendarSwitch = password.querySelector<HTMLButtonElement>('[aria-label="Calendar"]')!;
  expect(calendarSwitch.disabled).toBe(true);
  await screen.unmount();
});

test("adding an account swaps the list for the form inside the same card and navigation", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("accounts");
  const screen = await render(SettingsLookStage);
  await expect.element(screen.getByRole("button", { name: "Add account" })).toBeVisible();
  const frame = () =>
    Object.fromEntries(
      [".browser-sidebar", ".page", ".ui-settings-section", ".ui-settings-group"].map(
        (selector) => [selector, rect(document.querySelector(selector)!)],
      ),
    );
  // The page eases in over 200ms; measure once it has settled.
  await new Promise((resolve) => setTimeout(resolve, 400));
  const before = frame();
  await screen.getByRole("button", { name: "Add account" }).click();
  await expect.element(screen.getByRole("heading", { name: "Add an account" })).toBeVisible();
  expect(frame()).toEqual(before);
  // Cancel returns to the list.
  await screen.getByRole("button", { name: "Cancel" }).click();
  await expect.element(screen.getByText("me@gmail.com", { exact: false }).first()).toBeVisible();
  expect(frame()).toEqual(before);
  await screen.unmount();
});

test("a feature that is switched off loses its switch in the account, and the page its place with both off", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("accounts");
  const screen = await render(SettingsLookStage);
  await expect.element(screen.getByText("me@gmail.com", { exact: false }).first()).toBeVisible();
  document.querySelector<HTMLElement>(".entry:not(.add-entry) .row-button")!.click();
  await expect.poll(() => document.querySelector(".detail")).not.toBeNull();
  const names = () =>
    [...document.querySelectorAll('.detail [role="switch"]')].map((el) =>
      el.getAttribute("aria-label"),
    );
  expect(names()).toEqual(["Mail", "Calendar"]);
  const flip = (feature: string, on: boolean) => {
    emitNativeEvent("uiCommand", `preference.${feature}.enabled=${on}`);
    flushSync();
  };
  flip("calendar", false);
  await expect.poll(names).toEqual(["Mail"]);
  flip("calendar", true);
  flip("mail", false);
  await expect.poll(names).toEqual(["Calendar"]);
  flip("calendar", false);
  // Neither feature is on: the page is gone and Features shows instead.
  await expect.poll(() => document.querySelector(".accounts")).toBeNull();
  await screen.unmount();
});
