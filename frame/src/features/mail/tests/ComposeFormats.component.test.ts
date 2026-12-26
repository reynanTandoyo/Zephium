import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import { remembered } from "$domain/remembered";
import MailPage from "../components/MailPage.svelte";
import { account, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  send: vi.fn(),
  saveDraft: vi.fn(),
  contacts: vi.fn(),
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
    mailSaveDraft: native.saveDraft,
    mailContacts: native.contacts,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

const FORMAT_KEY = "zephium.mail.compose-format.v1";

// Send goes out at once here; the undo window has its own tests (SendLater).
beforeEach(async () => {
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.undo_send"
      ? "0"
      : key === "ui.remembered"
        ? JSON.stringify({ [FORMAT_KEY]: "plain" })
        : null,
  );
  native.keymap.mockResolvedValue([]);
  // The page of the test before may have read the reset mock once more.
  remembered.dispose();
  await preferences.init();
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  disposeAllMailStores();
  remembered.dispose();
  preferences.dispose();
});

async function compose(signature = "") {
  native.accounts.mockResolvedValue(ok([{ ...account, signature }]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByLabelText("Subject", { exact: true }).fill("Hello");
}

const format = (name: string) => page.getByRole("radio", { name, exact: true });
const sent = () => native.send.mock.calls[0]![1] as { text: string; html: string | null };

test("without an earlier choice a new message starts with formatting (T-1221)", async () => {
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.undo_send" ? "0" : null,
  );
  remembered.dispose();
  await compose("Best, Me");
  await expect.element(format("Rich text")).toBeChecked();
  await expect.element(page.getByRole("button", { name: "Bold" })).toBeVisible();
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveTextContent("Best, Me");
  // Only a choice the person makes is kept.
  expect(remembered.get(FORMAT_KEY)).toBeNull();
});

test("plain text, once chosen, stays and sends no HTML part", async () => {
  await compose();
  await expect.element(format("Plain text")).toBeChecked();
  await page.getByRole("textbox", { name: "Message", exact: true }).fill("Just text");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  expect(sent()).toMatchObject({ text: "Just text", html: null });
});

test("rich text sends formatted HTML with math, and its Markdown as the text part", async () => {
  await compose("Best, Me");
  await format("Rich text").click();
  const body = page.getByRole("textbox", { name: "Message", exact: true });
  await expect.element(body).toBeVisible();
  // The plain text so far, the signature, comes over into the editor.
  await expect.element(body).toHaveTextContent("Best, Me");
  await body.click();
  await userEvent.keyboard("{Control>}{Home}{/Control}");
  await page.getByRole("button", { name: "Bold" }).click();
  await userEvent.keyboard("Hi");
  await page.getByRole("button", { name: "Bold" }).click();
  await userEvent.keyboard(" area $x^2${Enter}");
  await expect
    .element(page.getByRole("button", { name: "Bold" }))
    .not.toHaveAttribute("aria-pressed");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  const draft = sent();
  expect(draft.html).toContain("<strong>Hi</strong>");
  expect(draft.html).toContain("<math");
  expect(draft.html).toContain("Best, Me");
  expect(draft.html).not.toMatch(/<script|on\w+=/u);
  expect(draft.text).toBe("**Hi** area $x^2$\n\n-- \nBest, Me");
  // The choice is kept for the next message.
  expect(remembered.get(FORMAT_KEY)).toBe("rich");
});

test("a new message starts in the format remembered from an earlier run (T-936)", async () => {
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.undo_send"
      ? "0"
      : key === "ui.remembered"
        ? JSON.stringify({ [FORMAT_KEY]: "markdown" })
        : null,
  );
  // A new run: nothing of the earlier tests is held in memory.
  remembered.dispose();
  await compose();
  await expect.element(format("Markdown")).toBeChecked();
});

test("a link in the rich editor keeps only a web or mail address", async () => {
  await compose();
  await format("Rich text").click();
  const body = page.getByRole("textbox", { name: "Message", exact: true });
  await body.click();
  await page.getByRole("button", { name: "Link" }).click();
  await page.getByLabelText("Link address").fill("javascript:alert(1)");
  await page.getByRole("button", { name: "Apply" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/https:\/\/ or mailto:/u);
  await page.getByLabelText("Link address").fill("example.org/docs");
  await page.getByRole("button", { name: "Apply" }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  expect(sent().html).toContain('<a href="https://example.org/docs"');
  expect(sent().html).not.toContain("javascript:");
});

test("Markdown sends its rendering as HTML and shows a preview", async () => {
  await compose();
  await format("Markdown").click();
  const source = page.getByRole("textbox", { name: "Message", exact: true });
  await source.fill("# Plan\n\n**now** and <script>x</script>");
  await page.getByRole("button", { name: "Preview" }).click();
  const preview = page.getByRole("document", { name: "Preview" });
  await expect.element(preview).toBeVisible();
  expect(preview.element().querySelector("h1")?.textContent).toBe("Plan");
  expect(preview.element().querySelector("script")).toBeNull();
  await page.getByRole("button", { name: "Preview" }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  expect(sent().text).toBe("# Plan\n\n**now** and <script>x</script>");
  expect(sent().html).toContain("<h1>Plan</h1>");
  expect(sent().html).toContain("&lt;script&gt;");
});

test("switching from rich text back to plain keeps the words and drops the HTML part", async () => {
  await compose();
  await format("Rich text").click();
  const body = page.getByRole("textbox", { name: "Message", exact: true });
  await body.click();
  await userEvent.keyboard("Hello there");
  await format("Plain text").click();
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("Hello there");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  expect(sent()).toMatchObject({ text: "Hello there", html: null });
});

test("an HTML signature is its own block in rich text and follows the From account", async () => {
  const html = {
    ...account,
    signature: "<p><b>Ann</b> &amp; Co</p><script>alert(1)</script>",
    signature_format: "html" as const,
  };
  const other = { ...account, id: "acc-2", email: "two@example.com", signature: "Two" };
  native.accounts.mockResolvedValue(ok([html, other]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.contacts.mockResolvedValue(ok([]));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  render(MailPage);
  await page.getByRole("button", { name: /New message/u }).click();
  // Plain text carries the signature's text.
  await expect
    .element(page.getByRole("textbox", { name: "Message", exact: true }))
    .toHaveValue("\n-- \nAnn & Co\n");
  await format("Rich text").click();
  const body = page.getByRole("textbox", { name: "Message", exact: true });
  await vi.waitFor(() => expect(body.element().querySelector("[data-signature] b")).not.toBeNull());
  expect(body.element().querySelector("[data-signature] script")).toBeNull();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByLabelText("Subject", { exact: true }).fill("Hello");
  // Another From account brings its own signature.
  await page.getByRole("button", { name: "From" }).click();
  await page.getByRole("option", { name: /two@example\.com/u }).click();
  await vi.waitFor(() =>
    expect(body.element().querySelector("[data-signature]")?.textContent).toContain("Two"),
  );
  expect(body.element().querySelector("[data-signature] b")).toBeNull();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  const draft = sent();
  // The empty first line stays for the text written above the signature.
  expect(draft.text.trimStart()).toBe("-- \nTwo");
  expect(draft.html).toContain("Two");
  expect(draft.html).not.toContain("Ann");
});
