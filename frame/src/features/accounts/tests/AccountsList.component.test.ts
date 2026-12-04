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

const rows = () => [...document.querySelectorAll<HTMLElement>(".entry")];
const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return [x, y, width, height].map((n) => Math.round(n * 10) / 10);
};

test("one Google account is one row with both switches on; the others stand alone", async () => {
  everything();
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com", { exact: false }).first()).toBeVisible();
  expect(rows().map((row) => row.dataset.kind)).toEqual(["google", "imap", "caldav", "feed"]);
  const [google, imap, caldav, feed] = rows();
  const state = (row: HTMLElement | undefined, name: string) => {
    const control = [...row!.querySelectorAll<HTMLButtonElement>('[role="switch"]')].find(
      (el) => el.getAttribute("aria-label") === name,
    )!;
    return [control.getAttribute("aria-checked"), control.disabled];
  };
  expect(state(google, "Mail")).toEqual(["true", false]);
  expect(state(google, "Calendar")).toEqual(["true", false]);
  // A password mailbox has no sign-in to reuse for a calendar; a CalDAV calendar has no mailbox.
  expect(state(imap, "Mail")).toEqual(["true", false]);
  expect(state(imap, "Calendar")).toEqual(["false", true]);
  expect(state(caldav, "Mail")).toEqual(["false", true]);
  expect(state(caldav, "Calendar")).toEqual(["true", false]);
  expect(state(feed, "Mail")).toEqual(["false", true]);
});

test("switching Mail off covers just that row with the question and nothing moves", async () => {
  everything();
  render(AccountsList);
  await expect.element(page.getByText("Work mail")).toBeVisible();
  const list = document.querySelector<HTMLElement>(".list")!;
  const before = rows().map(rect);
  const listBefore = rect(list);
  const mailSwitch = rows()[0]!.querySelector<HTMLButtonElement>('[aria-label="Mail"]')!;
  mailSwitch.click();
  const question = page.getByRole("alertdialog");
  await expect.element(question).toBeVisible();
  await expect.element(page.getByText(/Remove mail for me\?/u)).toBeVisible();
  // Every row and the list keep their rectangles; the question sits exactly on its row.
  expect(rows().map(rect)).toEqual(before);
  expect(rect(list)).toEqual(listBefore);
  expect(rect(document.querySelector(".confirm")!)).toEqual(before[0]);
  expect(native.mailRemove).not.toHaveBeenCalled();

  await page.getByRole("button", { name: "Cancel" }).click();
  await expect.element(question).not.toBeInTheDocument();
  // The switch went back to what is true: the mailbox is still there.
  await vi.waitFor(() =>
    expect(rows()[0]!.querySelector('[aria-label="Mail"]')!.getAttribute("aria-checked")).toBe(
      "true",
    ),
  );
  expect(rows().map(rect)).toEqual(before);
});

test("confirming Mail off removes only the mailbox; the calendar stays as its own account", async () => {
  everything();
  native.mailRemove.mockResolvedValue(ok(null));
  render(AccountsList);
  await expect.element(page.getByText("Work mail")).toBeVisible();
  rows()[0]!.querySelector<HTMLButtonElement>('[aria-label="Mail"]')!.click();
  native.mailAccounts.mockResolvedValue(ok([mail("m2", "me@company.example")]));
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
  await vi.waitFor(() => expect(native.mailRemove).toHaveBeenCalledExactlyOnceWith("m1"));
  expect(native.calendarRemove).not.toHaveBeenCalled();
  await vi.waitFor(() =>
    expect(rows().map((row) => row.dataset.kind)).toEqual(["imap", "google", "caldav", "feed"]),
  );
  // The Google calendar remains and can get its mailbox back.
  const google = rows()[1]!;
  expect(google.querySelector('[aria-label="Mail"]')!.getAttribute("aria-checked")).toBe("false");
  expect((google.querySelector('[aria-label="Mail"]') as HTMLButtonElement).disabled).toBe(false);
});

test("removing a whole Google account takes the mailbox and the calendar", async () => {
  everything();
  native.mailRemove.mockResolvedValue(ok(null));
  native.calendarRemove.mockResolvedValue(ok(null));
  render(AccountsList);
  await expect.element(page.getByText("Work mail")).toBeVisible();
  rows()[0]!.querySelector<HTMLButtonElement>("button:not([role=switch])")!.click();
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

test("a refused removal says so in a reserved line and the list keeps its rectangles", async () => {
  everything();
  native.mailRemove.mockResolvedValue({ status: "error" as const, error: "busy" });
  render(AccountsList);
  await expect.element(page.getByText("Work mail")).toBeVisible();
  const status = document.querySelector<HTMLElement>(".status")!;
  const before = [...rows().map(rect), rect(status), rect(document.querySelector(".footer")!)];
  rows()[1]!.querySelector<HTMLButtonElement>('[aria-label="Mail"]')!.click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remove" }).click();
  await expect.element(page.getByText(/That did not work/u)).toBeVisible();
  // The message fills a line that was already there: the Add button did not move.
  expect([...rows().map(rect), rect(status), rect(document.querySelector(".footer")!)]).toEqual(
    before,
  );
  expect(rows()[1]!.querySelector('[aria-label="Mail"]')!.getAttribute("aria-checked")).toBe(
    "true",
  );
});

test("Add account swaps the list for the shared form inside the same frame, and Cancel brings it back", async () => {
  everything();
  native.builtIn.mockResolvedValue([]);
  render(AccountsList);
  await expect.element(page.getByText("Work mail")).toBeVisible();
  const frame = document.querySelector<HTMLElement>(".accounts")!;
  const [x, y, width] = rect(frame);
  await page.getByRole("button", { name: "Add account" }).click();
  await expect.element(page.getByRole("heading", { name: "Add an account" })).toBeVisible();
  expect(rect(frame).slice(0, 3)).toEqual([x, y, width]);
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect.element(page.getByText("Work mail")).toBeVisible();
  expect(rect(frame).slice(0, 3)).toEqual([x, y, width]);
});

test("switching Calendar on for a Google mailbox signs in again for the calendar alone", async () => {
  native.mailAccounts.mockResolvedValue(ok([googleMail()]));
  native.calendarAccounts.mockResolvedValue(ok([]));
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue(
    ok({ handle: "h1", provider: "google", client_id: "", tenant: null, expires_in_secs: 600 }),
  );
  native.addCalendar.mockResolvedValue(ok(googleCalendar()));
  render(AccountsList);
  await expect.element(page.getByText("me@gmail.com", { exact: false }).first()).toBeVisible();
  rows()[0]!.querySelector<HTMLButtonElement>('[aria-label="Calendar"]')!.click();
  // The form adds only what is missing: its address is set, its switches are gone.
  await expect.element(page.getByLabelText("Email address")).toHaveValue("me@gmail.com");
  await expect.element(page.getByLabelText("Email address")).toBeDisabled();
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["calendar"]),
  );
  // No servers to test, no second mailbox: the grant goes straight to the calendar.
  await page.getByRole("button", { name: "Add account" }).click();
  await vi.waitFor(() =>
    expect(native.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "me@gmail.com"),
  );
  expect(native.add).not.toHaveBeenCalled();
  expect(native.test).not.toHaveBeenCalled();
  // Back on the list.
  await expect.element(page.getByText("Account added.")).toBeVisible();
});

test("an empty list opens the form at once, without a Cancel that leads nowhere", async () => {
  native.mailAccounts.mockResolvedValue(ok([]));
  native.calendarAccounts.mockResolvedValue(ok([]));
  native.builtIn.mockResolvedValue([]);
  render(AccountsList);
  await expect.element(page.getByRole("heading", { name: "Add an account" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Cancel" })).not.toBeInTheDocument();
});

test("long German and Russian words and a long account name stay inside the row and never move it", async () => {
  native.mailAccounts.mockResolvedValue(
    ok([
      googleMail(
        "m1",
        "ein.sehr.sehr.langer.name.der.nicht.in.die.zeile.passt@beispiel-unternehmen.example",
      ),
    ]),
  );
  native.calendarAccounts.mockResolvedValue(
    ok([
      googleCalendar(
        "c1",
        "ein.sehr.sehr.langer.name.der.nicht.in.die.zeile.passt@beispiel-unternehmen.example",
      ),
    ]),
  );
  await page.viewport(520, 800);
  render(AccountsList);
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    await vi.waitFor(() => expect(rows()).toHaveLength(1));
    const list = document.querySelector<HTMLElement>(".list")!;
    const before = rect(rows()[0]!);
    for (const el of rows()[0]!.querySelectorAll<HTMLElement>("*")) {
      const box = el.getBoundingClientRect();
      if (box.width === 0) continue;
      const bounds = list.getBoundingClientRect();
      expect(box.right, `${locale} ${el.className} right`).toBeLessThanOrEqual(bounds.right + 1);
      expect(box.left, `${locale} ${el.className} left`).toBeGreaterThanOrEqual(bounds.left - 1);
    }
    expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(
      document.documentElement.clientWidth + 1,
    );
    // The question covers the row exactly in every language and the row does not grow.
    rows()[0]!.querySelector<HTMLButtonElement>("button:not([role=switch])")!.click();
    await vi.waitFor(() => expect(document.querySelector(".confirm")).not.toBeNull());
    expect(rect(rows()[0]!), locale).toEqual(before);
    expect(rect(document.querySelector(".confirm")!), locale).toEqual(before);
    const confirm = document.querySelector<HTMLElement>(".confirm")!;
    for (const el of confirm.querySelectorAll<HTMLElement>("p, button")) {
      const box = el.getBoundingClientRect();
      expect(box.bottom, `${locale} confirm ${el.tagName}`).toBeLessThanOrEqual(
        confirm.getBoundingClientRect().bottom + 1,
      );
    }
    (confirm.querySelectorAll("button")[1] as HTMLButtonElement).click();
    await vi.waitFor(() => expect(document.querySelector(".confirm")).toBeNull());
  }
});
