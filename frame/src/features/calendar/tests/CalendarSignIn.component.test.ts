import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { CalendarAccountV1 } from "$shared/ipc/bindings";

// T-779 (DEC-081): a calendar account whose server refused the sign-in shows
// the message with "Sign in again" and "Try again" under its name in the
// calendar list. Sign in again runs the provider's sign-in and stores the new
// grant through calendar_sign_in_again; Try again syncs once more. The mark
// goes away only when native code says the server accepted.
const native = vi.hoisted(() => ({
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
  renew: vi.fn(),
  mailAccounts: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    oauthSignInAgain: native.signIn,
    oauthCancelSignIn: native.cancel,
    oauthDiscardGrant: native.discard,
    calendarSignInAgain: native.renew,
    mailAccounts: native.mailAccounts,
  } as never);
});

const google: CalendarAccountV1 = {
  id: "cal-acc-1",
  kind: "google",
  name: "Family",
  server_url: "https://www.googleapis.com/calendar/v3",
  username: "me@gmail.com",
  oauth: { client_id: "123-abc.apps.googleusercontent.com", tenant: null },
};
const caldav: CalendarAccountV1 = {
  id: "cal-acc-2",
  kind: "caldav",
  name: "Office",
  server_url: "https://dav.example.test/",
  username: "me",
  oauth: null,
};

const store = vi.hoisted(() => ({
  refused: [] as string[],
  sync: vi.fn(),
  refresh: vi.fn(),
}));
vi.mock("$domain/calendar", async (importOriginal) => {
  const actual = await importOriginal<typeof import("$domain/calendar")>();
  return {
    ...actual,
    calendar: {
      accounts: () => [google, caldav],
      calendars: () => [
        { id: "c1", account_id: google.id, name: "Family", color: "#3b82f6", visible: true },
        { id: "c2", account_id: caldav.id, name: "Office", color: "#10b981", visible: true },
      ],
      busy: () => null,
      signInFailed: () => store.refused,
      setVisible: vi.fn(async () => ({ ok: true })),
      sync: store.sync,
      refresh: store.refresh,
    },
  };
});

import CalendarList from "../components/CalendarList.svelte";

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const err = <E>(error: E) => ({ status: "error" as const, error });

const grant = {
  handle: "h1",
  provider: "google" as const,
  client_id: "123-abc.apps.googleusercontent.com",
  tenant: null,
  expires_in_secs: 600,
  account_email: "me@gmail.com",
};

beforeEach(() => {
  store.refused = [google.id];
  native.mailAccounts.mockResolvedValue(ok([]));
  store.refresh.mockResolvedValue(undefined);
});

afterEach(() => {
  for (const mock of [...Object.values(native), store.sync, store.refresh]) mock.mockReset();
  document.body.innerHTML = "";
});

async function mount(onpassword?: (account: CalendarAccountV1) => void) {
  const host = document.createElement("div");
  host.style.width = "232px";
  document.body.append(host);
  const screen = await render(CalendarList, { target: host, props: { onpassword } });
  const row = () => host.querySelector<HTMLElement>(".sign-in-failed");
  return { host, screen, row };
}

const signInButton = () => page.getByRole("button", { name: "Sign in again to Family" });
const retryButton = () => page.getByRole("button", { name: "Try Family again" });

test("only the refused account shows the message with both buttons", async () => {
  const { host } = await mount();
  expect(host.querySelector(".sign-in-failed")!.textContent).toMatch(/Sign-in failed/u);
  await expect.element(signInButton()).toBeVisible();
  await expect.element(retryButton()).toBeVisible();
  expect(host.querySelectorAll(".sign-in-failed")).toHaveLength(1);
  await expect.element(page.getByRole("button", { name: /Office/u }).first()).toBeVisible();
  expect(page.getByRole("button", { name: "Sign in again to Office" }).elements()).toHaveLength(0);
});

test("signing in again stores the grant for the calendar and reads the lists again", async () => {
  const { row } = await mount();
  native.signIn.mockResolvedValue(ok(grant));
  native.renew.mockResolvedValue(ok(google));
  const before = row()!.getBoundingClientRect();
  await userEvent.click(signInButton());
  await expect.element(page.getByText("Signed in again.").first()).toBeVisible();
  expect(native.signIn).toHaveBeenCalledWith(google.id, "google", google.oauth!.client_id, null, [
    "calendar",
  ]);
  expect(native.renew).toHaveBeenCalledWith(google.id, "h1");
  expect(native.discard).not.toHaveBeenCalled();
  expect(store.refresh).toHaveBeenCalledTimes(1);
  // The row did not move or change size while it worked.
  const after = row()!.getBoundingClientRect();
  expect(Math.abs(after.height - before.height)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(after.y - before.y)).toBeLessThanOrEqual(0.5);
});

test("a refused new sign-in shows why and stores nothing", async () => {
  await mount();
  native.signIn.mockResolvedValue(ok(grant));
  native.renew.mockResolvedValue(err("unauthorized"));
  await userEvent.click(signInButton());
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(native.discard).toHaveBeenCalledWith("h1");
  expect(store.refresh).not.toHaveBeenCalled();
  await expect.element(signInButton()).toBeEnabled();
});

test("a sign-in as another address is refused before anything is stored", async () => {
  await mount();
  native.signIn.mockResolvedValue(ok({ ...grant, account_email: "someone@gmail.com" }));
  await userEvent.click(signInButton());
  await expect.element(page.getByRole("alert")).toHaveTextContent(/someone@gmail\.com/u);
  expect(native.renew).not.toHaveBeenCalled();
  expect(native.discard).toHaveBeenCalledWith("h1");
});

test("Try again syncs and reports a server that still refuses, then one that accepts", async () => {
  await mount();
  store.sync.mockResolvedValueOnce({ ok: true, value: null });
  await userEvent.click(retryButton());
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(store.sync).toHaveBeenCalledTimes(1);

  store.sync.mockImplementationOnce(async () => {
    store.refused = [];
    return { ok: true, value: null };
  });
  await userEvent.click(retryButton());
  expect(store.sync).toHaveBeenCalledTimes(2);
  await expect.element(page.getByRole("alert")).not.toBeInTheDocument();
  expect(native.signIn).not.toHaveBeenCalled();
});

test("both buttons work from the keyboard", async () => {
  await mount();
  native.signIn.mockResolvedValue(ok(grant));
  native.renew.mockResolvedValue(ok(google));
  (signInButton().element() as HTMLElement).focus();
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByText("Signed in again.").first()).toBeVisible();
  expect(native.renew).toHaveBeenCalledTimes(1);

  store.sync.mockResolvedValueOnce({ ok: false, error: "network" });
  (retryButton().element() as HTMLElement).focus();
  await userEvent.keyboard(" ");
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(store.sync).toHaveBeenCalledTimes(1);
});

test("a refused CalDAV account signs in again with a new password, not a provider", async () => {
  store.refused = [caldav.id];
  const onpassword = vi.fn();
  await mount(onpassword);
  await page.getByRole("button", { name: "Sign in again to Office" }).click();
  expect(onpassword).toHaveBeenCalledExactlyOnceWith(caldav);
  expect(native.signIn).not.toHaveBeenCalled();
  expect(native.renew).not.toHaveBeenCalled();
});

test("without a place to type a password a CalDAV account offers Try again only", async () => {
  store.refused = [caldav.id];
  await mount();
  await expect.element(page.getByRole("button", { name: "Try Office again" })).toBeVisible();
  expect(page.getByRole("button", { name: "Sign in again to Office" }).elements()).toHaveLength(0);
});
