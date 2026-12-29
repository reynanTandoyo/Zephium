import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { preferences } from "$domain/preferences";
import { calendar } from "$domain/calendar";
import { disposeAllMailStores } from "$domain/mail";
import { emitNativeEvent } from "$shared/testing/native-events";
import * as settings from "../lib/settings-state.svelte";
import SettingsLookStage from "./SettingsLookStage.svelte";

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const native = vi.hoisted(() => ({
  settings: {} as Record<string, string>,
  writes: [] as [string, string][],
  mailAccounts: null as unknown as () => Promise<unknown>,
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000001", kind: "regular" }) },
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
    mailAccounts: () => native.mailAccounts(),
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
    mailSavedContacts: async () => ok([]),
    mailCryptoTools: async () => ok({ openpgp: false, smime: false, search: false }),
    calendarAccounts: async () =>
      ok([
        {
          id: "cal-1",
          kind: "caldav",
          name: "Family",
          server_url: "https://cal.example.com/dav",
          username: "me@example.com",
        },
      ]),
    calendarCalendars: async () => ok([]),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
  };
  return {
    commands: new Proxy(known, {
      // A command the test does not model answers like a refused native call.
      // A bare null made the Mail and Calendar helpers read `null.status` in an
      // unhandled rejection after the tests had passed (T-541).
      get: (target, key) =>
        typeof key === "string"
          ? (target[key] ?? (async () => ({ status: "error", error: "unavailable" })))
          : undefined,
    }),
  };
});

const mailAccount = {
  id: "acc-1",
  display_name: "Work",
  email: "me@example.com",
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: "me@example.com",
  colour: "#3b6fd4",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
};

afterEach(() => {
  preferences.dispose();
  calendar.dispose();
  // Settings > Mail keeps the profile's Mail store (T-344); each test starts fresh.
  disposeAllMailStores();
  native.settings = {};
  native.writes = [];
});

const nav = () => page.getByRole("navigation", { name: "Settings" });
/** The page's title and its chosen tab (T-1207). */
async function shows(title: string, tab: string) {
  await expect.element(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  await expect.element(page.getByRole("radio", { name: tab, exact: true })).toBeChecked();
}

test("the Mailboxes page holds the accounts only, no rules and no Mail-page buttons", async () => {
  native.mailAccounts = async () => ok([mailAccount]);
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail");
  const screen = await render(SettingsLookStage);
  await shows("Accounts", "Mailboxes");
  await expect.element(screen.getByRole("heading", { name: "me@example.com" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Add account" })).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Back", exact: true }))
    .not.toBeInTheDocument();
  // Rules, notifications and the rest have pages of their own (T-917).
  await expect.element(screen.getByRole("heading", { name: "Rules" })).not.toBeInTheDocument();
  await expect
    .element(screen.getByRole("switch", { name: "New-mail notifications" }))
    .not.toBeInTheDocument();
});

test("Reading and sending holds the notification switch and writes it", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail-general");
  const screen = await render(SettingsLookStage);
  await shows("Mail", "Reading and sending");
  await expect
    .element(screen.getByRole("heading", { name: "Notifications", exact: true }))
    .toBeVisible();
  const toggle = screen.getByRole("switch", { name: "New-mail notifications" });
  await expect.element(toggle).toHaveAttribute("aria-checked", "true");
  await toggle.click();
  await expect.element(toggle).toHaveAttribute("aria-checked", "false");
  expect(native.writes).toEqual([["mail.notifications", "false"]]);
});

test("Rules, Contacts and Encryption each open their own part", async () => {
  native.mailAccounts = async () => ok([mailAccount]);
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail-rules");
  const screen = await render(SettingsLookStage);
  await shows("Mail", "Rules");
  await expect.element(screen.getByRole("button", { name: "Add rule" })).toBeVisible();
  // The page and its tab name it already; its own title rests (T-1203).
  await expect
    .element(screen.getByRole("heading", { level: 3, name: "Rules" }))
    .not.toBeInTheDocument();
  await expect
    .element(screen.getByRole("heading", { name: "me@example.com" }))
    .not.toBeInTheDocument();
  settings.select("mail-contacts");
  await shows("Mail", "Contacts");
  settings.select("mail-encryption");
  await shows("Mail", "Encryption");
});

test("a refused Mail (private window in front) says so and can retry", async () => {
  native.mailAccounts = async () => ({ status: "error", error: "private" });
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail");
  const screen = await render(SettingsLookStage);
  await expect.element(screen.getByRole("alert")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Try again" })).toBeVisible();
  await expect
    .element(screen.getByRole("heading", { name: "me@example.com" }))
    .not.toBeInTheDocument();
});

test("the Calendars page holds the accounts only", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("calendar");
  const screen = await render(SettingsLookStage);
  await shows("Accounts", "Calendars");
  await expect.element(screen.getByText("Family")).toBeVisible();
  await screen.getByRole("button", { name: "Add account" }).click();
  await expect.element(screen.getByRole("button", { name: "Add CalDAV account" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Close" })).not.toBeInTheDocument();
  await expect
    .element(screen.getByRole("switch", { name: "Calendar reminders" }))
    .not.toBeInTheDocument();
});

test("Time zones and hours keeps start and end of work side by side (T-1203)", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("calendar-time");
  const screen = await render(SettingsLookStage);
  await shows("Calendar", "Time zones and hours");
  await expect
    .element(screen.getByRole("button", { name: "Time zone", exact: true }))
    .toBeVisible();
  const rows = [...screen.container.querySelectorAll<HTMLElement>("[data-setting]")].map(
    (row) => row.dataset.setting,
  );
  expect(rows.indexOf("calendar.work_end")).toBe(rows.indexOf("calendar.work_start") + 1);
});

test("Reminders and invitations holds the reminder switch and invitation handling", async () => {
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("calendar-reminders");
  const screen = await render(SettingsLookStage);
  await shows("Calendar", "Reminders and invitations");
  const reminders = screen.getByRole("switch", { name: "Calendar reminders" });
  await expect.element(reminders).toHaveAttribute("aria-checked", "true");
  await reminders.click();
  await expect.element(reminders).toHaveAttribute("aria-checked", "false");
  expect(native.writes).toEqual([["calendar.reminders", "false"]]);
  await expect
    .element(screen.getByRole("heading", { name: "Invitations", exact: true }))
    .toBeVisible();
});

test("Mail and Calendar pages leave with their switches and fall back to Features", async () => {
  native.mailAccounts = async () => ok([mailAccount]);
  await page.viewport(1280, 860);
  await preferences.init();
  settings.select("mail");
  const screen = await render(SettingsLookStage);
  await expect.element(nav().getByRole("button", { name: "Mail", exact: true })).toBeVisible();
  await expect.element(nav().getByRole("button", { name: "Calendar", exact: true })).toBeVisible();

  emitNativeEvent("uiCommand", "preference.mail.enabled=false");
  await expect
    .element(nav().getByRole("button", { name: "Mail", exact: true }))
    .not.toBeInTheDocument();
  await expect.element(screen.getByRole("heading", { level: 1, name: "Features" })).toBeVisible();

  settings.select("calendar");
  emitNativeEvent("uiCommand", "preference.calendar.enabled=false");
  await expect
    .element(nav().getByRole("button", { name: "Calendar", exact: true }))
    .not.toBeInTheDocument();
  await expect.element(screen.getByRole("heading", { level: 1, name: "Features" })).toBeVisible();

  // Search no longer finds their rows either.
  await page.getByRole("searchbox", { name: "Search settings" }).fill("reminder");
  await expect.element(screen.getByText("Calendar reminders")).not.toBeInTheDocument();

  emitNativeEvent("uiCommand", "preference.mail.enabled=true");
  await expect.element(nav().getByRole("button", { name: "Mail", exact: true })).toBeVisible();
});
