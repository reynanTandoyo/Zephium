import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { MailStore } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import type { MailAccountV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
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

afterEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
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

async function mount(acct: MailAccountV1, onpassword = vi.fn(), width = 232) {
  const store = new MailStore();
  store.accounts = [acct];
  store.folders = { [acct.id]: folders };
  native.calendarAccounts.mockResolvedValue(ok([]));
  const screen = await render(FolderTree, { store, ondropmessages: () => {}, onpassword });
  screen.container.style.cssText = `display:grid;inline-size:${width}px;block-size:640px`;
  const row = () => screen.container.querySelector<HTMLElement>(".failed-sign-in");
  return { store, screen, row, onpassword };
}

const box = (el: Element) => el.getBoundingClientRect();
const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

/** The row says it worked and then goes, once the pointer is off the account. */
async function goneByItself(row: () => HTMLElement | null) {
  await expect.element(page.getByText("Signed in again.").first()).toBeVisible();
  await userEvent.hover(document.documentElement, { position: { x: 700, y: 500 } });
  (document.activeElement as HTMLElement | null)?.blur();
  await vi.waitFor(() => expect(row()).toBeNull(), { timeout: 6_000 });
}

const signInButton = () => page.getByRole("button", { name: "Sign in again to Work" });
const retryButton = () => page.getByRole("button", { name: "Try Work again" });

test("both buttons sit beside the message and the folders below never move", async () => {
  const { row } = await mount(google);
  expect(row()!.textContent).toContain("Sign-in failed");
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
  await expect.element(page.getByText("Waiting for the browser…").first()).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Cancel sign-in" })).toBeVisible();
  expect(row()!.getBoundingClientRect().height).toBe(before.row);
  expect(inbox.getBoundingClientRect().y).toBe(before.inbox);

  // Cancel asks native code to stop; the waiting call settles as cancelled.
  await page.getByRole("button", { name: "Cancel sign-in" }).click();
  expect(native.cancel).toHaveBeenCalledOnce();
  finish({ status: "error", error: "cancelled" });
  await expect.element(retryButton()).toBeVisible();
  await expect.element(signInButton()).toBeVisible();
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
  // Only native code's answer clears the failure; the row then goes by itself.
  await goneByItself(row);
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
  // The reason stands under the row, which stays to be tried again.
  await expect.element(signInButton()).toBeEnabled();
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
  await goneByItself(row);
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

test("folded, the account's name carries a warning mark; unfolded, the row says it", async () => {
  const { row } = await mount(google);
  const mark = page.getByRole("button", { name: "Work: Sign-in failed" });
  const toggle = () => page.getByRole("button", { name: /^(Expand|Collapse) .*Work/u });
  await expect.element(signInButton()).toBeVisible();
  await expect.element(mark).not.toBeInTheDocument();
  const height = box(toggle().element()).height;
  await toggle().click();
  await expect.element(mark).toBeVisible();
  await expect.element(signInButton()).not.toBeInTheDocument();
  expect(box(toggle().element()).height).toBe(height);
  // The mark unfolds the account and lands on "Sign in again".
  await mark.click();
  await vi.waitFor(() => expect(document.activeElement).toBe(signInButton().element()));
  native.signIn.mockResolvedValue(ok(grant));
  native.update.mockResolvedValue(ok({ ...google, sign_in_failed: false }));
  await signInButton().click();
  await goneByItself(row);
  await toggle().click();
  await expect.element(mark).not.toBeInTheDocument();
  // The fold is remembered: the next test starts unfolded.
  await toggle().click();
});

test("the finished row stays while the pointer is on the account, so no folder moves under a click", async () => {
  const { row } = await mount(google);
  native.signIn.mockResolvedValue(ok(grant));
  native.update.mockResolvedValue(ok({ ...google, sign_in_failed: false }));
  await signInButton().click();
  await expect.element(page.getByText("Signed in again.").first()).toBeVisible();
  const inbox = row()!.parentElement!.querySelector<HTMLElement>("button.folder")!;
  await userEvent.hover(inbox);
  const at = box(inbox).y;
  await new Promise((done) => setTimeout(done, 3_600));
  expect(row()).not.toBeNull();
  expect(box(inbox).y).toBe(at);
  await goneByItself(row);
  expect(box(inbox).y).toBeLessThan(at);
});

// T-1251: one row in the shape of the folders below it, in every state,
// language and sidebar width; only its words and its end change.
test("the row lines up with the folders in every state, language and sidebar width", async () => {
  // The Mail sidebar is 220px, 180px in a narrow window (MailPage.svelte).
  for (const width of [219, 179]) {
    for (const locale of ["en", "de", "ru"]) {
      await applyLanguage(locale);
      const tag = `${locale}/${width}`;
      const { screen, row } = await mount(google, vi.fn(), width);
      await expect
        .element(page.getByRole("button", { name: m.accounts_sign_in_again_for({ name: "Work" }) }))
        .toBeVisible();
      await frame();
      const block = row()!;
      const inbox = block.parentElement!.querySelector<HTMLElement>("button.folder")!;
      const line = block.querySelector<HTMLElement>(".line")!;
      const main = block.querySelector<HTMLButtonElement>("button.main")!;
      const end = () => line.querySelector<HTMLElement>("button:not(.main)")!;
      const icon = () => box(main.querySelector("svg")!).x;
      expect(
        Math.abs(icon() - box(inbox.querySelector("svg")!).x),
        `${tag} icon edge`,
      ).toBeLessThanOrEqual(1);
      expect(Math.abs(box(line).height - box(inbox).height), `${tag} height`).toBeLessThanOrEqual(
        3,
      );
      expect(box(end()).right, `${tag} inside`).toBeLessThanOrEqual(box(line).right);
      expect(box(main).right, `${tag} beside`).toBeLessThanOrEqual(box(end()).x);
      const before = { line: box(line).height, inbox: box(inbox).y, end: box(end()) };

      let finish!: (value: unknown) => void;
      native.signIn.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
      main.click();
      await vi.waitFor(() => expect(main.disabled).toBe(true));
      await frame();
      expect(box(end()), `${tag} same end`).toEqual(before.end);
      expect(box(line).height, `${tag} same row`).toBe(before.line);
      expect(box(inbox).y, `${tag} folders still`).toBe(before.inbox);
      finish({ status: "error", error: "cancelled" });
      await vi.waitFor(() => expect(main.disabled).toBe(false));
      await screen.unmount();
      screen.container.remove();
    }
  }
});
