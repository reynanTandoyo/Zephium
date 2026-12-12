import { afterEach, expect, test, vi } from "vitest";
import type { CalendarAccountV1, MailAccountV1, OAuthGrantV1 } from "$shared/ipc/bindings";

// A new sign-in for an account that exists (T-779): the account's own client
// is used, the grant goes to mail_update_account and calendar_sign_in_again,
// and nothing is claimed before native code answers.
const host = vi.hoisted(() => ({
  off: new Set<string>(),
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
  update: vi.fn(),
  calendarAgain: vi.fn(),
  mailAccounts: vi.fn(),
  calendarAccounts: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    oauthSignInAgain: host.signIn,
    oauthCancelSignIn: host.cancel,
    oauthDiscardGrant: host.discard,
    mailUpdateAccount: host.update,
    calendarSignInAgain: host.calendarAgain,
    mailAccounts: host.mailAccounts,
    calendarAccounts: host.calendarAccounts,
  });
});
vi.mock("$domain/preferences", () => ({
  preferences: { enabled: (feature: string) => !host.off.has(feature) },
}));

const { canSignInAgain, signInAgain, signingInAgain, withPartner } =
  await import("../sign-in-again.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });

const mail: MailAccountV1 = {
  id: "m1",
  display_name: "Me",
  email: "Me@Gmail.com",
  imap: { host: "imap.gmail.com", port: 993, security: "tls" },
  smtp: { host: "smtp.gmail.com", port: 465, security: "tls" },
  username: "me@gmail.com",
  colour: "#3366cc",
  signature: "Cheers",
  save_sent_copy: true,
  sign_in_failed: true,
  oauth: { provider: "google", client_id: "123-abc.apps.googleusercontent.com", tenant: null },
};
const password: MailAccountV1 = { ...mail, id: "m2", oauth: null, email: "me@example.com" };
const calendar: CalendarAccountV1 = {
  id: "c1",
  kind: "google",
  name: "Google Calendar",
  server_url: "https://www.googleapis.com/calendar/v3",
  username: "me@gmail.com",
  oauth: { client_id: "123-abc.apps.googleusercontent.com", tenant: null },
};
const grant = (email: string | null = "me@gmail.com"): OAuthGrantV1 => ({
  handle: "h1",
  provider: "google",
  client_id: "123-abc.apps.googleusercontent.com",
  tenant: null,
  expires_in_secs: 600,
  account_email: email,
});

afterEach(() => {
  host.off.clear();
  for (const mock of Object.values(host)) if (typeof mock === "function") mock.mockReset();
});

test("a Google mailbox signs in again with its own client and keeps everything else", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.update.mockReturnValue(ok({ ...mail, sign_in_failed: false }));
  const outcome = await signInAgain({ mail, calendar: null });
  expect(host.signIn).toHaveBeenCalledWith(
    "m1",
    "google",
    "123-abc.apps.googleusercontent.com",
    null,
    ["mail"],
  );
  expect(host.update).toHaveBeenCalledWith({
    id: "m1",
    display_name: "Me",
    email: "Me@Gmail.com",
    imap: mail.imap,
    smtp: mail.smtp,
    username: "me@gmail.com",
    colour: "#3366cc",
    signature: "Cheers",
    save_sent_copy: true,
    password: null,
    oauth_grant: "h1",
  });
  expect(outcome).toEqual({
    ok: true,
    mail: { ...mail, sign_in_failed: false },
    calendar: null,
    calendarFailure: null,
  });
  expect(host.discard).not.toHaveBeenCalled();
  expect(signingInAgain("m1")).toBe(false);
});

test("one sign-in renews the mailbox and its calendar", async () => {
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  const target = await withPartner({ mail, calendar: null });
  expect(target.calendar).toEqual(calendar);
  host.signIn.mockReturnValue(ok(grant()));
  host.update.mockReturnValue(ok(mail));
  host.calendarAgain.mockReturnValue(ok(calendar));
  const outcome = await signInAgain(target);
  expect(host.signIn.mock.calls[0]![4]).toEqual(["mail", "calendar"]);
  expect(host.calendarAgain).toHaveBeenCalledWith("c1", "h1");
  expect(outcome).toMatchObject({ ok: true, calendar, calendarFailure: null });
});

test("a calendar renewed alone uses the calendar's client; its mailbox is found too", async () => {
  host.mailAccounts.mockReturnValue(ok([mail, password]));
  expect(await withPartner({ mail: null, calendar })).toEqual({ mail, calendar });
  host.off.add("mail");
  expect(await withPartner({ mail: null, calendar })).toEqual({ mail: null, calendar });

  host.signIn.mockReturnValue(ok(grant()));
  host.calendarAgain.mockReturnValue(err("unauthorized"));
  const outcome = await signInAgain({ mail: null, calendar });
  expect(host.signIn).toHaveBeenCalledWith(
    "c1",
    "google",
    "123-abc.apps.googleusercontent.com",
    null,
    ["calendar"],
  );
  // Only the calendar was asked for: its refusal is the whole failure.
  expect(outcome).toEqual({ ok: false, failure: { side: "calendar", error: "unauthorized" } });
  expect(host.discard).toHaveBeenCalledWith("h1");
});

test("a sign-in as another address stores nothing and throws the grant away", async () => {
  host.signIn.mockReturnValue(ok(grant("someone@gmail.com")));
  const outcome = await signInAgain({ mail, calendar });
  expect(outcome).toEqual({
    ok: false,
    failure: { side: "mismatch", signedIn: "someone@gmail.com", expected: "Me@Gmail.com" },
  });
  expect(host.update).not.toHaveBeenCalled();
  expect(host.calendarAgain).not.toHaveBeenCalled();
  expect(host.discard).toHaveBeenCalledWith("h1");
});

test("a refused or cancelled sign-in changes nothing", async () => {
  host.signIn.mockReturnValueOnce(err("rejected"));
  expect(await signInAgain({ mail, calendar: null })).toEqual({
    ok: false,
    failure: { side: "sign_in", error: "rejected" },
  });
  host.signIn.mockReturnValueOnce(err("cancelled"));
  expect(await signInAgain({ mail, calendar: null })).toEqual({ ok: "cancelled" });
  host.signIn.mockReturnValueOnce(Promise.reject(new Error("no host")));
  expect(await signInAgain({ mail, calendar: null })).toEqual({
    ok: false,
    failure: { side: "sign_in", error: "unavailable" },
  });
  expect(host.update).not.toHaveBeenCalled();
});

test("a mailbox the server refuses to update reports why and spends nothing more", async () => {
  host.signIn.mockReturnValue(ok(grant(null)));
  host.update.mockReturnValue(err("invalid_input"));
  const outcome = await signInAgain({ mail, calendar });
  expect(outcome).toEqual({ ok: false, failure: { side: "mail", error: "invalid_input" } });
  expect(host.calendarAgain).not.toHaveBeenCalled();
  expect(host.discard).toHaveBeenCalledWith("h1");
});

test("a password account has no sign-in to renew; one sign-in per account at a time", async () => {
  expect(canSignInAgain({ mail: password, calendar: null })).toBe(false);
  expect(canSignInAgain({ mail, calendar: null })).toBe(true);
  expect(canSignInAgain({ mail: null, calendar: { ...calendar, kind: "caldav" } })).toBe(false);
  expect(await signInAgain({ mail: password, calendar: null })).toEqual({
    ok: false,
    failure: { side: "sign_in", error: "invalid_input" },
  });
  expect(host.signIn).not.toHaveBeenCalled();

  let finish!: (value: unknown) => void;
  host.signIn.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  const first = signInAgain({ mail, calendar: null });
  expect(signingInAgain("m1")).toBe(true);
  expect(await signInAgain({ mail, calendar: null })).toEqual({
    ok: false,
    failure: { side: "sign_in", error: "busy" },
  });
  finish({ status: "error", error: "cancelled" });
  expect(await first).toEqual({ ok: "cancelled" });
  expect(signingInAgain("m1")).toBe(false);
});
