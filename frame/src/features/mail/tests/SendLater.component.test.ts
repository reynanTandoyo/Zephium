import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import type { MailDraftV1, MailScheduledV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import { account, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  send: vi.fn(),
  contacts: vi.fn(),
  schedule: vi.fn(),
  scheduled: vi.fn(),
  scheduledDraft: vi.fn(),
  reschedule: vi.fn(),
  cancel: vi.fn(),
  settingGet: vi.fn(),
  keymap: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailSend: native.send,
    mailContacts: native.contacts,
    mailScheduleSend: native.schedule,
    mailScheduled: native.scheduled,
    mailScheduledDraft: native.scheduledDraft,
    mailReschedule: native.reschedule,
    mailCancelScheduled: native.cancel,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

beforeEach(async () => {
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.undo_send" ? "5" : null,
  );
  native.keymap.mockResolvedValue([]);
  await preferences.init();
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  disposeAllMailStores();
  preferences.dispose();
});

const waiting: MailScheduledV1 = {
  id: "s1",
  account: account.id,
  send_at: Math.floor(new Date(2030, 0, 2, 8, 0).getTime() / 1000),
  subject: "Quarterly plan",
  to: [{ name: "Ann", email: "ann@example.org" }],
  attempts: 0,
  failure: null,
  stopped: false,
};

function start(scheduled: MailScheduledV1[] = []) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  native.scheduled.mockResolvedValue(ok(scheduled));
  render(MailPage);
}

async function write() {
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByLabelText("Subject", { exact: true }).fill("Hello");
}

test("Send waits the undo window: Undo keeps the message, Send now sends it", async () => {
  start();
  await write();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect.element(page.getByText(/Sending in [45] s/u)).toBeVisible();
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect.element(page.getByText(/Sending in/u)).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Hello");
  expect(native.send).not.toHaveBeenCalled();

  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByRole("button", { name: "Send now", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  await expect.element(page.getByText("Message sent.")).toBeVisible();
});

test("Send later stores the message for an hour from now, and nothing is sent", async () => {
  start();
  native.schedule.mockResolvedValue(ok("s9"));
  await write();
  const before = Date.now();
  await page.getByRole("button", { name: "Send later" }).click();
  await page.getByRole("menuitem", { name: /In one hour/u }).click();
  await vi.waitFor(() => expect(native.schedule).toHaveBeenCalledOnce());
  const [id, draft, at] = native.schedule.mock.calls[0]! as [string, MailDraftV1, number];
  expect(id).toBe(account.id);
  expect(draft.subject).toBe("Hello");
  expect(at * 1000).toBeGreaterThanOrEqual(before + 59 * 60 * 1000);
  expect(at * 1000).toBeLessThanOrEqual(Date.now() + 61 * 60 * 1000);
  await expect.element(page.getByText(/^Scheduled for /u)).toBeVisible();
  expect(native.send).not.toHaveBeenCalled();
});

test("a picked time in the past is refused before anything is stored", async () => {
  start();
  await write();
  await page.getByRole("button", { name: "Send later" }).click();
  await page.getByRole("menuitem", { name: /Pick a date and time/u }).click();
  // Own fields, not the WebView's datetime-local (T-738); a year-first date
  // is read in every date format.
  await page.getByLabelText("Send on", { exact: true }).fill("2001-01-01");
  await page.getByLabelText("Send at time", { exact: true }).fill("08:00");
  await page.getByRole("button", { name: "Schedule", exact: true }).click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("That time has already passed. Pick a later one.");
  expect(native.schedule).not.toHaveBeenCalled();
});

test("Scheduled lists waiting messages; one is cancelled after a yes, one opens for editing", async () => {
  start([
    waiting,
    { ...waiting, id: "s2", subject: "Second", attempts: 5, failure: "offline", stopped: true },
  ]);
  const entry = page.getByRole("navigation", { name: "Folders" }).getByRole("button", {
    name: /^Scheduled/u,
  });
  await entry.click();
  await expect.element(entry).toHaveAttribute("aria-current", "page");
  const list = page.getByRole("region", { name: "Scheduled" });
  await expect.element(list.getByText("Quarterly plan")).toBeVisible();
  await expect.element(list.getByText(/Could not be sent/u)).toBeVisible();

  native.cancel.mockResolvedValue(ok(null));
  const second = list.getByRole("listitem", { name: "Second" });
  await second.getByRole("button", { name: "Cancel", exact: true }).click();
  expect(native.cancel).not.toHaveBeenCalled();
  await second.getByRole("button", { name: "Cancel message" }).click();
  await vi.waitFor(() => expect(native.cancel).toHaveBeenCalledWith("s2"));
  await expect.element(list.getByText("Second")).not.toBeInTheDocument();

  native.scheduledDraft.mockResolvedValue(
    ok({
      to: waiting.to,
      cc: [],
      bcc: [],
      subject: "Quarterly plan",
      text: "Numbers attached.",
      html: null,
      attachments: [],
      in_reply_to: null,
      references: [],
    } satisfies MailDraftV1),
  );
  await list
    .getByRole("listitem", { name: "Quarterly plan" })
    .getByRole("button", { name: "Edit" })
    .click();
  // Taken off the schedule first, so it cannot go out while it is changed.
  await vi.waitFor(() => expect(native.cancel).toHaveBeenLastCalledWith("s1"));
  await expect
    .element(page.getByLabelText("Subject", { exact: true }))
    .toHaveValue("Quarterly plan");
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("Numbers attached.");
});
