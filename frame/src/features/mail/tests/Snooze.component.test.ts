import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import type { MailSnoozedV1, MailSnoozeItemV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  snooze: vi.fn(),
  snoozed: vi.fn(),
  unsnooze: vi.fn(),
  settingGet: vi.fn(),
  keymap: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSnooze: native.snooze,
    mailSnoozed: native.snoozed,
    mailUnsnooze: native.unsnooze,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

beforeEach(async () => {
  native.settingGet.mockResolvedValue(null);
  native.keymap.mockResolvedValue([]);
  await preferences.init();
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  disposeAllMailStores();
  preferences.dispose();
});

function start(snoozed: MailSnoozedV1[] = []) {
  const first = message(1, { subject: "Plan" });
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([first, message(2)]));
  native.message.mockResolvedValue(ok(body(first)));
  native.snoozed.mockResolvedValue(ok(snoozed));
  render(MailPage);
}

test("Tomorrow snoozes the open message until 8:00 and takes it off the list", async () => {
  start();
  native.snooze.mockResolvedValue(ok(1));
  await page.getByRole("button", { name: /Plan/u }).click();
  await page.getByRole("button", { name: "Snooze" }).click();
  await page.getByRole("menuitem", { name: /Tomorrow/u }).click();
  await vi.waitFor(() => expect(native.snooze).toHaveBeenCalledOnce());
  const [id, folder, items, until] = native.snooze.mock.calls[0]! as [
    string,
    string,
    MailSnoozeItemV1[],
    number,
  ];
  expect(id).toBe(account.id);
  expect(folder).toBe("INBOX");
  expect(items).toEqual([{ uid: 1, message_id: "<m1@x>" }]);
  const morning = new Date();
  morning.setDate(morning.getDate() + 1);
  morning.setHours(8, 0, 0, 0);
  expect(until * 1000).toBe(morning.getTime());
  await expect.element(page.getByRole("button", { name: /Plan/u })).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: /Subject 2/u })).toBeVisible();
});

test("a picked time less than a minute ahead is refused before anything moves", async () => {
  start();
  await page.getByRole("button", { name: /Plan/u }).click();
  await page.getByRole("button", { name: "Snooze" }).click();
  await page.getByRole("menuitem", { name: /Pick a date and time/u }).click();
  const dialog = page.getByRole("dialog", { name: "Snooze until" });
  await expect.element(dialog).toBeVisible();
  await expect.element(dialog.getByLabelText("Date and time")).toBeVisible();
  await dialog.getByLabelText("Date and time").fill("2001-01-01T08:00");
  await dialog.getByRole("button", { name: "Snooze" }).click();
  await expect
    .element(dialog.getByRole("alert"))
    .toHaveTextContent("Pick a time at least a minute from now.");
  expect(native.snooze).not.toHaveBeenCalled();
});

test("an open snoozed message says when it comes back and can come back now", async () => {
  const until = Math.floor(new Date(2030, 0, 2, 8, 0).getTime() / 1000);
  start([{ account: account.id, message_id: "m1@x", folder: "Snoozed", until }]);
  native.unsnooze.mockResolvedValue(ok(null));
  await page.getByRole("button", { name: /Plan/u }).click();
  await expect.element(page.getByText(/^Snoozed until .*2030/u)).toBeVisible();
  await page.getByRole("button", { name: "Back to Inbox now" }).click();
  await vi.waitFor(() => expect(native.unsnooze).toHaveBeenCalledWith(account.id, "m1@x"));
  await expect.element(page.getByText(/^Snoozed until/u)).not.toBeInTheDocument();
});
