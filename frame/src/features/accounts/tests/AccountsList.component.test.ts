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
