import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { preferences } from "$domain/preferences";
import type { MailWindowComposeV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import MailWindow from "../components/MailWindow.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  send: vi.fn(),
  saveDraft: vi.fn(),
  deleteDraft: vi.fn(),
  contacts: vi.fn(),
  popOut: vi.fn(),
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
    mailSetFlags: native.setFlags,
    mailSend: native.send,
    mailSaveDraft: native.saveDraft,
    mailDeleteDraft: native.deleteDraft,
    mailContacts: native.contacts,
    mailPopOut: native.popOut,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

beforeEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  preferences.dispose();
  const all: Record<string, string> = { "mail.undo_send": "0" };
  native.settingGet.mockImplementation(async (key: string) => all[key] ?? null);
  native.keymap.mockResolvedValue([]);
  await preferences.init();
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
  native.saveDraft.mockResolvedValue(ok(7));
  native.deleteDraft.mockResolvedValue(ok(null));
  native.setFlags.mockResolvedValue(ok(null));
});

afterEach(() => {
  cleanup();
  preferences.dispose();
});

const handed: MailWindowComposeV1 = {
  account: account.id,
  to: "ann@example.org",
  cc: "",
  bcc: "",
  subject: "Moved",
  text: "Typed in the main window",
  format: "plain",
  html: "",
  in_reply_to: null,
  references: [],
  draft_id: null,
};

test("a handed-over message keeps its text, and sending it closes the window", async () => {
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  const onclose = vi.fn();
  await render(MailWindow, { request: { kind: "compose", compose: handed }, onclose });
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Moved");
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("Typed in the main window");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledTimes(1));
  expect(native.send.mock.calls[0]![0]).toBe(account.id);
  expect(native.send.mock.calls[0]![1]).toMatchObject({
    subject: "Moved",
    text: "Typed in the main window",
  });
  await vi.waitFor(() => expect(onclose).toHaveBeenCalled(), { timeout: 3000 });
});

test("closing an unsent message in the window asks first, and discarding closes it", async () => {
  const onclose = vi.fn();
  await render(MailWindow, { request: { kind: "compose", compose: handed }, onclose });
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Moved");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await expect.element(page.getByText("Discard this message?")).toBeVisible();
  expect(onclose).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Discard", exact: true }).click();
  await vi.waitFor(() => expect(onclose).toHaveBeenCalled());
});

test("a handed-over message is read in the window", async () => {
  const header = message(3, { subject: "Read me here" });
  native.message.mockResolvedValue(ok(body(header, { text: "Body in the window" })));
  await render(MailWindow, {
    request: { kind: "message", account: account.id, folder: "INBOX", message: header },
    onclose: vi.fn(),
  });
  await expect.element(page.getByRole("heading", { name: "Read me here" })).toBeVisible();
  await expect.element(page.getByText("Body in the window")).toBeVisible();
  expect(native.message).toHaveBeenCalledWith(account.id, "INBOX", 3);
});

test("pop out hands the message over and the main window lets it go", async () => {
  native.popOut.mockResolvedValue(true);
  await render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Elsewhere");
  await page.getByRole("button", { name: "Open in a new window" }).click();
  await vi.waitFor(() => expect(native.popOut).toHaveBeenCalledTimes(1));
  expect(native.popOut.mock.calls[0]![0]).toMatchObject({
    kind: "compose",
    compose: { account: account.id, subject: "Elsewhere" },
  });
  await expect.element(page.getByLabelText("Subject", { exact: true })).not.toBeInTheDocument();
  expect(native.saveDraft).not.toHaveBeenCalled();
});

test("a window that cannot open leaves the message where it is", async () => {
  native.popOut.mockResolvedValue(false);
  await render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Stays");
  await page.getByRole("button", { name: "Open in a new window" }).click();
  await expect.element(page.getByText("The window could not be opened.")).toBeVisible();
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Stays");
});

test("a window still being made is not asked for twice, and one that fails can be tried again (T-754)", async () => {
  let answer: (opened: boolean) => void = () => {};
  native.popOut.mockImplementationOnce(
    () => new Promise<boolean>((resolve) => (answer = resolve)),
  );
  await render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Again");
  const popOut = page.getByRole("button", { name: "Open in a new window" });
  await popOut.click();
  await popOut.click();
  expect(native.popOut).toHaveBeenCalledTimes(1);
  answer(false);
  await expect.element(page.getByText("The window could not be opened.")).toBeVisible();
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Again");

  native.popOut.mockResolvedValueOnce(true);
  await popOut.click();
  await vi.waitFor(() => expect(native.popOut).toHaveBeenCalledTimes(2));
  await expect.element(page.getByLabelText("Subject", { exact: true })).not.toBeInTheDocument();
});

test("an open message can be popped out too", async () => {
  native.popOut.mockResolvedValue(true);
  const header = message(1);
  native.message.mockResolvedValue(ok(body(header)));
  await render(MailPage);
  await page.getByText("Subject 1").first().click();
  await expect.element(page.getByText("Plain body")).toBeVisible();
  await page.getByRole("button", { name: "Open in a new window" }).click();
  await vi.waitFor(() => expect(native.popOut).toHaveBeenCalledTimes(1));
  expect(native.popOut.mock.calls[0]![0]).toMatchObject({
    kind: "message",
    account: account.id,
    folder: "INBOX",
    message: { uid: 1 },
  });
});
