import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import type { CalendarAccountV1, MailAccountV1 } from "$shared/ipc/bindings";
import { resetBuiltInProviders } from "$shared/ipc/oauth-builtin";
import { applyLanguage } from "$shared/lib/locale.svelte";
import AccountsList from "../components/AccountsList.svelte";

const native = vi.hoisted(() => ({
  mailAccounts: vi.fn(),
  calendarAccounts: vi.fn(),
  mailRemove: vi.fn(),
  calendarRemove: vi.fn(),
  builtIn: vi.fn(),
  signIn: vi.fn(),
  discard: vi.fn(),
  cancel: vi.fn(),
  test: vi.fn(),
  add: vi.fn(),
  addCalendar: vi.fn(),
  signInAgain: vi.fn(),
  update: vi.fn(),
  renewCalendar: vi.fn(),
  refused: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.mailAccounts,
    calendarAccounts: native.calendarAccounts,
    mailRemoveAccount: native.mailRemove,
    calendarRemoveAccount: native.calendarRemove,
    oauthBuiltinProviders: native.builtIn,
    oauthSignIn: native.signIn,
    oauthDiscardGrant: native.discard,
    oauthCancelSignIn: native.cancel,
    mailTestAccount: native.test,
    mailAddAccount: native.add,
    calendarAddOauthAccount: native.addCalendar,
    oauthSignInAgain: native.signInAgain,
    mailUpdateAccount: native.update,
    calendarSignInAgain: native.renewCalendar,
    calendarSignInFailed: native.refused,
  });
});

const ok = <T>(data: T) => ({ status: "ok" as const, data });

const mail = (id: string, email: string, over: Partial<MailAccountV1> = {}): MailAccountV1 => ({
  id,
  display_name: email.split("@")[0]!,
  email,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: email,
  colour: "#3366cc",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
  ...over,
});
const googleMail = (id = "m1", email = "me@gmail.com") =>
  mail(id, email, { oauth: { provider: "google", client_id: "c", tenant: null } });
const calendar = (
  id: string,
  kind: CalendarAccountV1["kind"],
  over: Partial<CalendarAccountV1> = {},
): CalendarAccountV1 => ({
  id,
  kind,
  name: id,
  server_url: "https://example.com/dav",
  username: null,
  oauth: null,
  ...over,
});
const googleCalendar = (id = "c1", username = "me@gmail.com") =>
  calendar(id, "google", {
    name: "Google Calendar",
    username,
    oauth: { client_id: "c", tenant: null },
  });

afterEach(async () => {
  resetBuiltInProviders();
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
  document.documentElement.dir = "ltr";
});

function everything() {
  native.mailAccounts.mockResolvedValue(
    ok([googleMail(), mail("m2", "me@company.example", { display_name: "Work mail" })]),
  );
  native.calendarAccounts.mockResolvedValue(
    ok([
      googleCalendar(),
      calendar("c2", "caldav", { name: "Team", username: "me" }),
      calendar("c3", "subscription", { name: "Holidays", server_url: "https://x.example/h.ics" }),
    ]),
  );
}

const accountRows = () => [...document.querySelectorAll<HTMLElement>(".entry[data-kind]")];
const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return [x, y, width, height].map((n) => Math.round(n * 10) / 10);
};

test("shows an Android-style plain list with Add account at the end; switches live in detail view", async () => {
  everything();
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  expect(accountRows().map((row) => row.dataset.kind)).toEqual([
    "google",
    "imap",
    "caldav",
    "feed",
  ]);
  // List rows have no switches — switches live inside the account's detail view.
  expect(document.querySelectorAll('[role="switch"]')).toHaveLength(0);
  await expect.element(page.getByRole("button", { name: "Add account" })).toBeVisible();

  // Open Google account detail view: both switches on.
  accountRows()[0]!.querySelector("button")!.click();
  await expect
    .element(page.getByRole("switch", { name: "Mail" }))
    .toHaveAttribute("aria-checked", "true");
  await expect
    .element(page.getByRole("switch", { name: "Calendar" }))
    .toHaveAttribute("aria-checked", "true");

  // Back returns to the list.
  await page.getByRole("button", { name: "Back" }).click();
  await expect.element(page.getByText("me@company.example")).toBeVisible();

  // Password IMAP detail view: Mail on, Calendar off and disabled.
  accountRows()[1]!.querySelector("button")!.click();
  await expect
    .element(page.getByRole("switch", { name: "Mail" }))
    .toHaveAttribute("aria-checked", "true");
  await expect.element(page.getByRole("switch", { name: "Calendar" })).toBeDisabled();
});

test("a named account shows name then address; one without a name shows the address once", async () => {
  native.mailAccounts.mockResolvedValue(
    ok([
      mail("m2", "me@company.example", { display_name: "Work mail" }),
      mail("m3", "bare@company.example", { display_name: "" }),
    ]),
  );
  native.calendarAccounts.mockResolvedValue(ok([]));
  render(AccountsList);
  await vi.waitFor(() => expect(accountRows()).toHaveLength(2));
  const lines = (row: HTMLElement) =>
    [...row.querySelectorAll(".who > *")].map((line) => line.textContent!.trim());
  const [named, bare] = accountRows().map(lines);
  expect(named![0]).toBe("Work mail");
  expect(named![1]).toContain("me@company.example");
  expect(bare![0]).toBe("bare@company.example");
  expect(bare![1]).not.toContain("bare@company.example");
});

test("the rows are separated by a thin line, not a gap: the second row has a 1px top border", async () => {
  everything();
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  const rows = accountRows();
  expect(getComputedStyle(rows[1]!).borderTopWidth).toBe("1px");
  expect(getComputedStyle(rows[1]!).borderTopStyle).toBe("solid");
  expect(getComputedStyle(rows[0]!).borderTopWidth).toBe("0px");
});

test("an empty list shows only the Add account row, and clicking it opens the form with Cancel", async () => {
  native.mailAccounts.mockResolvedValue(ok([]));
  native.calendarAccounts.mockResolvedValue(ok([]));
  native.builtIn.mockResolvedValue([]);
  render(AccountsList);
  await expect.element(page.getByRole("button", { name: "Add account" })).toBeVisible();
  expect(accountRows()).toHaveLength(0);
  await expect
    .element(page.getByRole("heading", { name: "Add an account" }))
    .not.toBeInTheDocument();

  await page.getByRole("button", { name: "Add account" }).click();
  await expect.element(page.getByRole("heading", { name: "Add an account" })).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect.element(page.getByRole("button", { name: "Add account" })).toBeVisible();
});

test("switching Mail off in detail view covers only the detail controls and confirms cleanly", async () => {
  everything();
  native.mailRemove.mockResolvedValue(ok(null));
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  accountRows()[0]!.querySelector("button")!.click();
  await expect.element(page.getByRole("switch", { name: "Mail" })).toBeVisible();

  const body = document.querySelector<HTMLElement>(".detail-body")!;
  const before = rect(body);
  (document.querySelector('[aria-label="Mail"]') as HTMLButtonElement).click();
  const question = page.getByRole("alertdialog");
  await expect.element(question).toBeVisible();
  expect(rect(body)).toEqual(before);

  await page.getByRole("button", { name: "Cancel" }).click();
  await expect.element(question).not.toBeInTheDocument();
  expect(native.mailRemove).not.toHaveBeenCalled();

  (document.querySelector('[aria-label="Mail"]') as HTMLButtonElement).click();
  native.mailAccounts.mockResolvedValue(ok([mail("m2", "me@company.example")]));
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
  await vi.waitFor(() => expect(native.mailRemove).toHaveBeenCalledExactlyOnceWith("m1"));
  expect(native.calendarRemove).not.toHaveBeenCalled();
});

test("removing a whole Google account removes mailbox then calendar and returns to list", async () => {
  everything();
  native.mailRemove.mockResolvedValue(ok(null));
  native.calendarRemove.mockResolvedValue(ok(null));
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  accountRows()[0]!.querySelector("button")!.click();
  await page.getByRole("button", { name: "Remove" }).click();
  await expect
    .element(page.getByText(/Its mail and calendar saved on this computer/u))
    .toBeVisible();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
  await vi.waitFor(() => expect(native.calendarRemove).toHaveBeenCalledExactlyOnceWith("c1"));
  expect(native.mailRemove).toHaveBeenCalledExactlyOnceWith("m1");
  expect(native.mailRemove.mock.invocationCallOrder[0]!).toBeLessThan(
    native.calendarRemove.mock.invocationCallOrder[0]!,
  );
});

test("switching Calendar on for a Google mailbox signs in again for the calendar alone", async () => {
  native.mailAccounts.mockResolvedValue(ok([googleMail()]));
  native.calendarAccounts.mockResolvedValue(ok([]));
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
  native.addCalendar.mockResolvedValue(ok(googleCalendar()));
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  accountRows()[0]!.querySelector("button")!.click();
  await expect.element(page.getByRole("switch", { name: "Calendar" })).toBeVisible();
  (document.querySelector('[aria-label="Calendar"]') as HTMLButtonElement).click();

  await expect.element(page.getByLabelText("Email address")).toHaveValue("me@gmail.com");
  await expect.element(page.getByLabelText("Email address")).toBeDisabled();
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["calendar"]),
  );
  await vi.waitFor(() => expect(native.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "Me"));
  await expect.element(page.getByText("Account added.")).toBeVisible();
});

test("an automatic Google add returns to the list with the new account and reloads it once", async () => {
  native.mailAccounts.mockResolvedValue(ok([]));
  native.calendarAccounts.mockResolvedValue(ok([]));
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
  native.add.mockResolvedValue(ok(googleMail()));
  native.addCalendar.mockResolvedValue(ok(googleCalendar()));
  render(AccountsList);
  await page.getByRole("button", { name: "Add account" }).click();
  await expect.element(page.getByRole("heading", { name: "Add an account" })).toBeVisible();
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  expect(native.mailAccounts).toHaveBeenCalledTimes(1);

  // After the sign-in the directory reads the accounts again, once.
  native.mailAccounts.mockResolvedValue(ok([googleMail()]));
  native.calendarAccounts.mockResolvedValue(ok([googleCalendar()]));
  await page.getByRole("button", { name: "Sign in with Google" }).click();

  // No Test connection or Add account click: the list comes back by itself.
  await expect.element(page.getByText("Account added.")).toBeVisible();
  await expect
    .element(page.getByRole("heading", { name: "Add an account" }))
    .not.toBeInTheDocument();
  await vi.waitFor(() => expect(accountRows().map((row) => row.dataset.kind)).toEqual(["google"]));
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  expect(native.add).toHaveBeenCalledTimes(1);
  expect(native.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "Me");
  expect(native.mailAccounts).toHaveBeenCalledTimes(2);
  expect(native.calendarAccounts).toHaveBeenCalledTimes(2);
});

test("long addresses stay inside the row without horizontal overflow in en, de and ru", async () => {
  native.mailAccounts.mockResolvedValue(
    ok([
      googleMail(
        "m1",
        "ein.sehr.sehr.langer.name.der.nicht.in.die.zeile.passt@beispiel-unternehmen.example",
      ),
    ]),
  );
  native.calendarAccounts.mockResolvedValue(ok([]));
  await page.viewport(520, 800);
  render(AccountsList);
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    await vi.waitFor(() => expect(accountRows()).toHaveLength(1));
    const list = document.querySelector<HTMLElement>(".list")!;
    const bounds = list.getBoundingClientRect();
    const rowBox = accountRows()[0]!.getBoundingClientRect();
    expect(rowBox.right, locale).toBeLessThanOrEqual(bounds.right + 1);
    expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(
      document.documentElement.clientWidth + 1,
    );
  }
});

// T-790 (DEC-085): an account's details have Sign in again beside Remove. It is
// locked, with the reason beside it, while native code reports the sign-in
// valid; it unlocks when the mailbox or the calendar sign-in failed, runs the
// provider's sign-in for both halves and locks again only when native code
// says the failure is gone. The wait and Cancel take the same place.
const signInAgainButton = () => page.getByRole("button", { name: "Sign in again to me@gmail.com" });
const grant = {
  handle: "h1",
  provider: "google" as const,
  client_id: "c",
  tenant: null,
  expires_in_secs: 600,
  account_email: "me@gmail.com",
};

async function openGoogle(failedMail: boolean, refused: string[] = []) {
  native.mailAccounts.mockResolvedValue(
    ok([{ ...googleMail("m1", "me@gmail.com"), sign_in_failed: failedMail }]),
  );
  native.calendarAccounts.mockResolvedValue(ok([googleCalendar()]));
  native.refused.mockResolvedValue(ok(refused));
  const screen = render(AccountsList);
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  accountRows()[0]!.querySelector("button")!.click();
  await expect.element(signInAgainButton()).toBeVisible();
  return screen;
}

test("a working account shows Sign in again locked, with the reason, beside Remove", async () => {
  await openGoogle(false);
  await expect.element(signInAgainButton()).toBeDisabled();
  await expect.element(page.getByText("Your sign-in is up to date.")).toBeVisible();
  await expect
    .element(signInAgainButton())
    .toHaveAccessibleDescription("Your sign-in is up to date.");
  // One row: Sign in again first, Remove at its end, same height.
  const sign = signInAgainButton().element().getBoundingClientRect();
  const remove = page.getByRole("button", { name: "Remove" }).element().getBoundingClientRect();
  expect(remove.y).toBe(sign.y);
  expect(remove.height).toBe(sign.height);
  expect(remove.x).toBeGreaterThan(sign.x);
  // Locked means locked: a click starts nothing.
  (signInAgainButton().element() as HTMLButtonElement).click();
  expect(native.signInAgain).not.toHaveBeenCalled();
});

test("a failed mail sign-in unlocks it; signing in renews mail and calendar and locks it again", async () => {
  await openGoogle(true);
  await expect.element(signInAgainButton()).toBeEnabled();
  await expect.element(page.getByText("Sign-in failed")).toBeVisible();
  native.signInAgain.mockResolvedValue(ok(grant));
  native.update.mockResolvedValue(ok(googleMail("m1", "me@gmail.com")));
  native.renewCalendar.mockResolvedValue(ok(googleCalendar()));
  // Native code now reports the sign-in valid.
  native.mailAccounts.mockResolvedValue(ok([googleMail("m1", "me@gmail.com")]));
  await signInAgainButton().click();
  await vi.waitFor(() =>
    expect(native.signInAgain).toHaveBeenCalledExactlyOnceWith("m1", "google", "c", null, [
      "mail",
      "calendar",
    ]),
  );
  await vi.waitFor(() =>
    expect(native.update).toHaveBeenCalledWith(
      expect.objectContaining({ id: "m1", password: null, oauth_grant: "h1" }),
    ),
  );
  expect(native.renewCalendar).toHaveBeenCalledExactlyOnceWith("c1", "h1");
  await expect.element(page.getByText("Signed in again.")).toBeVisible();
  await expect.element(signInAgainButton()).toBeDisabled();
});

test("a refused calendar sign-in unlocks it too", async () => {
  await openGoogle(false, ["c1"]);
  await expect.element(signInAgainButton()).toBeEnabled();
  await expect.element(page.getByText("Sign-in failed")).toBeVisible();
});

test("while the browser waits, the words and Cancel take the same place and nothing moves", async () => {
  await openGoogle(true);
  const actions = document.querySelector<HTMLElement>(".detail-actions")!;
  const removeButton = page.getByRole("button", { name: "Remove" }).element();
  const before = { actions: rect(actions), remove: rect(removeButton) };
  let finish!: (value: unknown) => void;
  native.signInAgain.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  await signInAgainButton().click();
  await expect.element(page.getByText("Waiting for the browser…")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Cancel sign-in" })).toBeVisible();
  await expect.element(signInAgainButton()).toBeDisabled();
  expect(rect(actions)).toEqual(before.actions);
  expect(rect(removeButton)).toEqual(before.remove);
  await page.getByRole("button", { name: "Cancel sign-in" }).click();
  expect(native.cancel).toHaveBeenCalledOnce();
  finish({ status: "error", error: "cancelled" });
  await expect.element(page.getByText("Sign-in failed")).toBeVisible();
  await expect.element(signInAgainButton()).toBeEnabled();
  expect(native.update).not.toHaveBeenCalled();
});

test("a password account whose sign-in failed asks for its password; a feed has no sign-in", async () => {
  native.mailAccounts.mockResolvedValue(
    ok([mail("m2", "me@company.example", { display_name: "Work mail", sign_in_failed: true })]),
  );
  native.calendarAccounts.mockResolvedValue(
    ok([calendar("c3", "subscription", { name: "Holidays", server_url: "https://x.example/h" })]),
  );
  native.refused.mockResolvedValue(ok([]));
  const onpassword = vi.fn();
  render(AccountsList, { onpassword });
  await expect.element(page.getByText("me@company.example")).toBeVisible();
  accountRows()[0]!.querySelector("button")!.click();
  const button = page.getByRole("button", { name: "Sign in again to me@company.example" });
  await expect.element(button).toBeEnabled();
  await button.click();
  expect(onpassword).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ key: "m2", kind: "imap" }),
  );
  expect(native.signInAgain).not.toHaveBeenCalled();

  await page.getByRole("button", { name: "Back" }).click();
  accountRows()[1]!.querySelector("button")!.click();
  await expect.element(page.getByRole("button", { name: "Remove" })).toBeVisible();
  expect(page.getByRole("button", { name: /Sign in again/u }).elements()).toHaveLength(0);
});

test("a failed account's row carries the warning mark until the sign-in succeeds", async () => {
  native.mailAccounts.mockResolvedValue(
    ok([{ ...googleMail("m1", "me@gmail.com"), sign_in_failed: true }]),
  );
  native.calendarAccounts.mockResolvedValue(ok([]));
  native.refused.mockResolvedValue(ok([]));
  render(AccountsList);
  const mark = page.getByRole("button", { name: "me@gmail.com: Sign-in failed" });
  await expect.element(mark).toBeVisible();
  // The mark opens the account and lands on "Sign in again".
  await mark.click();
  await vi.waitFor(() => expect(document.activeElement).toBe(signInAgainButton().element()));
  native.signInAgain.mockResolvedValue(ok(grant));
  native.update.mockResolvedValue(ok(googleMail("m1", "me@gmail.com")));
  native.mailAccounts.mockResolvedValue(ok([googleMail("m1", "me@gmail.com")]));
  await signInAgainButton().click();
  await expect.element(signInAgainButton()).toBeDisabled();
  await page.getByRole("button", { name: "Back" }).click();
  await expect.element(page.getByText("me@gmail.com")).toBeVisible();
  await expect.element(mark).not.toBeInTheDocument();
});
