import { afterEach, expect, test, vi } from "vitest";
import type { MailAccountV1 } from "$shared/ipc/bindings";

const account = (id = "a1"): MailAccountV1 => ({
  id,
  display_name: `Account ${id}`,
  email: `${id}@example.com`,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: `${id}@example.com`,
  colour: "#3366cc",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
});

const host = vi.hoisted(() => ({
  auto: vi.fn(),
  test: vi.fn(),
  add: vi.fn(),
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
  addCalendar: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAutoconfig: host.auto,
    mailTestAccount: host.test,
    mailAddAccount: host.add,
    oauthSignIn: host.signIn,
    oauthCancelSignIn: host.cancel,
    oauthDiscardGrant: host.discard,
    calendarAddOauthAccount: host.addCalendar,
  });
});

const { AccountSetup } = await import("../setup.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });
const endpoint = (name: string, port: number) => ({ host: name, port, security: "tls" as const });

afterEach(() => {
  host.auto.mockReset();
  host.test.mockReset();
  host.add.mockReset();
  host.signIn.mockReset();
  host.cancel.mockReset();
  host.discard.mockReset();
  host.addCalendar.mockReset();
});

const found = () =>
  ok({
    found: true,
    imap: endpoint("imap.example.com", 993),
    smtp: endpoint("smtp.example.com", 465),
    username: "me@example.com",
    provider: "Example",
    source: "ispdb" as const,
  });

test("detecting fills the servers from the lookup", async () => {
  host.auto.mockReturnValue(found());
  const setup = new AccountSetup();
  setup.email = "me@example.com";
  await setup.detect();
  expect(host.auto).toHaveBeenCalledWith("me@example.com");
  expect(setup.imap).toEqual({ host: "imap.example.com", port: "993", security: "tls" });
  expect(setup.smtp.host).toBe("smtp.example.com");
  expect(setup.manual).toBe(false);
  expect(setup.username).toBe("me@example.com");
});

test("an unknown domain or a failed lookup falls back to manual entry", async () => {
  host.auto.mockReturnValueOnce(
    ok({ found: false, imap: null, smtp: null, username: null, provider: null, source: null }),
  );
  const setup = new AccountSetup();
  setup.email = "me@corp.example";
  await setup.detect();
  expect(setup.manual).toBe(true);
  expect(setup.imap.host).toBe("imap.corp.example");
  host.auto.mockReturnValueOnce(err("offline"));
  await setup.detect();
  expect(setup.failure).toBe("offline");
  expect(setup.manual).toBe(true);
});

test("an invalid address is not looked up", async () => {
  const setup = new AccountSetup();
  setup.email = "nope";
  await setup.detect();
  expect(host.auto).not.toHaveBeenCalled();
});

test("adding needs a successful test of the current settings", async () => {
  host.auto.mockReturnValue(found());
  const setup = new AccountSetup();
  setup.email = "me@example.com";
  setup.password = "secret";
  await setup.detect();
  expect(setup.canAdd).toBe(false);
  host.test.mockReturnValueOnce(ok({ imap: null, smtp: "auth_failed" }));
  host.test.mockReturnValueOnce(ok({ imap: null, smtp: "auth_failed" }));
  await setup.runTest();
  expect(setup.test).toEqual({ imap: null, smtp: "auth_failed" });
  expect(setup.canAdd).toBe(false);
  host.test.mockReturnValueOnce(ok({ imap: null, smtp: null }));
  await setup.runTest();
  expect(setup.canAdd).toBe(true);
  setup.imap.host = "other.example.com";
  setup.touched();
  expect(setup.canAdd).toBe(false);
});

test("falls back to local-part username when full-address auth fails", async () => {
  host.auto.mockReturnValue(found());
  const setup = new AccountSetup();
  setup.email = "tandoyo@example.com";
  setup.password = "secret";
  await setup.detect();
  setup.username = "tandoyo@example.com";
  host.test
    .mockReturnValueOnce(ok({ imap: null, smtp: "auth_failed" }))
    .mockReturnValueOnce(ok({ imap: null, smtp: null }));
  await setup.runTest();
  expect(setup.username).toBe("tandoyo");
  expect(setup.test).toEqual({ imap: null, smtp: null });
  expect(setup.canAdd).toBe(true);
});

test("the password is sent once and cleared after submitting, success or not", async () => {
  host.auto.mockReturnValue(found());
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  const setup = new AccountSetup();
  setup.email = "me@example.com";
  setup.password = "secret";
  await setup.detect();
  await setup.runTest();
  const sent: string[] = [];
  host.add.mockImplementationOnce((request: { password: string }) => {
    sent.push(request.password);
    return err("credentials");
  });
  expect(await setup.add()).toBeNull();
  expect(sent).toEqual(["secret"]);
  expect(setup.password).toBe("");
  expect(setup.failure).toBe("credentials");
  expect(setup.passwordCleared).toBe(true);
  expect(setup.canAdd).toBe(false);

  setup.password = "secret2";
  await setup.runTest();
  host.add.mockReturnValueOnce(ok(account("a1")));
  expect((await setup.add())?.mail?.id).toBe("a1");
  expect(setup.password).toBe("");
  expect(setup.passwordCleared).toBe(false);
});

test("manual servers need a host and a valid port before they can be tested", () => {
  const setup = new AccountSetup();
  setup.email = "me@example.com";
  setup.password = "x";
  setup.enterManually();
  expect(setup.canTest).toBe(false);
  setup.imap = { host: "imap.example.com", port: "99999", security: "tls" };
  setup.smtp = { host: "smtp.example.com", port: "587", security: "start_tls" };
  expect(setup.canTest).toBe(false);
  setup.imap = { host: "imap.example.com", port: "993", security: "tls" };
  expect(setup.canTest).toBe(true);
});

test("disposing clears a typed password", () => {
  const setup = new AccountSetup();
  setup.password = "secret";
  setup.dispose();
  expect(setup.password).toBe("");
});

const grant = (over = {}) => ({
  handle: "h1",
  provider: "google" as const,
  client_id: "id.apps.googleusercontent.com",
  tenant: null,
  expires_in_secs: 600,
  ...over,
});

const calendarAccount = (over = {}) => ({
  id: "c1",
  kind: "google" as const,
  name: "me@gmail.com",
  server_url: "https://www.googleapis.com/calendar/v3",
  username: "me@gmail.com",
  oauth: { client_id: "id.apps.googleusercontent.com", tenant: null },
  ...over,
});

function google() {
  const setup = new AccountSetup();
  setup.email = "me@gmail.com";
  setup.chooseProvider("google");
  setup.clientId = " id.apps.googleusercontent.com ";
  return setup;
}

test("choosing a provider fixes its servers and needs no password", () => {
  const setup = new AccountSetup();
  setup.email = "me@outlook.com";
  expect(setup.canSignIn).toBe(false);
  setup.chooseProvider("microsoft");
  expect(setup.imap).toEqual({ host: "outlook.office365.com", port: "993", security: "tls" });
  expect(setup.smtp).toEqual({ host: "smtp.office365.com", port: "587", security: "start_tls" });
  expect(setup.serversReady).toBe(true);
  expect(setup.canSignIn).toBe(false);
  setup.clientId = "abc";
  expect(setup.canSignIn).toBe(true);
  // Signing in is not testing: there is no credential yet.
  expect(setup.canTest).toBe(false);
});

test("signing in sends the typed values, clears the secret at once, then tests with the grant", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  const setup = google();
  setup.clientSecret = "  s3cret  ";
  const done = setup.signIn();
  expect(setup.phase).toBe("signing_in");
  expect(setup.clientSecret).toBe("");
  await done;
  expect(host.signIn).toHaveBeenCalledExactlyOnceWith(
    "google",
    "id.apps.googleusercontent.com",
    null,
    "s3cret",
    ["mail", "calendar"],
  );
  expect(setup.secretCleared).toBe(true);
  expect(setup.grant?.handle).toBe("h1");
  expect(host.test.mock.calls[0]![0]).toMatchObject({
    email: "me@gmail.com",
    username: "me@gmail.com",
    password: "",
    oauth_grant: "h1",
  });
  expect(setup.canAdd).toBe(true);
});

test("a tenant goes to Microsoft only, and a secret to Google only", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "microsoft", tenant: "contoso" })));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  const setup = new AccountSetup();
  setup.email = "me@contoso.com";
  setup.chooseProvider("microsoft");
  setup.clientId = "abc";
  setup.tenant = " contoso ";
  setup.clientSecret = "ignored";
  await setup.signIn();
  expect(host.signIn).toHaveBeenCalledWith("microsoft", "abc", "contoso", null, [
    "mail",
    "calendar",
  ]);
});

test("the account is added with the grant and no password, and the grant is then spent", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  host.addCalendar.mockReturnValue(ok(calendarAccount()));
  const setup = google();
  await setup.signIn();
  expect((await setup.add())?.mail?.id).toBe("a1");
  expect(host.add.mock.calls[0]![0]).toMatchObject({ password: "", oauth_grant: "h1" });
  expect(setup.grant).toBeNull();
  expect(host.discard).not.toHaveBeenCalled();
});

test("a refused add spends the grant: signing in again is needed", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(err("busy"));
  const setup = google();
  await setup.signIn();
  expect(await setup.add()).toBeNull();
  expect(setup.failure).toBe("busy");
  expect(setup.grant).toBeNull();
  expect(setup.canTest).toBe(false);
});

test("giving up in the browser is not an error; a refusal is", async () => {
  host.signIn.mockReturnValueOnce(err("cancelled"));
  const setup = google();
  await setup.signIn();
  expect(setup.oauthFailure).toBeNull();
  expect(setup.phase).toBe("form");
  expect(setup.grant).toBeNull();
  host.signIn.mockReturnValueOnce(err("denied"));
  await setup.signIn();
  expect(setup.oauthFailure).toBe("denied");
  expect(host.test).not.toHaveBeenCalled();
});

test("cancelling asks the backend only while a sign-in waits", async () => {
  host.cancel.mockReturnValue(ok(null));
  let finish: (value: unknown) => void = () => {};
  host.signIn.mockReturnValue(new Promise((resolve) => (finish = resolve)));
  const setup = google();
  setup.cancelSignIn();
  expect(host.cancel).not.toHaveBeenCalled();
  const done = setup.signIn();
  setup.cancelSignIn();
  expect(host.cancel).toHaveBeenCalledTimes(1);
  finish(err("cancelled"));
  await done;
  expect(setup.phase).toBe("form");
});

test("an unused grant is discarded when the provider changes or the form is left", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.discard.mockReturnValue(ok(null));
  const setup = google();
  await setup.signIn();
  setup.chooseProvider(null);
  expect(host.discard).toHaveBeenCalledExactlyOnceWith("h1");
  expect(setup.grant).toBeNull();
  expect(setup.oauthProvider).toBeNull();

  host.signIn.mockReturnValue(ok(grant({ handle: "h2" })));
  setup.chooseProvider("google");
  setup.clientId = "id";
  await setup.signIn();
  setup.dispose();
  expect(host.discard).toHaveBeenLastCalledWith("h2");
});

test("leaving the form during a sign-in cancels it and wipes the secret", () => {
  host.cancel.mockReturnValue(ok(null));
  host.signIn.mockReturnValue(new Promise(() => {}));
  const setup = google();
  setup.clientSecret = "s";
  void setup.signIn();
  setup.clientSecret = "typed-later";
  setup.dispose();
  expect(host.cancel).toHaveBeenCalledTimes(1);
  expect(setup.clientSecret).toBe("");
});

// One sign-in, two accounts (T-234) ----------------------------------------------

test("one Google sign-in asks for mail and calendar once and adds both accounts from the same grant", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  host.addCalendar.mockReturnValue(ok(calendarAccount()));
  const setup = google();
  expect(setup.purposes).toEqual(["mail", "calendar"]);
  await setup.signIn();
  const added = await setup.add();
  expect(added).toEqual({
    mail: account("a1"),
    calendar: calendarAccount(),
    calendarFailure: null,
  });
  // Mail first, with the default display name as the calendar's name; both used handle h1.
  expect(host.add.mock.calls[0]![0]).toMatchObject({ oauth_grant: "h1" });
  expect(host.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "Me");
  expect(host.add.mock.invocationCallOrder[0]!).toBeLessThan(
    host.addCalendar.mock.invocationCallOrder[0]!,
  );
  expect(setup.grant).toBeNull();
  expect(setup.partial).toBeNull();
  expect(host.discard).not.toHaveBeenCalled();
});

test("switching the calendar off asks for mail only and never touches the calendar", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  const setup = google();
  expect(setup.showCalendarSwitch).toBe(true);
  expect(setup.showMailSwitch).toBe(false);
  setup.setWantCalendar(false);
  expect(setup.purposes).toEqual(["mail"]);
  await setup.signIn();
  expect(host.signIn).toHaveBeenCalledWith("google", "id.apps.googleusercontent.com", null, null, [
    "mail",
  ]);
  expect((await setup.add())?.mail?.id).toBe("a1");
  expect(host.addCalendar).not.toHaveBeenCalled();
});

test("a password mailbox never offers or adds a calendar", async () => {
  host.auto.mockReturnValue(found());
  const setup = new AccountSetup();
  setup.email = "me@example.com";
  expect(setup.calendarOn).toBe(false);
  expect(setup.showCalendarSwitch).toBe(false);
  expect(setup.purposes).toEqual(["mail"]);
});

test("the calendar failing after the mailbox was stored keeps the mailbox, says so and frees the grant", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  host.addCalendar.mockReturnValue(err("unsupported"));
  host.discard.mockReturnValue(ok(null));
  const setup = google();
  await setup.signIn();
  const added = await setup.add();
  expect(added).toEqual({ mail: account("a1"), calendar: null, calendarFailure: "unsupported" });
  expect(setup.calendarFailure).toBe("unsupported");
  expect(setup.partial).toEqual(added);
  expect(host.discard).toHaveBeenCalledExactlyOnceWith("h1");
  expect(setup.grant).toBeNull();
});

test("a refused mailbox frees the grant the calendar was still waiting for", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(err("busy"));
  host.discard.mockReturnValue(ok(null));
  const setup = google();
  await setup.signIn();
  expect(await setup.add()).toBeNull();
  expect(host.addCalendar).not.toHaveBeenCalled();
  expect(host.discard).toHaveBeenCalledExactlyOnceWith("h1");
  expect(setup.failure).toBe("busy");
});

test("Calendar's own form signs in for the calendar alone, needs no address and tests nothing", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.addCalendar.mockReturnValue(ok(calendarAccount()));
  const setup = new AccountSetup(0, { focus: "calendar", mail: false });
  // Starts on a provider: Calendar has no password sign-in.
  expect(setup.oauthProvider).toBe("google");
  expect(setup.mailOn).toBe(false);
  expect(setup.purposes).toEqual(["calendar"]);
  setup.clientId = "id.apps.googleusercontent.com";
  expect(setup.canSignIn).toBe(true);
  await setup.signIn();
  expect(host.signIn).toHaveBeenCalledWith("google", "id.apps.googleusercontent.com", null, null, [
    "calendar",
  ]);
  // No servers to test: the grant is enough.
  expect(host.test).not.toHaveBeenCalled();
  expect(setup.canAdd).toBe(true);
  const added = await setup.add();
  expect(added?.calendar?.id).toBe("c1");
  expect(added?.mail).toBeNull();
  expect(host.add).not.toHaveBeenCalled();
  expect(host.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", null);
});

test("a calendar-only sign-in that the backend refuses adds nothing and reports why", async () => {
  host.signIn.mockReturnValue(ok(grant()));
  host.addCalendar.mockReturnValue(err("network"));
  host.discard.mockReturnValue(ok(null));
  const setup = new AccountSetup(0, { focus: "calendar", mail: false });
  setup.clientId = "id";
  await setup.signIn();
  expect(await setup.add()).toBeNull();
  expect(setup.calendarFailure).toBe("network");
  expect(setup.partial).toBeNull();
  expect(host.discard).toHaveBeenCalledExactlyOnceWith("h1");
});

test("Calendar's form can also add the mailbox, and the last half left on cannot be turned off", async () => {
  const setup = new AccountSetup(0, { focus: "calendar" });
  expect(setup.showMailSwitch).toBe(true);
  expect(setup.showCalendarSwitch).toBe(false);
  expect(setup.purposes).toEqual(["mail", "calendar"]);
  setup.setWantMail(false);
  expect(setup.purposes).toEqual(["calendar"]);
  setup.setWantMail(true);
  const any = new AccountSetup(0, { focus: "any", provider: "microsoft" });
  expect(any.showMailSwitch && any.showCalendarSwitch).toBe(true);
  any.setWantCalendar(false);
  // Mail is the only half left: it stays on.
  any.setWantMail(false);
  expect(any.purposes).toEqual(["mail"]);
});

test("a locked setup adds only what is missing and keeps its switches hidden", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "microsoft" })));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  const setup = new AccountSetup(0, {
    focus: "any",
    provider: "microsoft",
    email: "me@outlook.com",
    mail: true,
    calendar: false,
    lock: true,
  });
  expect(setup.showMailSwitch || setup.showCalendarSwitch).toBe(false);
  expect(setup.purposes).toEqual(["mail"]);
  expect(setup.email).toBe("me@outlook.com");
  setup.clientId = "abc";
  await setup.signIn();
  await setup.add();
  expect(host.addCalendar).not.toHaveBeenCalled();
});

test("Google sign-in with matching account_email auto-adds mail once and defaults display name", async () => {
  host.signIn.mockReturnValue(
    ok(grant({ provider: "google", account_email: "reynan.tandoyo@gmail.com" })),
  );
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  const setup = new AccountSetup(0, { focus: "mail", calendar: false });
  setup.chooseProvider("google");
  setup.email = "reynan.tandoyo@gmail.com";
  setup.clientId = "id";
  await setup.signIn();
  expect(host.test).toHaveBeenCalledTimes(1);
  expect(host.add).toHaveBeenCalledTimes(1);
  expect(host.add.mock.calls[0]?.[0]?.display_name).toBe("Reynan Tandoyo");
  expect(setup.auto?.mail?.id).toBe("a1");
  expect(setup.auto?.calendar).toBeNull();
});

test("Google sign-in with mail and calendar on auto-adds both once", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: "me@gmail.com" })));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  host.add.mockReturnValue(ok(account("a1")));
  host.addCalendar.mockReturnValue(ok({ id: "c1", name: "Me", kind: "oauth", calendars: [] }));
  const setup = new AccountSetup(0, { focus: "mail", calendar: true });
  setup.chooseProvider("google");
  setup.email = "ME@GMAIL.COM";
  setup.clientId = "id";
  await setup.signIn();
  expect(host.add).toHaveBeenCalledTimes(1);
  expect(host.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "ME");
  expect(setup.auto?.mail?.id).toBe("a1");
  expect(setup.auto?.calendar?.id).toBe("c1");
});

test("calendar-only sign-in with account_email auto-adds calendar without testing mail", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: "me@gmail.com" })));
  host.addCalendar.mockReturnValue(ok({ id: "c1", name: "Me", kind: "oauth", calendars: [] }));
  const setup = new AccountSetup(0, { focus: "calendar", mail: false });
  setup.clientId = "id";
  await setup.signIn();
  expect(host.test).not.toHaveBeenCalled();
  expect(host.add).not.toHaveBeenCalled();
  expect(host.addCalendar).toHaveBeenCalledTimes(1);
  expect(setup.auto?.calendar?.id).toBe("c1");
});

test("auto-add keeps the grant and failure when test or add fails", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: "me@gmail.com" })));
  host.test.mockReturnValueOnce(ok({ imap: "auth_failed", smtp: null }));
  const setup = new AccountSetup(0, { focus: "mail", calendar: false });
  setup.chooseProvider("google");
  setup.email = "me@gmail.com";
  setup.clientId = "id";
  await setup.signIn();
  expect(host.add).not.toHaveBeenCalled();
  expect(setup.auto).toBeNull();
  expect(setup.grant).not.toBeNull();
  expect(setup.test?.imap).toBe("auth_failed");

  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: "me@gmail.com" })));
  host.test.mockReturnValueOnce(ok({ imap: null, smtp: null }));
  host.add.mockReturnValueOnce(err("network"));
  await setup.signIn();
  expect(setup.auto).toBeNull();
  expect(setup.failure).toBe("network");
  expect(setup.grant).not.toBeNull();
});

test("mismatched account_email discards the grant and adds nothing", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: "other@gmail.com" })));
  host.discard.mockReturnValue(ok(null));
  const setup = new AccountSetup(0, { focus: "mail", calendar: false });
  setup.chooseProvider("google");
  setup.email = "typed@gmail.com";
  setup.clientId = "id";
  await setup.signIn();
  expect(host.test).not.toHaveBeenCalled();
  expect(host.add).not.toHaveBeenCalled();
  expect(host.discard).toHaveBeenCalledExactlyOnceWith("h1");
  expect(setup.grant).toBeNull();
  expect(setup.auto).toBeNull();
  expect(setup.identityMismatch).toEqual({
    typed: "typed@gmail.com",
    signedIn: "other@gmail.com",
  });
});

test("missing account_email does not auto-add and password setup never auto-adds", async () => {
  host.signIn.mockReturnValue(ok(grant({ provider: "google", account_email: null })));
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  const setup = new AccountSetup(0, { focus: "mail", calendar: false });
  setup.chooseProvider("google");
  setup.email = "me@gmail.com";
  setup.clientId = "id";
  await setup.signIn();
  expect(host.test).toHaveBeenCalledTimes(1);
  expect(host.add).not.toHaveBeenCalled();
  expect(setup.auto).toBeNull();

  const pw = new AccountSetup();
  host.auto.mockReturnValue(found());
  pw.email = "me@example.com";
  pw.password = "secret";
  await pw.detect();
  await pw.runTest();
  expect(host.add).not.toHaveBeenCalled();
  expect(pw.auto).toBeNull();
});

test("a known address, in any case, blocks detecting, signing in, testing and adding, and says so", async () => {
  const known = ["Me@Example.com"];
  const setup = new AccountSetup(0, { known: () => known });
  setup.email = "  me@example.COM ";
  setup.password = "secret";
  setup.imap = { host: "imap.example.com", port: "993", security: "tls" };
  setup.smtp = { host: "smtp.example.com", port: "465", security: "tls" };
  expect(setup.alreadyAdded).toBe(true);
  expect(setup.canDetect).toBe(false);
  expect(setup.canTest).toBe(false);
  expect(setup.canAdd).toBe(false);
  await setup.detect();
  await setup.runTest();
  expect(await setup.add()).toBeNull();
  expect(host.auto).not.toHaveBeenCalled();
  expect(host.test).not.toHaveBeenCalled();
  expect(host.add).not.toHaveBeenCalled();

  const oauth = new AccountSetup(0, { focus: "mail", calendar: false, known: () => known });
  oauth.chooseProvider("google");
  oauth.clientId = "id";
  oauth.email = "ME@example.com";
  expect(oauth.alreadyAdded).toBe(true);
  expect(oauth.canSignIn).toBe(false);
  await oauth.signIn();
  expect(host.signIn).not.toHaveBeenCalled();
});

test("a tested form is blocked when its address turns out to be known", async () => {
  const known: string[] = [];
  host.auto.mockReturnValue(found());
  host.test.mockReturnValue(ok({ imap: null, smtp: null }));
  const setup = new AccountSetup(0, { known: () => known });
  setup.email = "me@example.com";
  setup.password = "secret";
  await setup.detect();
  await setup.runTest();
  expect(setup.alreadyAdded).toBe(false);
  expect(setup.canAdd).toBe(true);
  known.push("me@example.com");
  expect(setup.alreadyAdded).toBe(true);
  expect(setup.canAdd).toBe(false);
  expect(await setup.add()).toBeNull();
  expect(host.add).not.toHaveBeenCalled();
});

test("another address is not blocked by the known ones", async () => {
  host.auto.mockReturnValue(found());
  const setup = new AccountSetup(0, { known: () => ["someone.else@example.com"] });
  setup.email = "me@example.com";
  setup.password = "secret";
  expect(setup.alreadyAdded).toBe(false);
  expect(setup.canDetect).toBe(true);
  await setup.detect();
  expect(host.auto).toHaveBeenCalledWith("me@example.com");
  expect(setup.canTest).toBe(true);

  const oauth = new AccountSetup(0, { known: () => ["someone.else@example.com"] });
  oauth.chooseProvider("google");
  oauth.clientId = "id";
  oauth.email = "me@example.com";
  expect(oauth.canSignIn).toBe(true);
});

test("a calendar-only setup is not blocked by a known mail address", () => {
  const setup = new AccountSetup(0, {
    focus: "calendar",
    mail: false,
    email: "me@example.com",
    known: () => ["me@example.com"],
  });
  setup.clientId = "id.apps.googleusercontent.com";
  expect(setup.mailOn).toBe(false);
  expect(setup.alreadyAdded).toBe(false);
  expect(setup.canSignIn).toBe(true);
});
