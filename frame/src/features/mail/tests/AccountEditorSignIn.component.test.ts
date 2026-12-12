import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { disposeAllMailStores, MailStore, passwordRequest } from "$domain/mail";
import type { MailAccountV1 } from "$shared/ipc/bindings";
import MailSettings from "../components/MailSettings.svelte";
import { accountSections } from "../lib/settings-sections.svelte";
import { account, failed, ok } from "./fixtures";

// T-779: Settings > Mail gives each account a real way to sign in again. A
// Google or Microsoft account signs in again with its provider; a password
// account takes a new password, which goes to mail_update_account and is
// cleared from the field whatever the answer. "Saved" shows only after
// native code accepted.
const native = vi.hoisted(() => ({
  rules: vi.fn(),
  update: vi.fn(),
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
  calendarAccounts: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailRules: native.rules,
    mailUpdateAccount: native.update,
    oauthSignInAgain: native.signIn,
    oauthCancelSignIn: native.cancel,
    oauthDiscardGrant: native.discard,
    calendarAccounts: native.calendarAccounts,
    mailSavedContacts: async () => ({ status: "ok" as const, data: [] }),
  } as never);
});

afterEach(() => {
  disposeAllMailStores();
  accountSections.reset();
  passwordRequest.take(account.id);
  for (const mock of Object.values(native)) mock.mockReset();
});

async function shown(acct: MailAccountV1, open = true) {
  native.rules.mockResolvedValue(ok([]));
  native.calendarAccounts.mockResolvedValue(ok([]));
  const store = new MailStore();
  store.accounts = [acct];
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
  // The account's section starts closed (T-791); its header opens it.
  if (open) document.querySelector<HTMLButtonElement>("li.account .toggle")!.click();
  return store;
}

const passwordBox = () => page.getByLabelText("New password", { exact: true });

test("a new password is saved through native code and cleared from the field", async () => {
  const store = await shown({ ...account, sign_in_failed: true });
  native.update.mockImplementation(async () => ok({ ...account, sign_in_failed: false }));
  await page.getByRole("button", { name: "Change password" }).click();
  await expect.element(passwordBox()).toHaveFocus();
  await passwordBox().fill("new secret");
  await page.getByRole("button", { name: "Save password" }).click();
  expect(native.update).toHaveBeenCalledWith(
    expect.objectContaining({ id: account.id, password: "new secret" }),
  );
  await expect.element(page.getByRole("status")).toHaveTextContent(/Password saved/u);
  expect(store.accounts[0]!.sign_in_failed).toBe(false);
  // The field closed with the save; the typed password is gone with it.
  expect(passwordBox().elements()).toHaveLength(0);
});

test("a refused password says why and is not shown as saved", async () => {
  const store = await shown({ ...account, sign_in_failed: true });
  native.update.mockResolvedValue(failed("auth_failed"));
  await page.getByRole("button", { name: "Change password" }).click();
  await passwordBox().fill("wrong");
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(page.getByText(/Password saved/u).elements()).toHaveLength(0);
  expect(store.accounts[0]!.sign_in_failed).toBe(true);
  // The field stays open, empty, for another try.
  await expect.element(passwordBox()).toHaveValue("");
});

test("Mail's Sign in again on a password account opens its closed section and focuses the field", async () => {
  passwordRequest.ask(account.id);
  await shown({ ...account, sign_in_failed: true }, false);
  await expect.element(passwordBox()).toHaveFocus();
  expect(passwordRequest.current()).toBeNull();
  expect(accountSections.isOpen(account.id)).toBe(true);
  expect(document.querySelector("li.account .toggle")!.getAttribute("aria-expanded")).toBe("true");
});

test("a Google account signs in again with its provider instead of a password", async () => {
  const google: MailAccountV1 = {
    ...account,
    email: "me@gmail.com",
    sign_in_failed: true,
    oauth: { provider: "google", client_id: "123-abc.apps.googleusercontent.com", tenant: null },
  };
  const store = await shown(google);
  native.signIn.mockResolvedValue(
    ok({
      handle: "h1",
      provider: "google",
      client_id: google.oauth!.client_id,
      tenant: null,
      expires_in_secs: 600,
      account_email: "me@gmail.com",
    }),
  );
  native.update.mockResolvedValue(ok({ ...google, sign_in_failed: false }));
  expect(page.getByRole("button", { name: "Change password" }).elements()).toHaveLength(0);
  await page.getByRole("button", { name: "Sign in again to me@gmail.com" }).click();
  await expect.element(page.getByText("Signed in again.")).toBeVisible();
  expect(native.update).toHaveBeenCalledWith(
    expect.objectContaining({ id: google.id, password: null, oauth_grant: "h1" }),
  );
  expect(store.accounts[0]!.sign_in_failed).toBe(false);
});

test("a Google account whose sign-in is valid keeps Sign in again locked", async () => {
  const google: MailAccountV1 = {
    ...account,
    email: "me@gmail.com",
    oauth: { provider: "google", client_id: "123-abc.apps.googleusercontent.com", tenant: null },
  };
  await shown(google);
  const button = page.getByRole("button", { name: "Sign in again to me@gmail.com" });
  await expect.element(button).toBeDisabled();
  await expect.element(page.getByText("Your sign-in is up to date.")).toBeVisible();
  (button.element() as HTMLButtonElement).click();
  expect(native.signIn).not.toHaveBeenCalled();
});
