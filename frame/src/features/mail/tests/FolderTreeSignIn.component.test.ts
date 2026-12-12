import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { MailStore } from "$domain/mail";
import type { MailAccountV1 } from "$shared/ipc/bindings";
import FolderTree from "../components/FolderTree.svelte";
import { account, failed, folders, ok } from "./fixtures";

// T-779 (DEC-081): an account whose sign-in failed shows "Sign in again" and
// "Try again" right beside the message in the folder sidebar. A Google or
// Microsoft account signs in again with its provider and the new grant goes
// to mail_update_account; a password account opens its password field; Try
// again reads the account once more. Nothing is shown as fixed before native
// code says so, and the row keeps its size while it works (DEC-022).
const native = vi.hoisted(() => ({
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
  update: vi.fn(),
  sync: vi.fn(),
  calendarAccounts: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { ok: answer, pageOf } = await import("./fixtures");
  return mockBindings({
    oauthSignInAgain: native.signIn,
    oauthCancelSignIn: native.cancel,
    oauthDiscardGrant: native.discard,
    mailUpdateAccount: native.update,
    mailSync: native.sync,
    calendarAccounts: native.calendarAccounts,
    mailCachedMessages: async () =>
      answer({ messages: [], next_before: null, total: 0, from_cache: true }),
    mailMessages: async () => pageOf([]),
  } as never);
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
});

const google: MailAccountV1 = {
  ...account,
  email: "me@gmail.com",
  username: "me@gmail.com",
  sign_in_failed: true,
  oauth: { provider: "google", client_id: "123-abc.apps.googleusercontent.com", tenant: null },
};
const withPassword: MailAccountV1 = { ...account, sign_in_failed: true, oauth: null };

const grant = {
  handle: "h1",
  provider: "google" as const,
  client_id: "123-abc.apps.googleusercontent.com",
  tenant: null,
  expires_in_secs: 600,
  account_email: "me@gmail.com",
};

async function mount(acct: MailAccountV1, onpassword = vi.fn()) {
  const store = new MailStore();
  store.accounts = [acct];
  store.folders = { [acct.id]: folders };
  native.calendarAccounts.mockResolvedValue(ok([]));
  const screen = await render(FolderTree, { store, ondropmessages: () => {}, onpassword });
  screen.container.style.cssText = "display:grid;inline-size:232px;block-size:640px";
  const row = () => screen.container.querySelector<HTMLElement>(".failed-sign-in");
  return { store, screen, row, onpassword };
}

const signInButton = () => page.getByRole("button", { name: "Sign in again to Work" });
const retryButton = () => page.getByRole("button", { name: "Try Work again" });

test("both buttons sit beside the message and the folders below never move", async () => {
  const { row } = await mount(google);
  await expect.element(page.getByText(/Sign-in failed/u)).toBeVisible();
  await expect.element(signInButton()).toBeVisible();
  await expect.element(retryButton()).toBeVisible();
  // The first folder under the row: it must not move while the row works.
  const inbox = row()!.parentElement!.querySelector<HTMLElement>("button.folder")!;
  const before = {
    row: row()!.getBoundingClientRect().height,
    inbox: inbox.getBoundingClientRect().y,
  };

  // While the browser sign-in waits, the message slot shows the wait and
  // Try again becomes Cancel sign-in, in the same place.
  let finish!: (value: unknown) => void;
  native.signIn.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  await signInButton().click();
  await expect.element(page.getByText("Waiting for the browser…")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Cancel sign-in" })).toBeVisible();
  expect(row()!.getBoundingClientRect().height).toBe(before.row);
  expect(inbox.getBoundingClientRect().y).toBe(before.inbox);

  // Cancel asks native code to stop; the waiting call settles as cancelled.
  await page.getByRole("button", { name: "Cancel sign-in" }).click();
  expect(native.cancel).toHaveBeenCalledOnce();
  finish({ status: "error", error: "cancelled" });
  await expect.element(retryButton()).toBeVisible();
  await expect.element(page.getByText(/Sign-in failed/u)).toBeVisible();
  expect(native.update).not.toHaveBeenCalled();
});

test("Sign in again on a Google account signs in with its client and stores the new grant", async () => {
  const { store, row } = await mount(google);
  native.signIn.mockResolvedValue(ok(grant));
  native.update.mockResolvedValue(ok({ ...google, sign_in_failed: false }));
  await signInButton().click();
  await vi.waitFor(() => expect(native.update).toHaveBeenCalledOnce());
  expect(native.signIn).toHaveBeenCalledWith(
    "acc-1",
    "google",
    "123-abc.apps.googleusercontent.com",
    null,
    ["mail"],
  );
  expect(native.update.mock.calls[0]![0]).toMatchObject({
    id: "acc-1",
    password: null,
    oauth_grant: "h1",
  });
  // Only native code's answer clears the mark, and the row goes with it.
  await vi.waitFor(() => expect(row()).toBeNull());
  expect(store.accounts[0]!.sign_in_failed).toBe(false);
});

test("a refused sign-in says why beside the message and stores nothing", async () => {
  const { store, row } = await mount(google);
  const height = row()!.getBoundingClientRect().height;
  native.signIn.mockResolvedValue(failed("rejected"));
  await signInButton().click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("Sign-in failed: The provider rejected this client ID or secret.");
  expect(native.update).not.toHaveBeenCalled();
  expect(store.accounts[0]!.sign_in_failed).toBe(true);
  // The reason takes the message's slot: the row may grow only if the reason
  // needs more lines than the message, never by a row of its own.
  expect(row()!.querySelectorAll("p.shown")).toHaveLength(1);
  expect(row()!.getBoundingClientRect().height).toBeGreaterThanOrEqual(height);
});

test("a sign-in as another address is refused before anything is stored", async () => {
  await mount(google);
  native.signIn.mockResolvedValue(ok({ ...grant, account_email: "other@gmail.com" }));
  await signInButton().click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/other@gmail\.com/u);
  expect(native.update).not.toHaveBeenCalled();
  expect(native.discard).toHaveBeenCalledWith("h1");
});

test("Try again reads the account without changes and clears the mark only when the server accepts", async () => {
  const { store, row } = await mount(google);
  native.sync.mockResolvedValueOnce(failed("auth_failed"));
  await retryButton().click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("The server did not accept the username or password.");
  expect(native.sync).toHaveBeenCalledWith("acc-1");
  expect(store.accounts[0]!.sign_in_failed).toBe(true);
  expect(native.update).not.toHaveBeenCalled();

  native.sync.mockResolvedValueOnce(ok(folders));
  await retryButton().click();
  await vi.waitFor(() => expect(row()).toBeNull());
  expect(store.accounts[0]!.sign_in_failed).toBe(false);
  expect(native.signIn).not.toHaveBeenCalled();
});

test("Sign in again on a password account opens its password field, never a provider sign-in", async () => {
  const { onpassword } = await mount(withPassword);
  await signInButton().click();
  expect(onpassword).toHaveBeenCalledWith(withPassword);
  expect(native.signIn).not.toHaveBeenCalled();
});

test("both buttons work from the keyboard", async () => {
  const { onpassword } = await mount(withPassword);
  (signInButton().element() as HTMLElement).focus();
  await userEvent.keyboard("{Enter}");
  expect(onpassword).toHaveBeenCalledOnce();
  native.sync.mockResolvedValueOnce(failed("offline"));
  (retryButton().element() as HTMLElement).focus();
  await userEvent.keyboard(" ");
  await vi.waitFor(() => expect(native.sync).toHaveBeenCalledOnce());
});
