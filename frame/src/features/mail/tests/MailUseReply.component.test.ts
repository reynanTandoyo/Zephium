import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { composeRequest, disposeAllMailStores } from "$domain/mail";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";

// A reply an AI app wrote waits as draft text. Mail opens it as a reply draft on the
// open message, with the text on top, and sends nothing.
const native = vi.hoisted(() => ({ send: vi.fn(), move: vi.fn(), del: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { account, body, folders, message, ok, pageOf } = await import("./fixtures");
  const first = message(1, { subject: "Quarterly numbers" });
  return mockBindings({
    mailAccounts: async () => ok([account]),
    mailFolders: async () => ok(folders),
    mailMessages: async () => pageOf([first]),
    mailMessage: async () => ok(body(first)),
    mailSend: native.send,
    mailMove: native.move,
    mailDelete: native.del,
    mailWatch: async () => ok(null),
    mailWatchFolder: async () => ok(null),
    mailContacts: async () => ok([]),
    mailRules: async () => ok([]),
  } as never);
});

const WORDS = "Hello Ann, thanks for the numbers.";

afterEach(async () => {
  disposeAllMailStores();
  composeRequest.take();
  vi.clearAllMocks();
  await applyLanguage("en");
});

const row = () => page.getByRole("button", { name: /Quarterly numbers/u });
const field = () => page.getByRole("textbox", { name: "Message", exact: true });

test("Mail opens the waiting reply as a draft with its text on top, and sends nothing", async () => {
  composeRequest.set({ text: WORDS });
  render(MailPage);
  await row().click();
  await expect.element(field()).toBeVisible();
  const area = field().element() as HTMLTextAreaElement;
  await vi.waitFor(() => expect(area.value.startsWith(WORDS)).toBe(true));
  expect(composeRequest.pending()).toBeNull();
  expect(native.send).not.toHaveBeenCalled();
  expect(native.move).not.toHaveBeenCalled();
  expect(native.del).not.toHaveBeenCalled();
});

test("the reply waits while no message is open, and no draft opens", async () => {
  composeRequest.set({ text: WORDS });
  render(MailPage);
  await expect.element(row()).toBeVisible();
  expect(composeRequest.pending()).toBe(WORDS);
  await expect.element(field()).not.toBeInTheDocument();
  expect(native.send).not.toHaveBeenCalled();
});

test("with no waiting reply, opening a message leaves compose empty", async () => {
  render(MailPage);
  await row().click();
  await expect
    .poll(() => document.querySelector(".detail")?.textContent ?? "")
    .toContain("Quarterly numbers");
  await expect.element(field()).not.toBeInTheDocument();
  expect(native.send).not.toHaveBeenCalled();
});

test("the draft opens without moving the message list", async () => {
  render(MailPage);
  await row().click();
  await expect
    .poll(() => document.querySelector(".detail")?.textContent ?? "")
    .toContain("Quarterly numbers");
  const list = document.querySelector(".listcol");
  const before = list?.getBoundingClientRect();
  composeRequest.set({ text: WORDS });
  await expect.element(field()).toBeVisible();
  const after = list?.getBoundingClientRect();
  expect(after?.x).toBe(before?.x);
  expect(after?.width).toBe(before?.width);
  expect(after?.height).toBe(before?.height);
});
