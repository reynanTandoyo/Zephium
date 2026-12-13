import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { preferences } from "$domain/preferences";
import { calendar } from "$domain/calendar";
import * as settings from "../lib/settings-state.svelte";
import SettingsLookStage from "./SettingsLookStage.svelte";

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const native = vi.hoisted(() => ({
  settings: {} as Record<string, string>,
  writes: [] as [string, string][],
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000001", kind: "regular" }) },
}));
const account = (id: string, name: string) => ({
  id,
  display_name: name,
  email: `${id}@example.com`,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: `${id}@example.com`,
  colour: "#3b6fd4",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
});
vi.mock("$shared/ipc/bindings", async () => {
  const known: Record<string, (...args: never[]) => Promise<unknown>> = {
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.writes.push([key, value]);
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
    keymapEntries: async () => [],
    mailAccounts: async () => ok([account("acc-1", "Work"), account("acc-2", "Home")]),
    mailFolders: async () => ok([]),
    mailMessages: async () => ({
      status: "ok",
      data: { messages: [], next_before: null, total: 0, from_cache: false },
    }),
    mailCachedMessages: async () => ({
      status: "ok",
      data: { messages: [], next_before: null, total: 0, from_cache: true },
    }),
    mailRules: async () => ok([]),
    mailSavedSearches: async () => ok([]),
    mailSavedContacts: async () => ok([]),
    mailScheduled: async () => ok([]),
    mailSnoozed: async () => ok([]),
    mailCryptoTools: async () => ok({ openpgp: false, smime: false, search: false }),
    calendarAccounts: async () => ok([]),
    calendarCalendars: async () => ok([]),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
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
  calendar.dispose();
  native.settings = {};
  native.writes = [];
});

test("remote images default to asking and can be set to never or always", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  expect(preferences.value("mail.remote_images")).toBe("ask");
  settings.select("mail-general");
  const screen = await render(SettingsLookStage);
  const trigger = screen.getByRole("button", { name: "Remote images" });
  await expect.element(trigger).toHaveTextContent("Ask for each message");
  await trigger.click();
  await screen.getByRole("option", { name: "Never" }).click();
  await expect.element(trigger).toHaveTextContent("Never");
  await trigger.click();
  await screen.getByRole("option", { name: "Always" }).click();
  expect(native.writes).toEqual([
    ["mail.remote_images", "never"],
    ["mail.remote_images", "always"],
  ]);
});

test("the default account is chosen from the accounts, and a removed one reads as the first", async () => {
  native.settings["mail.default_account"] = "gone-account";
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail");
  const screen = await render(SettingsLookStage);
  const trigger = screen.getByRole("button", { name: "Default account for new messages" });
  await expect.element(trigger).toHaveTextContent("First account");
  await trigger.click();
  await screen.getByRole("option", { name: "Home" }).click();
  await expect.element(trigger).toHaveTextContent("Home");
  expect(native.writes).toEqual([["mail.default_account", "acc-2"]]);
});

test("Calendar chooses where Teams meetings open, defaulting to the Teams Essential", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  expect(preferences.value("calendar.teams_join_target")).toBe("essential");
  settings.select("calendar-meetings");
  const screen = await render(SettingsLookStage);
  const trigger = screen.getByRole("button", { name: "Open Teams meetings in", exact: true });
  await expect.element(trigger).toHaveTextContent("Teams Essential");
  const heading = screen.getByText("Open Teams meetings in", { exact: true }).first();
  const anchor = screen.getByRole("textbox", { name: "Personal meeting room" });
  // Relative to the personal meeting room field beside it, so the pane's own scrolling does not count.
  // Rounded to Chromium's 1/64 px layout unit: a fractional scroll leaves float noise
  // in the subtraction, while any real shift is at least one unit.
  const unit = (value: number) => Math.round(value * 64) / 64;
  const rect = () => {
    const box = heading.element().getBoundingClientRect();
    const ref = anchor.element().getBoundingClientRect();
    return [box.left - ref.left, box.top - ref.top, box.width, box.height].map(unit);
  };
  const before = rect();
  await trigger.click();
  await screen.getByRole("option", { name: "A new tab" }).click();
  await expect.element(trigger).toHaveTextContent("A new tab");
  await trigger.click();
  await screen.getByRole("option", { name: "The Teams app" }).click();
  await expect.element(trigger).toHaveTextContent("The Teams app");
  expect(rect()).toEqual(before);
  expect(native.writes).toEqual([
    ["calendar.teams_join_target", "new_tab"],
    ["calendar.teams_join_target", "desktop_app"],
  ]);
});

test("Calendar offers a bounded time zone list, empty meaning this computer", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("calendar-time");
  const screen = await render(SettingsLookStage);
  const trigger = screen.getByRole("button", { name: "Time zone", exact: true });
  await expect.element(trigger).toHaveTextContent("This computer’s time zone");
  await trigger.click();
  await screen.getByRole("option", { name: "Europe / Berlin" }).click();
  await expect.element(trigger).toHaveTextContent("Europe / Berlin");
  await trigger.click();
  await screen.getByRole("option", { name: "This computer’s time zone" }).click();
  expect(native.writes).toEqual([
    ["calendar.time_zone", "Europe/Berlin"],
    ["calendar.time_zone", ""],
  ]);
});
