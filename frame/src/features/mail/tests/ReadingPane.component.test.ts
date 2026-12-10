import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { preferences } from "$domain/preferences";
import MailPage from "../components/MailPage.svelte";
import { account, body, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  openUrl: vi.fn(),
  attachment: vi.fn(),
  images: vi.fn(),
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
    browserOpenUrl: native.openUrl,
    mailAttachment: native.attachment,
    mailFetchRemoteImages: native.images,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  preferences.dispose();
});

async function imagePolicy(value: string) {
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.remote_images" ? value : null,
  );
  native.keymap.mockResolvedValue([]);
  await preferences.init();
}

async function openWith(content: Parameters<typeof body>[1]) {
  const header = message(1);
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([header]));
  native.message.mockResolvedValue(ok(body(header, content)));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
}

const frame = () => document.querySelector<HTMLDivElement>(".html");
const frameDoc = () => frame()?.shadowRoot?.innerHTML ?? "";

test("plain text is drawn as text, never as markup", async () => {
  await openWith({ text: "<script>alert(1)</script> <b>not bold</b>" });
  await expect.element(page.getByText("<b>not bold</b>", { exact: false })).toBeVisible();
  expect(document.querySelector(".html")).toBeNull();
  expect(document.querySelector("article script, article b")).toBeNull();
});

test("html mail is sanitised into a sandboxed frame with no script and a no-network policy", async () => {
  await openWith({
    html: '<p onclick="x()">Hi</p><script>alert(1)</script><a href="javascript:alert(1)">bad</a>',
  });
  await vi.waitFor(() => expect(frameDoc()).toContain("<p>Hi</p>"));
  const doc = frameDoc();
  expect(doc).not.toMatch(/<script|onclick|javascript:|<base/iu);
});

const PIXEL = "data:image/png;base64,iVBORw0KGgo=";

test("remote images stay blocked until Load images, which fetches them through the backend as data urls", async () => {
  native.images.mockResolvedValue(ok([{ url: "https://tracker.example/p.gif", data_url: PIXEL }]));
  await openWith({ html: '<p>Hi</p><img src="https://tracker.example/p.gif" alt="t">' });
  await expect.element(page.getByText("Remote images are blocked.")).toBeVisible();
  await vi.waitFor(() => expect(frame()?.shadowRoot).not.toBeNull());
  expect(frameDoc()).not.toContain("tracker.example");
  expect(native.images).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Load images" }).click();
  expect(native.images).toHaveBeenCalledExactlyOnceWith("acc-1", "INBOX", 1, [
    "https://tracker.example/p.gif",
  ]);
  await vi.waitFor(() => expect(frameDoc()).toContain(`src="${PIXEL}"`));
  // The frame itself still reaches nothing: the address is gone.
  const doc = frameDoc();
  expect(doc).not.toMatch(/https:|tracker\.example/u);
  await expect.element(page.getByText("Remote images are blocked.")).not.toBeInTheDocument();
});

test("images the backend left out are reported, and http images offer no load", async () => {
  native.images.mockResolvedValue(ok([{ url: "https://a.example/a.png", data_url: PIXEL }]));
  await openWith({
    html: '<img src="https://a.example/a.png"><img src="https://b.example/b.png"><img src="http://c.example/c.png">',
  });
  await page.getByRole("button", { name: "Load images" }).click();
  await expect.element(page.getByText(/Some images were left out/u)).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Load images" })).not.toBeInTheDocument();
  expect(frameDoc()).toContain(PIXEL);
  expect(frameDoc()).not.toMatch(/b\.example|c\.example/u);
});

test("with Always, the backend fetch runs on opening and no button is needed", async () => {
  await imagePolicy("always");
  native.images.mockResolvedValue(ok([{ url: "https://a.example/a.png", data_url: PIXEL }]));
  await openWith({ html: '<img src="https://a.example/a.png">' });
  await vi.waitFor(() => expect(frameDoc()).toContain(PIXEL));
  expect(native.images).toHaveBeenCalledExactlyOnceWith("acc-1", "INBOX", 1, [
    "https://a.example/a.png",
  ]);
});

test("with Always, a refused fetch (private window) is not retried in a loop and keeps the manual button", async () => {
  await imagePolicy("always");
  native.images.mockResolvedValue(failed("private"));
  await openWith({ html: '<img src="https://a.example/a.png">' });
  await expect.element(page.getByText(/Images could not be loaded/u)).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Load images" })).toBeVisible();
  expect(native.images).toHaveBeenCalledOnce();
});

test("with Never, images are never fetched and there is no Load images button", async () => {
  await imagePolicy("never");
  await openWith({ html: '<img src="https://a.example/a.png">' });
  await expect.element(page.getByText("Remote images are blocked.")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Load images" })).not.toBeInTheDocument();
  await vi.waitFor(() => expect(frame()?.shadowRoot).not.toBeNull());
  expect(frameDoc()).not.toContain("a.example");
  expect(native.images).not.toHaveBeenCalled();
});

test("a message with only http images has nothing to load", async () => {
  await openWith({ html: '<img src="http://c.example/c.png">' });
  await expect.element(page.getByText("Remote images are blocked.")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Load images" })).not.toBeInTheDocument();
  expect(native.images).not.toHaveBeenCalled();
});

test("a failed image fetch says why and can be retried", async () => {
  native.images.mockResolvedValueOnce(failed("offline"));
  native.images.mockResolvedValueOnce(ok([{ url: "https://a.example/a.png", data_url: PIXEL }]));
  await openWith({ html: '<img src="https://a.example/a.png">' });
  await page.getByRole("button", { name: "Load images" }).click();
  await expect.element(page.getByText(/Images could not be loaded/u)).toBeVisible();
  expect(frameDoc()).not.toContain(PIXEL);
  await page.getByRole("button", { name: "Load images" }).click();
  await vi.waitFor(() => expect(frameDoc()).toContain(PIXEL));
});

test("cid images come from the message's own attachments as data urls", async () => {
  await openWith({
    html: '<img src="cid:logo@x">',
    inline_images: [
      { content_id: "<logo@x>", content_type: "image/png", data_base64: "iVBORw0KGgo=" },
    ],
  });
  await vi.waitFor(() => expect(frame()?.shadowRoot).not.toBeNull());
  expect(frameDoc()).toContain('src="data:image/png;base64,iVBORw0KGgo="');
});

test("a link in plain text opens its real target as a tab on click", async () => {
  await openWith({ text: "see https://example.com/a?b=1 now" });
  await page.getByRole("button", { name: "https://example.com/a?b=1" }).click();
  expect(native.openUrl).toHaveBeenCalledExactlyOnceWith("https://example.com/a?b=1", true);
});

test("a link or button inside html mail opens its real target on click (DEC-067)", async () => {
  await openWith({
    html: '<p>Hello</p><a href="https://claude.ai/magic?t=1" style="padding:8px">Sign in</a>',
  });
  await vi.waitFor(() => expect(frameDoc()).toContain("Sign in"));
  const anchor = frame()!.shadowRoot!.querySelector<HTMLElement>("a[data-zephium-link]")!;
  expect(anchor.getAttribute("href")).toBeNull();
  expect(anchor.tabIndex).toBe(0);
  anchor.click();
  expect(native.openUrl).toHaveBeenCalledExactlyOnceWith("https://claude.ai/magic?t=1", true);
  // Enter on the focused link does the same.
  anchor.focus();
  anchor.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Enter", bubbles: true, composed: true }),
  );
  expect(native.openUrl).toHaveBeenCalledTimes(2);
});

test("a link whose text names another site asks first and shows the real target", async () => {
  await openWith({ html: '<a href="https://evil.example/login">paypal.com</a>' });
  await vi.waitFor(() => expect(frameDoc()).toContain("paypal.com"));
  frame()!.shadowRoot!.querySelector<HTMLElement>("a[data-zephium-link]")!.click();
  await expect.element(page.getByText(/different address/u)).toBeVisible();
  await expect.element(page.getByText("https://evil.example/login").first()).toBeVisible();
  expect(native.openUrl).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Open in new tab" }).click();
  expect(native.openUrl).toHaveBeenCalledExactlyOnceWith("https://evil.example/login", true);
});

test("a click on plain mail text or a link without a safe target opens nothing", async () => {
  await openWith({ html: '<p>Body text</p><a href="javascript:alert(1)">bad</a>' });
  await vi.waitFor(() => expect(frameDoc()).toContain("Body text"));
  frame()!.shadowRoot!.querySelector<HTMLElement>("p")!.click();
  frame()!.shadowRoot!.querySelector<HTMLElement>("a")!.click();
  expect(native.openUrl).not.toHaveBeenCalled();
  expect(document.body.textContent).not.toContain("This link goes to");
});

test("links in html mail are listed with their real address, and dangerous ones are not", async () => {
  await openWith({
    html:
      '<a href="https://real.example/x" title="https://trusted.example">pay</a>' +
      '<a href="javascript:alert(1)">bad</a>',
  });
  await page.getByText(/Links in this message/u).click();
  await expect.element(page.getByRole("button", { name: "https://real.example/x" })).toBeVisible();
  expect(document.body.textContent).not.toContain("trusted.example");
  expect(document.body.textContent).not.toContain("javascript:");
  await page.getByRole("button", { name: "https://real.example/x" }).click();
  await page.getByRole("button", { name: "Open in new tab" }).click();
  expect(native.openUrl).toHaveBeenCalledWith("https://real.example/x", true);
});

test("attachments are listed with their size and saved through the native dialog", async () => {
  native.attachment.mockResolvedValue(ok("saved"));
  await openWith({
    attachments: [
      {
        part: 2,
        filename: "report.pdf",
        content_type: "application/pdf",
        size: 2048,
        content_id: null,
        inline: false,
      },
    ],
  });
  await expect.element(page.getByText("report.pdf")).toBeVisible();
  await expect.element(page.getByText("2.0 KB")).toBeVisible();
  await page.getByRole("button", { name: "Save report.pdf" }).click();
  expect(native.attachment).toHaveBeenCalledWith("acc-1", "INBOX", 1, 2);
  await expect.element(page.getByText("Saved", { exact: true })).toBeVisible();
});

test("empty br-only HTML body does not render a white HTML strip", async () => {
  await openWith({ html: '<div dir="ltr"><br></div>', text: null });
  await expect.element(page.getByRole("region", { name: "Message body" })).not.toBeInTheDocument();
});

// Conversation and quotes (T-707) -----------------------------------------------

test("a reply's quoted history is folded behind a toggle; the new text shows", async () => {
  await openWith({
    text: "Sounds good.\n\nOn Mon, 1 Jan 2024, Ann <ann@example.org> wrote:\n> Lunch on Friday?",
  });
  await expect.element(page.getByText("Sounds good.")).toBeVisible();
  expect(document.querySelector("article")!.textContent).not.toContain("Lunch on Friday?");
  const toggle = page.getByRole("button", { name: "Show quoted text" });
  await expect.element(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.click();
  await expect.element(page.getByText("> Lunch on Friday?", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Hide quoted text" }).click();
  expect(document.querySelector("article")!.textContent).not.toContain("Lunch on Friday?");
});

test("an HTML reply's blockquote is hidden until the toggle shows it", async () => {
  await openWith({
    html: "<p>Thanks!</p><blockquote><p>Earlier text</p><blockquote>older</blockquote></blockquote>",
  });
  await vi.waitFor(() => expect(frameDoc()).toContain("Thanks!"));
  const quote = () => frame()!.shadowRoot!.querySelector<HTMLElement>("blockquote")!;
  await vi.waitFor(() => expect(quote().hidden).toBe(true));
  await page.getByRole("button", { name: "Show quoted text" }).click();
  await vi.waitFor(() => expect(quote().hidden).toBe(false));
});

test("the conversation's other messages open in place as cards, oldest first", async () => {
  const first = message(1, { subject: "Plan", date: 100, snippet: "First idea" });
  const second = message(2, {
    subject: "Re: Plan",
    date: 200,
    in_reply_to: "<m1@x>",
    references: ["<m1@x>"],
  });
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([second, first]));
  native.message.mockImplementation(async (_account: string, _folder: string, uid: number) =>
    ok(
      uid === 1
        ? body(first, { text: "First idea in full.\n\n> nothing" })
        : body(second, { text: "Reply text" }),
    ),
  );
  render(MailPage);
  await page.getByRole("button", { name: /Plan/u }).first().click();
  const conversation = page.getByRole("region", { name: "2 messages in this conversation" });
  await expect.element(conversation).toBeVisible();
  const card = conversation.getByRole("button", { name: /First idea/u });
  await expect.element(card).toHaveAttribute("aria-expanded", "false");
  await card.click();
  await expect.element(conversation.getByText("First idea in full.")).toBeVisible();
  expect(native.message).toHaveBeenCalledWith("acc-1", "INBOX", 1);
  // Opening the card's message makes it the open one.
  await conversation.getByRole("button", { name: "Open this message" }).click();
  await expect.element(page.getByText("First idea in full.").first()).toBeVisible();
});
