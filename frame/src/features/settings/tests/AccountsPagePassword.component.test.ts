import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { calendarPasswordRequest } from "$domain/calendar";
import { passwordRequest } from "$domain/mail";
import type { CalendarAccountV1, MailAccountV1 } from "$shared/ipc/bindings";
import AccountsPage from "../components/sections/AccountsPage.svelte";
import * as settings from "../lib/settings-state.svelte";

// T-790: Sign in again on a password account in Settings > Accounts opens the
// page where its password is typed, with the request that focuses the field:
// a mailbox's in Settings > Mail, a CalDAV calendar's in Settings > Calendar.
const ok = <T>(data: T) => ({ status: "ok" as const, data });
const native = vi.hoisted(() => ({
  mail: [] as unknown[],
  calendars: [] as unknown[],
  refused: [] as string[],
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: async () => ok(native.mail),
    calendarAccounts: async () => ok(native.calendars),
    calendarSignInFailed: async () => ok(native.refused),
  } as never);
});

const mailbox: MailAccountV1 = {
  id: "m2",
  display_name: "Work mail",
  email: "me@company.example",
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: "me@company.example",
  colour: "#3b6fd4",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: true,
};
const caldav: CalendarAccountV1 = {
  id: "c2",
  kind: "caldav",
  name: "Team",
  server_url: "https://dav.example.test/",
  username: "me",
  oauth: null,
};

afterEach(() => {
  passwordRequest.take(mailbox.id);
  calendarPasswordRequest.take(caldav.id);
  settings.select("general");
  native.mail = [];
  native.calendars = [];
  native.refused = [];
});

const firstRow = () => document.querySelector<HTMLButtonElement>(".entry[data-kind] button")!;

test("a mailbox's Sign in again opens Settings > Mail with its password request", async () => {
  native.mail = [mailbox];
  settings.select("accounts");
  render(AccountsPage);
  await expect.element(page.getByText("me@company.example")).toBeVisible();
  firstRow().click();
  await page.getByRole("button", { name: "Sign in again to me@company.example" }).click();
  expect(passwordRequest.current()).toBe("m2");
  expect(settings.section()).toBe("mail");
});

test("a refused CalDAV calendar's Sign in again opens Settings > Calendar with its request", async () => {
  native.calendars = [caldav];
  native.refused = ["c2"];
  settings.select("accounts");
  render(AccountsPage);
  await expect.element(page.getByText("Team", { exact: true })).toBeVisible();
  firstRow().click();
  await page.getByRole("button", { name: "Sign in again to me" }).click();
  expect(calendarPasswordRequest.current()).toBe("c2");
  expect(settings.section()).toBe("calendar");
});

test("a valid password account's Sign in again stays locked and asks for nothing", async () => {
  native.mail = [{ ...mailbox, sign_in_failed: false }];
  settings.select("accounts");
  render(AccountsPage);
  await expect.element(page.getByText("me@company.example")).toBeVisible();
  firstRow().click();
  const button = page.getByRole("button", { name: "Sign in again to me@company.example" });
  await expect.element(button).toBeDisabled();
  (button.element() as HTMLButtonElement).click();
  expect(passwordRequest.current()).toBeNull();
  expect(settings.section()).toBe("accounts");
});
