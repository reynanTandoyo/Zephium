import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { resetBuiltInProviders } from "$shared/ipc/oauth-builtin";
import { emitNativeEvent } from "$shared/testing/native-events";
import MailPage from "../components/MailPage.svelte";
import { account, body, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  move: vi.fn(),
  del: vi.fn(),
  autoconfig: vi.fn(),
  test: vi.fn(),
  add: vi.fn(),
  watch: vi.fn(),
  openSet: vi.fn(),
  search: vi.fn(),
  builtIn: vi.fn(),
  signIn: vi.fn(),
  addCalendar: vi.fn(),
  discard: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailMove: native.move,
    mailDelete: native.del,
    mailAutoconfig: native.autoconfig,
    mailTestAccount: native.test,
    mailAddAccount: native.add,
    mailWatch: native.watch,
    mailOpenSet: native.openSet,
    mailSearch: native.search,
    oauthBuiltinProviders: native.builtIn,
    oauthSignIn: native.signIn,
    oauthDiscardGrant: native.discard,
    calendarAddOauthAccount: native.addCalendar,
  });
});

afterEach(() => {
  disposeAllMailStores();
  resetBuiltInProviders();
  for (const mock of Object.values(native)) mock.mockReset();
});

function withAccount(...messages: ReturnType<typeof message>[]) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(messages));
}

const unseen = { seen: false, flagged: false, answered: false, draft: false, deleted: false };

test("with no account the setup comes first and the password is not kept after submitting", async () => {
  native.accounts.mockResolvedValue(ok([]));
  native.autoconfig.mockResolvedValue(
    ok({
      found: true,
      imap: { host: "imap.example.com", port: 993, security: "tls" },
      smtp: { host: "smtp.example.com", port: 465, security: "tls" },
      username: "me@example.com",
      provider: "Example",
      source: "ispdb",
    }),
  );
  native.test.mockResolvedValue(ok({ imap: null, smtp: null }));
  native.add.mockResolvedValue(failed("credentials"));
  render(MailPage);
  await expect.element(page.getByRole("heading", { name: "Add your email account" })).toBeVisible();
  await page.getByLabelText("Email address").fill("me@example.com");
  const password = page.getByLabelText("Password", { exact: true });
  await password.fill("hunter2");
  await page.getByRole("button", { name: "Find servers" }).click();
  expect(native.autoconfig).toHaveBeenCalledWith("me@example.com");
  await expect.element(page.getByText("Servers found: Example")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Add account" })).toBeDisabled();
  await page.getByRole("button", { name: "Test connection" }).click();
  await expect.element(page.getByText("Both servers accepted the connection.")).toBeVisible();
  await page.getByRole("button", { name: "Add account" }).click();
  expect(native.add.mock.calls[0]![0]).toMatchObject({
    email: "me@example.com",
    imap: { host: "imap.example.com" },
  });
  await expect.element(page.getByText(/saved password could not be used/u)).toBeVisible();
  await expect.element(password).toHaveValue("");
});

test("a lookup that finds nothing offers the servers by hand", async () => {
  native.accounts.mockResolvedValue(ok([]));
  native.autoconfig.mockResolvedValue(
    ok({ found: false, imap: null, smtp: null, username: null, provider: null, source: null }),
  );
  render(MailPage);
  await page.getByLabelText("Email address").fill("me@corp.example");
  await page.getByRole("button", { name: "Find servers" }).click();
  await expect.element(page.getByText(/No settings are known/u)).toBeVisible();
  await expect.element(page.getByText("Incoming server (IMAP)")).toBeVisible();
  await expect.element(page.getByText("Outgoing server (SMTP)")).toBeVisible();
});

test("the list shows sender, subject, snippet and marks, and a click opens the message", async () => {
  const first = message(1, { flags: unseen, has_attachments: true });
  withAccount(
    first,
    message(2, { subject: "Second", from: [{ name: null, email: "bob@example.org" }] }),
  );
  native.message.mockResolvedValue(ok(body(first, { text: "Hello there" })));
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await expect.element(page.getByText("Ann Example")).toBeVisible();
  await expect.element(page.getByText("bob@example.org")).toBeVisible();
  await expect.element(page.getByText("Snippet 1")).toBeVisible();
  await expect.element(page.getByRole("img", { name: "Has attachments" })).toBeVisible();
  await expect.element(page.getByRole("img", { name: "Unread" })).toBeVisible();
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByText("Hello there")).toBeVisible();
  expect(native.message).toHaveBeenCalledWith("acc-1", "INBOX", 1);
  // Opening marks it read, and the unread mark goes only after the server agreed.
  await vi.waitFor(() =>
    expect(native.setFlags).toHaveBeenCalledWith("acc-1", "INBOX", [1], "seen", true),
  );
  await expect.element(page.getByRole("img", { name: "Unread" })).not.toBeInTheDocument();
});

test("conversations are grouped into one row", async () => {
  withAccount(
    message(1, { subject: "Plan" }),
    message(2, { subject: "Re: Plan", in_reply_to: "<m1@x>", references: ["<m1@x>"] }),
  );
  render(MailPage);
  await expect.element(page.getByText("Plan", { exact: true })).toBeVisible();
  await expect.element(page.getByTitle("2 messages in this conversation")).toBeVisible();
});

test("a failed list says why and retries", async () => {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValueOnce(failed("offline"));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  render(MailPage);
  await expect.element(page.getByText(/The server cannot be reached/u)).toBeVisible();
  await page.getByRole("button", { name: "Try again" }).click();
  await expect.element(page.getByText("Ann Example")).toBeVisible();
});

test("a refused delete keeps the message and explains", async () => {
  const first = message(1);
  withAccount(first);
  native.message.mockResolvedValue(ok(body(first)));
  native.del.mockResolvedValue(failed("server_rejected"));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  expect(native.del).toHaveBeenCalledWith("acc-1", "INBOX", [1], false);
  await expect.element(page.getByText(/The server refused the request/u)).toBeVisible();
  // The message stays open, and nothing was removed on the server's refusal.
  await expect.element(page.getByRole("heading", { name: "Subject 1" })).toBeVisible();
});

test("deleting where there is no Trash asks first, and only a yes removes anything", async () => {
  const first = message(1);
  withAccount(first);
  native.message.mockResolvedValue(ok(body(first)));
  native.del.mockResolvedValueOnce(failed("no_trash"));
  native.del.mockResolvedValueOnce(failed("no_trash"));
  native.del.mockResolvedValueOnce(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  expect(native.del).toHaveBeenCalledTimes(1);
  expect(native.del).toHaveBeenLastCalledWith("acc-1", "INBOX", [1], false);
  await expect.element(page.getByRole("alertdialog")).toBeVisible();
  await expect.element(page.getByText(/no Trash folder, so deleting/u)).toBeVisible();
  // Cancelling sends nothing more and keeps the message.
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect.element(page.getByRole("alertdialog")).not.toBeInTheDocument();
  expect(native.del).toHaveBeenCalledTimes(1);
  await expect.element(page.getByRole("heading", { name: "Subject 1" })).toBeVisible();
  // Asking again and confirming sends the permanent delete.
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  await page.getByRole("button", { name: "Delete permanently" }).click();
  await vi.waitFor(() => expect(native.del).toHaveBeenCalledTimes(3));
  expect(native.del).toHaveBeenLastCalledWith("acc-1", "INBOX", [1], true);
});

test("search runs against the current folder", async () => {
  withAccount(message(1));
  native.search.mockResolvedValue(ok([message(5, { subject: "Invoice" })]));
  render(MailPage);
  await expect.element(page.getByText("Ann Example")).toBeVisible();
  await page.getByRole("button", { name: /^Inbox/u }).click();
  await page.getByLabelText("Search this folder").fill("invoice");
  await vi.waitFor(() => expect(native.search).toHaveBeenCalledWith("acc-1", "INBOX", "invoice"));
  await expect.element(page.getByText("Invoice", { exact: true })).toBeVisible();
});

test("All folders widens a search to every folder and names the operators (T-700)", async () => {
  withAccount(message(1));
  native.search.mockResolvedValue(ok([]));
  render(MailPage);
  await expect.element(page.getByText("Ann Example")).toBeVisible();
  await page.getByRole("button", { name: /^Inbox/u }).click();
  const field = page.getByLabelText("Search this folder");
  await expect.element(field).toHaveAttribute("title", expect.stringContaining("has:attachment"));
  await field.fill("from:ann");
  await vi.waitFor(() => expect(native.search).toHaveBeenCalledWith("acc-1", "INBOX", "from:ann"));
  native.search.mockClear();
  const all = page.getByRole("button", { name: "All folders" });
  await expect.element(all).toHaveAttribute("aria-pressed", "false");
  await all.click();
  await expect.element(all).toHaveAttribute("aria-pressed", "true");
  await vi.waitFor(() => expect(native.search.mock.calls.length).toBeGreaterThan(1));
  expect(new Set(native.search.mock.calls.map((call) => call[1]))).toContain("Sent");
  await expect.element(page.getByLabelText("Search all mail")).toHaveValue("from:ann");
  await all.click();
});

test("the filter button in the search bar narrows the search and moves nothing (T-746)", async () => {
  withAccount(message(1), message(2, { subject: "Read one" }));
  native.search.mockResolvedValue(ok([message(5, { subject: "Invoice", flags: unseen })]));
  render(MailPage);
  await expect.element(page.getByText("Ann Example").first()).toBeVisible();
  await page.getByRole("button", { name: /^Inbox/u }).click();
  const field = page.getByLabelText("Search this folder");
  const bar = field.element().closest("form")!;
  const filter = page.getByRole("button", { name: "Filter search" });
  // The button sits inside the bar, at its end: its icon as far in from the
  // right as the magnifier is from the left (18px padding, -6px margin).
  expect(bar.contains(filter.element())).toBe(true);
  const barBox = bar.getBoundingClientRect();
  const buttonBox = filter.element().getBoundingClientRect();
  expect(barBox.right - buttonBox.right).toBeLessThanOrEqual(12);
  const list = document.querySelector(".listcol")!.getBoundingClientRect();

  await filter.click();
  const panel = page.getByRole("dialog", { name: "Filter search" });
  await expect.element(panel).toBeVisible();
  const after = bar.getBoundingClientRect();
  expect(after.top).toBeCloseTo(barBox.top, 1);
  expect(after.height).toBeCloseTo(barBox.height, 1);
  expect(document.querySelector(".listcol")!.getBoundingClientRect().height).toBeCloseTo(
    list.height,
    1,
  );

  await panel.getByLabelText("From", { exact: true }).fill("ann");
  await panel.getByLabelText("Words in the body", { exact: true }).fill("quarterly plan");
  await panel.getByLabelText("From date", { exact: true }).fill("2026-12-01");
  await panel.getByRole("checkbox", { name: "Has attachments" }).click();
  await panel.getByRole("button", { name: "Search", exact: true }).click();
  await expect.element(panel).not.toBeInTheDocument();
  await vi.waitFor(() =>
    expect(native.search).toHaveBeenLastCalledWith(
      "acc-1",
      "INBOX",
      'from:ann body:"quarterly plan" has:attachment after:2026-12-01',
    ),
  );
  await expect.element(page.getByRole("button", { name: "Filter search, 4 on" })).toBeVisible();
  expect(filter.element().getBoundingClientRect().width).toBeCloseTo(buttonBox.width, 1);

  // Clearing the filters searches again without them.
  native.search.mockClear();
  await page.getByRole("button", { name: "Filter search, 4 on" }).click();
  await page.getByRole("button", { name: "Clear filters" }).click();
  await expect.element(page.getByRole("button", { name: "Filter search" })).toBeVisible();
});

test("the search filter looks in the open account's folders when asked (T-746)", async () => {
  withAccount(message(1));
  native.search.mockResolvedValue(ok([]));
  render(MailPage);
  await expect.element(page.getByText("Ann Example").first()).toBeVisible();
  await page.getByRole("button", { name: /^Inbox/u }).click();
  await page.getByRole("button", { name: "Filter search" }).click();
  const panel = page.getByRole("dialog", { name: "Filter search" });
  await panel.getByLabelText("Subject", { exact: true }).fill("Q3");
  await panel.getByRole("radio", { name: "This account" }).click();
  await panel.getByRole("button", { name: "Search", exact: true }).click();
  await vi.waitFor(() => expect(native.search.mock.calls.length).toBeGreaterThan(1));
  const searched = new Set(native.search.mock.calls.map((call) => call[1]));
  expect(searched).toContain("INBOX");
  expect(searched).toContain("Sent");
  expect(
    native.search.mock.calls.every((call) => call[0] === "acc-1" && call[2] === "subject:Q3"),
  ).toBe(true);
});

test("typing quickly sends one search after a short pause, with the whole text", async () => {
  withAccount(message(1));
  native.search.mockResolvedValue(ok([]));
  render(MailPage);
  await expect.element(page.getByText("Ann Example")).toBeVisible();
  await page.getByRole("button", { name: /^Inbox/u }).click();
  await userEvent.type(page.getByLabelText("Search this folder"), "invoice");
  await vi.waitFor(() => expect(native.search).toHaveBeenCalledWith("acc-1", "INBOX", "invoice"));
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(native.search).toHaveBeenCalledTimes(1);
});

test("shortcut keys act on the open message and tooltips name them", async () => {
  const first = message(1);
  withAccount(first);
  native.message.mockResolvedValue(ok(body(first)));
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  // The button is named for its action; the shortcut is in its tooltip (T-339).
  const reply = page.getByRole("button", { name: "Reply", exact: true });
  await expect.element(reply).toBeVisible();
  expect(reply.element().getAttribute("title")).toBeNull();
  await userEvent.hover(reply.element());
  const tooltip = page.getByRole("tooltip");
  await expect.element(tooltip).toBeVisible();
  expect(tooltip.element().textContent).toBe("ReplyR");
  expect(tooltip.element().querySelector("kbd")?.textContent).toBe("R");
  await userEvent.unhover(reply.element());
  await userEvent.keyboard("s");
  await vi.waitFor(() =>
    expect(native.setFlags).toHaveBeenCalledWith("acc-1", "INBOX", [1], "flagged", true),
  );
});

// Several conversations chosen (T-360): toolbar and shortcuts act on all of them.

/**
 * Three conversations chosen with Ctrl. Then J opens the first one, which keeps
 * all three chosen; in a narrow layout the toolbar shows only while a message is
 * open, and the list column shows only while none is.
 */
async function chooseThree() {
  withAccount(message(1), message(2), message(3));
  native.message.mockResolvedValue(ok(body(message(1))));
  native.setFlags.mockResolvedValue(ok(null));
  native.move.mockResolvedValue(ok(null));
  native.del.mockResolvedValue(ok(null));
  render(MailPage);
  for (const uid of [1, 2, 3]) {
    await page
      .getByRole("button", { name: new RegExp("Subject " + uid + "\\b", "u") })
      .click({ modifiers: ["Control"] });
  }
  await userEvent.keyboard("j");
  await expect.element(page.getByRole("heading", { name: "Subject 1" })).toBeVisible();
}

const toolbar = () => page.getByRole("toolbar", { name: "Message actions" });

test("with three conversations chosen, Delete removes all three in one request", async () => {
  await chooseThree();
  await toolbar().getByRole("button", { name: "Delete", exact: true }).click();
  await vi.waitFor(() => expect(native.del).toHaveBeenCalledTimes(1));
  expect(native.del).toHaveBeenCalledWith("acc-1", "INBOX", [1, 2, 3], false);
});

test("with three conversations chosen, Archive moves all three in one request", async () => {
  await chooseThree();
  await toolbar().getByRole("button", { name: "Archive", exact: true }).click();
  await vi.waitFor(() => expect(native.move).toHaveBeenCalledTimes(1));
  expect(native.move).toHaveBeenCalledWith("acc-1", "INBOX", [1, 2, 3], "Archive");
});

test("with three conversations chosen, Mark as unread changes all three in one request", async () => {
  await chooseThree();
  await toolbar().getByRole("button", { name: "Mark as unread", exact: true }).click();
  await vi.waitFor(() => expect(native.setFlags).toHaveBeenCalledTimes(1));
  expect(native.setFlags).toHaveBeenCalledWith("acc-1", "INBOX", [1, 2, 3], "seen", false);
});

test("the E shortcut archives every chosen conversation", async () => {
  await chooseThree();
  await userEvent.keyboard("e");
  await vi.waitFor(() => expect(native.move).toHaveBeenCalledTimes(1));
  expect(native.move).toHaveBeenCalledWith("acc-1", "INBOX", [1, 2, 3], "Archive");
});

test("reply, reply all and forward wait while two conversations are chosen", async () => {
  withAccount(message(1), message(2));
  native.message.mockResolvedValue(ok(body(message(1))));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1\b/u }).click({ modifiers: ["Control"] });
  await page.getByRole("button", { name: /Subject 2\b/u }).click({ modifiers: ["Control"] });
  // J opens the first conversation and keeps both chosen.
  await userEvent.keyboard("j");
  await expect.element(page.getByRole("heading", { name: "Subject 1" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Reply", exact: true })).toBeDisabled();
  await expect.element(page.getByRole("button", { name: "Reply all", exact: true })).toBeDisabled();
  await expect.element(page.getByRole("button", { name: "Forward", exact: true })).toBeDisabled();
});

test("reply stays available when one conversation is chosen and open", async () => {
  withAccount(message(1), message(2));
  native.message.mockResolvedValue(ok(body(message(1))));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1\b/u }).click({ modifiers: ["Control"] });
  await userEvent.keyboard("j");
  await expect.element(page.getByRole("heading", { name: "Subject 1" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Reply", exact: true })).toBeEnabled();
});

// Mail settings are no longer opened from the folder column (T-335), so the
// toast is checked from another folder: it returns to the combined inbox.
test("a clicked new-mail toast returns from another folder to the inboxes", async () => {
  withAccount(message(1));
  render(MailPage);
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await expect.element(page.getByRole("heading", { name: "Sent" })).toBeVisible();
  emitNativeEvent("mailShowInbox", { version: 1 });
  await expect.element(page.getByRole("heading", { name: "All inboxes" })).toBeVisible();
  await expect.element(page.getByText("Subject 1")).toBeVisible();
});

test("a Google sign-in from the add view ends in Mail with the new inbox listed", async () => {
  await page.viewport(1280, 800);
  const google = {
    ...account,
    email: "me@gmail.com",
    username: "me@gmail.com",
    oauth: { provider: "google" as const, client_id: "", tenant: null },
  };
  native.accounts.mockResolvedValue(ok([]));
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue(
    ok({
      handle: "h1",
      provider: "google",
      client_id: "",
      tenant: null,
      expires_in_secs: 600,
      account_email: "me@gmail.com",
    }),
  );
  native.test.mockResolvedValue(ok({ imap: null, smtp: null }));
  native.add.mockResolvedValue(ok(google));
  native.addCalendar.mockResolvedValue(
    ok({
      id: "c1",
      kind: "google",
      name: "me@gmail.com",
      server_url: "https://www.googleapis.com/calendar/v3",
      username: "me@gmail.com",
      oauth: { client_id: "", tenant: null },
    }),
  );
  native.discard.mockResolvedValue(ok(null));
  native.watch.mockResolvedValue(ok(null));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1, { subject: "Welcome" })]));
  await render(MailPage, { profile: "p1" });
  await expect.element(page.getByRole("heading", { name: "Add your email account" })).toBeVisible();
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  native.accounts.mockResolvedValue(ok([google]));
  await page.getByRole("button", { name: "Sign in with Google" }).click();

  // No Test connection or Add account click: Mail opens on the new inbox.
  await expect.element(page.getByRole("heading", { name: "All inboxes" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: /^Inbox/u })).toBeVisible();
  await expect.element(page.getByText("Welcome", { exact: true })).toBeVisible();
  await expect
    .element(page.getByRole("heading", { name: "Add your email account" }))
    .not.toBeInTheDocument();
  expect(native.add).toHaveBeenCalledTimes(1);
  expect(native.watch).toHaveBeenCalledWith("acc-1", true);
});

// Leaving Mail and coming back (T-343) --------------------------------------

const listScroller = () =>
  page.getByRole("region", { name: "Messages" }).element().querySelector<HTMLElement>(".scroll")!;
const rectOf = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};
const nextFrames = () =>
  new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())));
/** A host the size of the mode stage, so the list scrolls inside it as in the app. */
function stage() {
  const host = document.createElement("div");
  host.style.cssText = "display:flex;flex-direction:column;inline-size:1200px;block-size:700px";
  document.body.appendChild(host);
  return host;
}

test("coming back to Mail shows the same message and list position at once, without reloading", async () => {
  await page.viewport(1280, 800);
  const many = Array.from({ length: 40 }, (_, index) => message(index + 1));
  withAccount(...many);
  native.message.mockResolvedValue(ok(body(many[2]!, { text: "Third body" })));
  native.setFlags.mockResolvedValue(ok(null));
  const host = stage();
  const first = await render(MailPage, { target: host, props: { profile: "p1" } });
  await page.getByRole("button", { name: /Subject 3(?!\d)/u }).click();
  await expect.element(page.getByText("Third body")).toBeVisible();
  listScroller().scrollTop = 600;
  await vi.waitFor(() => expect(listScroller().scrollTop).toBe(600));
  // The position is written back once per frame.
  await nextFrames();
  const before = rectOf(page.getByRole("region", { name: "Messages" }).element());
  await first.unmount();

  await render(MailPage, { target: host, props: { profile: "p1" } });
  // The first frame already shows the kept list and message: no loading state.
  expect(document.body.textContent).not.toContain("Loading…");
  expect(rectOf(page.getByRole("region", { name: "Messages" }).element())).toEqual(before);
  await expect.element(page.getByText("Third body")).toBeVisible();
  expect(listScroller().scrollTop).toBe(600);
  expect(native.accounts).toHaveBeenCalledTimes(1);
  // The quiet refresh reads the list again behind the kept rows.
  await vi.waitFor(() => expect(native.messages.mock.calls.length).toBeGreaterThanOrEqual(2));
  await nextFrames();
  expect(document.body.textContent).not.toContain("Loading…");
  expect(listScroller().scrollTop).toBe(600);
  expect(rectOf(page.getByRole("region", { name: "Messages" }).element())).toEqual(before);
  host.remove();
});

test("coming back keeps the folder and the search text", async () => {
  await page.viewport(1280, 800);
  withAccount(message(1));
  native.search.mockResolvedValue(ok([message(5, { subject: "Invoice" })]));
  const first = await render(MailPage, { profile: "p1" });
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await expect.element(page.getByRole("heading", { name: "Sent" })).toBeVisible();
  await page.getByLabelText("Search this folder").fill("invoice");
  await vi.waitFor(() => expect(native.search).toHaveBeenCalledWith("acc-1", "Sent", "invoice"));
  await expect.element(page.getByText("Invoice", { exact: true })).toBeVisible();
  await first.unmount();

  await render(MailPage, { profile: "p1" });
  await expect.element(page.getByRole("heading", { name: "Sent" })).toBeVisible();
  await expect.element(page.getByLabelText("Search this folder")).toHaveValue("invoice");
  await expect.element(page.getByText("Invoice", { exact: true })).toBeVisible();
  expect(native.accounts).toHaveBeenCalledTimes(1);
});

test("another profile gets its own fresh Mail", async () => {
  await page.viewport(1280, 800);
  withAccount(message(1));
  const first = await render(MailPage, { profile: "p1" });
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await expect.element(page.getByRole("heading", { name: "Sent" })).toBeVisible();
  await first.unmount();

  await render(MailPage, { profile: "p2" });
  await expect.element(page.getByRole("heading", { name: "All inboxes" })).toBeVisible();
  expect(native.accounts).toHaveBeenCalledTimes(2);
});

test("an unsent message is still being written after coming back", async () => {
  await page.viewport(1280, 800);
  withAccount(message(1));
  const first = await render(MailPage, { profile: "p1" });
  await expect.element(page.getByText("Ann Example")).toBeVisible();
  await page.getByRole("button", { name: /^New message/u }).click();
  await page.getByLabelText("Subject", { exact: true }).fill("Draft kept");
  await first.unmount();

  await render(MailPage, { profile: "p1" });
  await expect.element(page.getByLabelText("Subject", { exact: true })).toHaveValue("Draft kept");
  expect(native.accounts).toHaveBeenCalledTimes(1);
});

// Open email reported to the desktop (T-1594) ---------------------------------

test("reports the open email ids on open, switch, close and unmount, and ignores failures (T-1594)", async () => {
  const first = message(1, { subject: "First email" });
  const second = message(2, { subject: "Second email" });
  withAccount(first, second);
  native.message
    .mockResolvedValueOnce(ok(body(first, { text: "Body one" })))
    .mockResolvedValueOnce(ok(body(second, { text: "Body two" })))
    .mockResolvedValueOnce(ok(body(first, { text: "Body one again" })));
  native.openSet.mockRejectedValueOnce(new Error("refused")).mockResolvedValue(ok(null));
  const view = await render(MailPage);
  await expect.element(page.getByText("First email")).toBeVisible();
  expect(native.openSet).not.toHaveBeenCalled();

  // Opening an email sends only account, folder and uid; a failed call changes nothing.
  await page.getByRole("button", { name: /First email/u }).click();
  await expect.element(page.getByText("Body one")).toBeVisible();
  await vi.waitFor(() => expect(native.openSet).toHaveBeenCalledTimes(1));
  const firstRef = native.openSet.mock.calls[0]![0];
  expect(firstRef).toEqual({ account: "acc-1", folder: "INBOX", uid: 1 });
  expect(Object.keys(firstRef).sort()).toEqual(["account", "folder", "uid"]);

  // Opening another email sends its ids.
  await page.getByRole("button", { name: /Second email/u }).click();
  await expect.element(page.getByText("Body two")).toBeVisible();
  await vi.waitFor(() => expect(native.openSet).toHaveBeenCalledTimes(2));
  const secondRef = native.openSet.mock.calls[1]![0];
  expect(secondRef).toEqual({ account: "acc-1", folder: "INBOX", uid: 2 });
  expect(Object.keys(secondRef).sort()).toEqual(["account", "folder", "uid"]);

  // Closing the email (switching folder) sends null.
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await expect.element(page.getByRole("heading", { name: "Sent" })).toBeVisible();
  await vi.waitFor(() => expect(native.openSet).toHaveBeenCalledTimes(3));
  expect(native.openSet).toHaveBeenLastCalledWith(null);

  // Reopening an email and destroying the page sends null.
  await page.getByRole("button", { name: /^Inbox/u }).click();
  await page.getByRole("button", { name: /First email/u }).click();
  await expect.element(page.getByText("Body one again")).toBeVisible();
  await vi.waitFor(() => expect(native.openSet).toHaveBeenCalledTimes(4));
  expect(native.openSet).toHaveBeenLastCalledWith({ account: "acc-1", folder: "INBOX", uid: 1 });

  await view.unmount();
  expect(native.openSet).toHaveBeenCalledTimes(5);
  expect(native.openSet).toHaveBeenLastCalledWith(null);
});
