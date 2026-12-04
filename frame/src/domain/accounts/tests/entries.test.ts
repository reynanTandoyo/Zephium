import { expect, test } from "vitest";
import type { CalendarAccountV1, MailAccountV1 } from "$shared/ipc/bindings";
import { canAddCalendar, canAddMail, mergeAccounts } from "../entries";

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

const oauthMail = (id: string, email: string, provider: "google" | "microsoft") =>
  mail(id, email, { oauth: { provider, client_id: "client", tenant: null } });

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

test("a Google mailbox and the Google calendar of the same address are one entry", () => {
  const entries = mergeAccounts(
    [oauthMail("m1", "Me@Gmail.com", "google")],
    [calendar("c1", "google", { username: "me@gmail.com", name: "Google Calendar" })],
  );
  expect(entries).toHaveLength(1);
  expect(entries[0]).toMatchObject({
    key: "m1",
    kind: "google",
    provider: "google",
    address: "Me@Gmail.com",
  });
  expect(entries[0]!.mail?.id).toBe("m1");
  expect(entries[0]!.calendar?.id).toBe("c1");
});

test("an account never shows up twice: matching falls back to the calendar's name", () => {
  const entries = mergeAccounts(
    [oauthMail("m1", "me@outlook.com", "microsoft")],
    [calendar("c1", "microsoft", { name: "ME@outlook.com", username: null })],
  );
  expect(entries).toHaveLength(1);
  expect(entries[0]!.calendar?.id).toBe("c1");
});

test("another provider or another address is another entry", () => {
  const entries = mergeAccounts(
    [oauthMail("m1", "me@gmail.com", "google")],
    [
      calendar("c1", "microsoft", { username: "me@gmail.com" }),
      calendar("c2", "google", { username: "other@gmail.com" }),
    ],
  );
  expect(entries.map((entry) => entry.key)).toEqual(["m1", "c1", "c2"]);
  expect(entries[0]!.calendar).toBeNull();
});

test("one calendar belongs to one mailbox only", () => {
  const entries = mergeAccounts(
    [oauthMail("m1", "me@gmail.com", "google"), oauthMail("m2", "me@gmail.com", "google")],
    [calendar("c1", "google", { username: "me@gmail.com" })],
  );
  expect(entries.map((entry) => [entry.key, entry.calendar?.id ?? null])).toEqual([
    ["m1", "c1"],
    ["m2", null],
  ]);
});

test("a password mailbox, a CalDAV calendar and a feed each stand alone", () => {
  const entries = mergeAccounts(
    [mail("m1", "me@company.example")],
    [
      calendar("c1", "caldav", { username: "me", name: "Work" }),
      calendar("c2", "subscription", { name: "Holidays", server_url: "https://x.example/h.ics" }),
    ],
  );
  expect(entries.map((entry) => [entry.kind, entry.provider, entry.address])).toEqual([
    ["imap", null, "me@company.example"],
    ["caldav", null, "me"],
    ["feed", null, ""],
  ]);
});

test("a provider calendar with no mailbox beside it keeps its provider and address", () => {
  const [entry] = mergeAccounts(
    [],
    [calendar("c1", "google", { username: "me@gmail.com", name: "Google Calendar" })],
  );
  expect(entry).toMatchObject({ kind: "google", provider: "google", address: "me@gmail.com" });
  expect(entry!.mail).toBeNull();
});

test("a missing half can be switched on for a provider account only", () => {
  const [google, password, caldav, calendarOnly] = mergeAccounts(
    [oauthMail("m1", "me@gmail.com", "google"), mail("m2", "me@company.example")],
    [calendar("c1", "caldav"), calendar("c2", "microsoft", { username: "x@outlook.com" })],
  );
  // A Google mailbox without a calendar can get one.
  expect(canAddCalendar(google!)).toBe(true);
  expect(canAddMail(google!)).toBe(false);
  // A password mailbox has no sign-in to reuse; a CalDAV calendar has no mailbox to add.
  expect(canAddCalendar(password!)).toBe(false);
  expect(canAddMail(caldav!)).toBe(false);
  // A Microsoft calendar can get its mailbox.
  expect(canAddMail(calendarOnly!)).toBe(true);
});

test("nothing in, nothing out", () => {
  expect(mergeAccounts([], [])).toEqual([]);
});
