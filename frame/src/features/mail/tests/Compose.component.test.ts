import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { mailtoInbox } from "$domain/mail";
import { preferences } from "$domain/preferences";
import { remembered } from "$domain/remembered";
import MailPage from "../components/MailPage.svelte";
import { account, body, failed, folders, message, ok, pageOf } from "./fixtures";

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
  attachDropped: vi.fn(),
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
    mailAttachDropped: native.attachDropped,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

/** Settings these tests read: Send goes out at once unless a test asks for the undo window. */
async function settings(values: Record<string, string> = {}) {
  preferences.dispose();
  const all: Record<string, string> = {
    "mail.undo_send": "0",
    // These tests read the plain text field; the formats have their own tests.
    "ui.remembered": JSON.stringify({ "zephium.mail.compose-format.v1": "plain" }),
    ...values,
  };
  native.settingGet.mockImplementation(async (key: string) => all[key] ?? null);
  native.keymap.mockResolvedValue([]);
  // The page of the test before may have read the reset mock once more.
  remembered.dispose();
  await preferences.init();
}

beforeEach(() => settings());

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  mailtoInbox.take();
  remembered.dispose();
  preferences.dispose();
});

async function defaultAccount(id: string) {
  await settings({ "mail.default_account": id });
}

function start(signature = "") {
  native.accounts.mockResolvedValue(ok([{ ...account, signature }]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
}

test("a new message is sent with the typed recipients; success shows only after the answer", async () => {
  start("Best, Me");
  let release!: (value: unknown) => void;
  native.send.mockReturnValue(new Promise((resolve) => (release = resolve)));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("\n-- \nBest, Me\n");
  await page.getByLabelText("To", { exact: true }).fill("Ann <ann@example.org>, bob@example.org");
  await page.getByLabelText("Subject", { exact: true }).fill("Hello");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  expect(native.send.mock.calls[0]![0]).toBe("acc-1");
  expect(native.send.mock.calls[0]![1]).toMatchObject({
    to: [
      { name: "Ann", email: "ann@example.org" },
      { name: null, email: "bob@example.org" },
    ],
    subject: "Hello",
    html: null,
  });
  await expect.element(page.getByRole("button", { name: "Sending…" })).toBeVisible();
  expect(document.body.textContent).not.toContain("Message sent.");
  release(ok({ sent: true, saved_copy: true }));
  await expect.element(page.getByText("Message sent.")).toBeVisible();
});

test("a failed send says why and keeps the text for another try", async () => {
  start();
  native.send.mockResolvedValue(failed("auth_failed"));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByRole("textbox", { name: "Message", exact: true }).fill("keep me");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect
    .element(page.getByText(/The message was not sent: The server did not accept/u))
    .toBeVisible();
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("keep me");
});

test("a missing recipient or a bad address is refused before any request", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect.element(page.getByText("Add at least one recipient.")).toBeVisible();
  await page.getByLabelText("To", { exact: true }).fill("not-an-address");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect.element(page.getByText("Not a valid address: not-an-address")).toBeVisible();
  expect(native.send).not.toHaveBeenCalled();
});

test("Enter in the To or Subject field does not send; Ctrl+Enter does", async () => {
  start();
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  const to = page.getByLabelText("To", { exact: true });
  await to.fill("ann@example.org");
  await userEvent.keyboard("{Enter}");
  const subject = page.getByLabelText("Subject", { exact: true });
  await subject.fill("Hello");
  await userEvent.keyboard("{Enter}");
  expect(native.send).not.toHaveBeenCalled();
  await expect.element(page.getByRole("button", { name: "Send", exact: true })).toBeVisible();
  await userEvent.keyboard("{Control>}{Enter}{/Control}");
  await expect.poll(() => native.send.mock.calls.length).toBe(1);
});

test("save draft stores it through the draft command", async () => {
  start();
  native.saveDraft.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Later");
  await page.getByRole("button", { name: "Save draft" }).click();
  expect(native.saveDraft).toHaveBeenCalledWith(
    "acc-1",
    expect.objectContaining({ subject: "Later" }),
    null,
  );
  await expect.element(page.getByText("Draft saved in your Drafts folder.")).toBeVisible();
});

test("a reply quotes the original and threads it", async () => {
  start();
  const header = message(1, { subject: "Plan", message_id: "<m1@x>" });
  native.messages.mockResolvedValue(pageOf([header]));
  native.message.mockResolvedValue(ok(body(header, { text: "Original line" })));
  native.setFlags.mockResolvedValue(ok(null));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  render(MailPage);
  await page.getByRole("button", { name: /Plan/u }).click();
  await page.getByRole("button", { name: "Reply", exact: true }).click();
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Re: Plan");
  await expect
    .element(page.getByLabelText("To", { exact: true }))
    .toHaveValue("Ann Example <ann@example.org>");
  const text = page.getByRole("textbox", { name: "Message", exact: true });
  await vi.waitFor(() => {
    expect((text.element() as HTMLTextAreaElement).value).toContain("> Original line");
  });
  await page.getByRole("button", { name: "Send", exact: true }).click();
  expect(native.send.mock.calls[0]![1]).toMatchObject({
    in_reply_to: "<m1@x>",
    references: ["<m1@x>"],
  });
});

test("Back while writing stores the text in Drafts instead of losing it (T-705)", async () => {
  start();
  native.saveDraft.mockResolvedValue(ok("d1@example.com"));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Half written");
  await page.getByRole("button", { name: "Back" }).click();
  await vi.waitFor(() => expect(native.saveDraft).toHaveBeenCalledTimes(1));
  expect(native.saveDraft.mock.calls[0]![1]).toMatchObject({ subject: "Half written" });
  await expect
    .element(page.getByRole("button", { name: "Send", exact: true }))
    .not.toBeInTheDocument();
});

test("discarding a message that was stored removes its copy from Drafts", async () => {
  start();
  native.saveDraft.mockResolvedValue(ok("d1@example.com"));
  native.deleteDraft.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Not needed");
  await page.getByRole("button", { name: "Save draft" }).click();
  await expect.element(page.getByText("Draft saved in your Drafts folder.")).toBeVisible();
  await page.getByLabelText("Subject", { exact: true }).fill("Not needed at all");
  await page.getByRole("button", { name: "Close" }).click();
  await page.getByRole("button", { name: "Discard" }).click();
  await vi.waitFor(() =>
    expect(native.deleteDraft).toHaveBeenCalledExactlyOnceWith("acc-1", "d1@example.com"),
  );
  expect(native.saveDraft).toHaveBeenCalledTimes(1);
});

test("closing a message that has text asks before discarding it", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByRole("textbox", { name: "Message", exact: true }).fill("draft text");
  await page.getByRole("button", { name: "Close" }).click();
  await expect.element(page.getByText("Discard this message?")).toBeVisible();
  await page.getByRole("button", { name: "Keep editing" }).click();
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("draft text");
});

const link = {
  to: ["ann@example.org"],
  cc: [],
  bcc: [],
  subject: "From a page",
  body: "",
};

test("a clicked mailto link waits while a message with text is open and never replaces it", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("My own words");
  mailtoInbox.receive(link);
  await expect.element(page.getByRole("alertdialog")).toBeVisible();
  await expect
    .element(page.getByText("A link wants to start a new message", { exact: false }))
    .toBeVisible();
  // The message being written is untouched while the question is open.
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("My own words");
  await page.getByRole("button", { name: "Keep writing" }).click();
  await expect.element(page.getByRole("alertdialog")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("My own words");
  expect(native.saveDraft).not.toHaveBeenCalled();
});

test("the waiting link opens after the open message was saved as a draft", async () => {
  start();
  native.saveDraft.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("My own words");
  mailtoInbox.receive(link);
  await page.getByRole("button", { name: "Save draft and open link" }).click();
  await vi.waitFor(() => expect(native.saveDraft).toHaveBeenCalledTimes(1));
  expect(native.saveDraft.mock.calls[0]![1]).toMatchObject({ subject: "My own words" });
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("From a page");
  await expect.element(page.getByRole("alertdialog")).not.toBeInTheDocument();
});

test("a link that arrives while the draft cannot be saved leaves the message where it is", async () => {
  start();
  native.saveDraft.mockResolvedValue(failed("offline"));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("My own words");
  mailtoInbox.receive(link);
  await page.getByRole("button", { name: "Save draft and open link" }).click();
  await vi.waitFor(() => expect(native.saveDraft).toHaveBeenCalledTimes(1));
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("My own words");
  await expect.element(page.getByRole("alertdialog")).toBeVisible();
});

function escapeKey(target: Element, composing: boolean) {
  const event = new KeyboardEvent("keydown", {
    key: "Escape",
    isComposing: composing,
    bubbles: true,
    cancelable: true,
  });
  target.dispatchEvent(event);
}

test("Escape while an input method composes keeps the message open; a plain Escape closes it", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  const subject = page.getByLabelText("Subject", { exact: true });
  const element = subject.element();
  escapeKey(element, true);
  await expect.element(subject).toBeVisible();
  escapeKey(element, false);
  await expect
    .element(page.getByRole("button", { name: "Send", exact: true }))
    .not.toBeInTheDocument();
});

const home = { ...account, id: "acc-2", display_name: "Home", email: "home@example.org" };

function startTwo() {
  native.accounts.mockResolvedValue(ok([account, home]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
}

test("a new message starts from the default account when no single account is open", async () => {
  await defaultAccount("acc-2");
  startTwo();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await expect
    .element(page.getByRole("button", { name: "From" }))
    .toHaveTextContent("Home <home@example.org>");
});

test("a default account that no longer exists falls back to the first account", async () => {
  await defaultAccount("removed-account");
  startTwo();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await expect
    .element(page.getByRole("button", { name: "From" }))
    .toHaveTextContent("Work <me@example.com>");
});

test("Cc and Bcc are two separate buttons that each open and focus their own row (T-697)", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  expect(document.querySelectorAll(".compose input").length).toBeGreaterThan(0);
  await expect.element(page.getByLabelText("Cc", { exact: true })).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Add Bcc" }).click();
  const bcc = page.getByLabelText("Bcc", { exact: true });
  await expect.element(bcc).toBeVisible();
  await vi.waitFor(() => expect(document.activeElement).toBe(bcc.element()));
  await expect.element(page.getByLabelText("Cc", { exact: true })).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Add Bcc" })).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Add Cc" }).click();
  const cc = page.getByLabelText("Cc", { exact: true });
  await vi.waitFor(() => expect(document.activeElement).toBe(cc.element()));
});

test("a pasted screenshot becomes a named attachment above the text; pasted text stays text (T-704)", async () => {
  start();
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  const box = page.getByRole("textbox", { name: "Message", exact: true });
  await expect.element(box).toBeVisible();
  const editor = box.element() as HTMLTextAreaElement;

  const shot = new DataTransfer();
  shot.items.add(new File([new Uint8Array([137, 80, 78, 71])], "image.png", { type: "image/png" }));
  editor.dispatchEvent(
    new ClipboardEvent("paste", { clipboardData: shot, bubbles: true, cancelable: true }),
  );
  const list = page.getByRole("list", { name: "Attachments" });
  await expect.element(list).toHaveTextContent(/Pasted image\.png/u);
  // The list sits above the message text.
  const above = list.element().compareDocumentPosition(editor) & Node.DOCUMENT_POSITION_FOLLOWING;
  expect(above).toBeTruthy();

  const text = new DataTransfer();
  text.setData("text/plain", "hello");
  text.items.add(new File(["x"], "image.png", { type: "image/png" }));
  const event = new ClipboardEvent("paste", {
    clipboardData: text,
    bubbles: true,
    cancelable: true,
  });
  editor.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
  await expect.element(list.getByRole("listitem")).toHaveLength(1);
});

test("files dropped on the message are read through Rust and attached; a drop elsewhere is ignored (T-704)", async () => {
  start();
  native.attachDropped.mockResolvedValue(
    ok({ filename: "report.pdf", content_type: "application/pdf", data_base64: "JVBERg==" }),
  );
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  const pane = page.getByRole("textbox", { name: "Message", exact: true });
  await expect.element(pane).toBeVisible();
  const compose = (pane.element() as HTMLElement).closest(".compose")!.getBoundingClientRect();

  const drop = (x: number, y: number) =>
    window.dispatchEvent(
      new CustomEvent("zephium:work-paths-dropped", {
        detail: { paths: [String.raw`C:\Users\me\report.pdf`], x, y },
      }),
    );
  drop(compose.left - 50, compose.top - 50);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(native.attachDropped).not.toHaveBeenCalled();

  drop(compose.left + 20, compose.top + 60);
  await expect
    .element(page.getByRole("list", { name: "Attachments" }))
    .toHaveTextContent(/report\.pdf/u);
  expect(native.attachDropped).toHaveBeenCalledExactlyOnceWith(String.raw`C:\Users\me\report.pdf`);
});

test("a dropped file Rust refuses as too large says so and attaches nothing (T-704)", async () => {
  start();
  native.attachDropped.mockResolvedValue(failed("too_large"));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  const pane = page.getByRole("textbox", { name: "Message", exact: true });
  await expect.element(pane).toBeVisible();
  const compose = (pane.element() as HTMLElement).closest(".compose")!.getBoundingClientRect();
  window.dispatchEvent(
    new CustomEvent("zephium:work-paths-dropped", {
      detail: { paths: ["C:/big.iso"], x: compose.left + 20, y: compose.top + 60 },
    }),
  );
  await expect.element(page.getByRole("alert")).toBeVisible();
  await expect.element(page.getByRole("list", { name: "Attachments" })).not.toBeInTheDocument();
});
