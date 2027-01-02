import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import type { CalendarInvitationV1 } from "$shared/ipc/bindings";
import InvitationList from "../components/InvitationList.svelte";
import MailPage from "../components/MailPage.svelte";
import { account, body, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  parse: vi.fn(),
  accounts: vi.fn(),
  calendars: vi.fn(),
  respond: vi.fn(),
  applyCancel: vi.fn(),
  importPlain: vi.fn(),
  send: vi.fn(),
  mailAccounts: vi.fn(),
  mailFolders: vi.fn(),
  mailMessages: vi.fn(),
  mailMessage: vi.fn(),
  setFlags: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailInvitationParse: native.parse,
    calendarAccounts: native.accounts,
    calendarCalendars: native.calendars,
    calendarInvitationRespond: native.respond,
    calendarInvitationApplyCancel: native.applyCancel,
    calendarInvitationImport: native.importPlain,
    mailSend: native.send,
    mailAccounts: native.mailAccounts,
    mailFolders: native.mailFolders,
    mailMessages: native.mailMessages,
    mailMessage: native.mailMessage,
    mailSetFlags: native.setFlags,
  });
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
});

function invitation(over: Partial<CalendarInvitationV1> = {}): CalendarInvitationV1 {
  return {
    id: "inv-1",
    method: "request",
    uid: "u1",
    sequence: 0,
    recurrence_id: null,
    summary: "Quarterly planning",
    description: "",
    location: "Room 4",
    start: "2026-11-20T09:00:00",
    end: "2026-11-20T10:00:00",
    all_day: false,
    tzid: null,
    recurring: false,
    organizer: { email: "boss@example.com", name: "Boss", partstat: "accepted" },
    attendees: [
      {
        person: { email: "me@example.com", name: "Me", partstat: "needs_action" },
        role: "required",
        rsvp: true,
        is_you: true,
      },
      {
        person: { email: "ann@example.org", name: "Ann", partstat: "accepted" },
        role: "required",
        rsvp: true,
        is_you: false,
      },
      {
        person: { email: "bob@example.org", name: "Bob", partstat: "declined" },
        role: "optional",
        rsvp: true,
        is_you: false,
      },
    ],
    own_address: "me@example.com",
    is_organizer: false,
    can_respond: true,
    existing: null,
    suggested_calendar: "cal-1",
    sender_verified: false,
    ...over,
  };
}

const source = (from = "boss@example.com") => ({
  account: "acc-1",
  folder: "INBOX",
  uid: 7,
  part: 1,
  from: [{ name: "Boss", email: from }],
  messageId: "m7@example.com",
  own: ["me@example.com"],
  ownName: "Me",
});

const itip = {
  to: "boss@example.com",
  subject: "Accepted: Quarterly planning",
  body_text: "",
  ics: "BEGIN:VCALENDAR\r\nMETHOD:REPLY\r\nEND:VCALENDAR\r\n",
  content_type: "text/calendar; method=REPLY; charset=UTF-8",
  calendar_action: "created" as const,
};

function setup(inv = invitation(), withCalendars = true, extraAccounts: unknown[] = []) {
  native.parse.mockResolvedValue(ok(inv));
  native.accounts.mockResolvedValue(
    ok([
      { id: "dav", kind: "caldav", name: "Work", server_url: "", username: null },
      ...extraAccounts,
    ]),
  );
  native.calendars.mockResolvedValue(
    ok(
      withCalendars
        ? [
            {
              id: "cal-1",
              account_id: "dav",
              url: "",
              name: "Work calendar",
              color: null,
              read_only: false,
              visible: true,
            },
            {
              id: "cal-ro",
              account_id: "dav",
              url: "",
              name: "Read only",
              color: null,
              read_only: true,
              visible: true,
            },
          ]
        : [],
    ),
  );
}

test("the card shows what, when, where, who and the state of your own copy", async () => {
  setup(
    invitation({
      existing: {
        calendar_id: "cal-1",
        read_only: false,
        status: "confirmed",
        partstat: "accepted",
        freshness: "newer",
        same_organizer: true,
      },
    }),
  );
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.element(page.getByText("Updated invitation")).toBeVisible();
  await expect.element(page.getByText("Room 4")).toBeVisible();
  await expect.element(page.getByText("Boss", { exact: true })).toBeVisible();
  await expect
    .element(page.getByText("Already in your calendar; this message updates it"))
    .toBeVisible();
  await page.getByText("Attendees (3)").click();
  await expect.element(page.getByText("Ann", { exact: true })).toBeVisible();
  await expect.element(page.getByText("Declined", { exact: true })).toBeVisible();
  await expect.element(page.getByText("(you)")).toBeVisible();
  expect(native.parse).toHaveBeenCalledWith(
    {
      account: "acc-1",
      folder: "INBOX",
      uid: 7,
      part: 1,
    },
    ["me@example.com"],
    ["boss@example.com"],
  );
});

test("nothing is sent until Accept is pressed; then the calendar is answered and the reply is sent", async () => {
  setup();
  native.respond.mockResolvedValue(ok(itip));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByRole("button", { name: "Accept" })).toBeEnabled();
  expect(native.respond).not.toHaveBeenCalled();
  expect(native.send).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Accept" }).click();
  await expect
    .element(page.getByText("You accepted. The reply was sent to boss@example.com."))
    .toBeVisible();
  expect(native.respond).toHaveBeenCalledExactlyOnceWith("inv-1", "accept", "cal-1");
  const [account, draft] = native.send.mock.calls[0]!;
  expect(account).toBe("acc-1");
  expect(draft).toMatchObject({
    subject: "Accepted: Quarterly planning",
    calendar: { method: "REPLY" },
  });
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
});

test("a spoofed organizer shows the card read-only with a warning and no buttons", async () => {
  setup();
  render(InvitationList, { sources: [source("evil@example.net")] });
  await expect.element(page.getByRole("alert")).toHaveTextContent(/Not verified/u);
  await expect.element(page.getByRole("alert")).toHaveTextContent(/evil@example\.net/u);
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Decline" })).not.toBeInTheDocument();
  expect(native.respond).not.toHaveBeenCalled();
  expect(native.send).not.toHaveBeenCalled();
});

test("a Google group calendar invitation that Google signed can be answered (T-749)", async () => {
  setup(
    invitation({
      organizer: {
        email: "c_0123@group.calendar.google.com",
        name: "Appointments",
        partstat: "accepted",
      },
      sender_verified: true,
    }),
  );
  // Google sends it From the calendar owner's own address.
  render(InvitationList, { sources: [source("owner@gmail.com")] });
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Accept" })).toBeVisible();
  await expect.element(page.getByRole("alert")).not.toBeInTheDocument();
});

test("a Google group calendar invitation without Google's signature stays not verified", async () => {
  setup(
    invitation({
      organizer: {
        email: "c_0123@group.calendar.google.com",
        name: "Appointments",
        partstat: "accepted",
      },
    }),
  );
  render(InvitationList, { sources: [source("owner@gmail.com")] });
  await expect.element(page.getByRole("alert")).toHaveTextContent(/Not verified/u);
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
});

test("with no writable calendar, accepting is off and the card says why", async () => {
  setup(invitation(), false, [
    { id: "g", kind: "google", name: "G", server_url: "", username: null },
  ]);
  native.respond.mockResolvedValue(ok({ ...itip, subject: "Declined: Quarterly planning" }));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: false }));
  render(InvitationList, { sources: [source()] });
  await expect
    .element(
      page.getByText(
        /No calendar can store this event\. Add a calendar in Calendar to accept it\./u,
      ),
    )
    .toBeVisible();
  await expect.element(page.getByRole("button", { name: "Accept" })).toBeDisabled();
  await expect.element(page.getByRole("button", { name: "Tentative" })).toBeDisabled();
  await page.getByRole("button", { name: "Decline" }).click();
  await expect.element(page.getByText(/You declined/u)).toBeVisible();
  expect(native.respond).toHaveBeenCalledWith("inv-1", "decline", null);
});

test("a reply that cannot be sent says so and can be sent again", async () => {
  setup();
  native.respond.mockResolvedValue(ok(itip));
  native.send.mockResolvedValueOnce(failed("offline"));
  native.send.mockResolvedValueOnce(ok({ sent: true, saved_copy: true }));
  render(InvitationList, { sources: [source()] });
  await page.getByRole("button", { name: "Accept" }).click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent(/Your calendar was updated, but the reply was not sent/u);
  await page.getByRole("button", { name: "Send reply again" }).click();
  await expect.element(page.getByText(/You accepted/u)).toBeVisible();
  expect(native.respond).toHaveBeenCalledTimes(1);
  expect(native.send).toHaveBeenCalledTimes(2);
});

test("a calendar refusal is shown and nothing is sent", async () => {
  setup();
  native.respond.mockResolvedValue(failed("read_only"));
  render(InvitationList, { sources: [source()] });
  await page.getByRole("button", { name: "Accept" }).click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent(/could not be updated \(read_only\)\. This calendar is read-only\./u);
  expect(native.send).not.toHaveBeenCalled();
});

test("a refused calendar change names its cause in words (T-748)", async () => {
  setup();
  native.respond.mockResolvedValue(failed("invalid_input"));
  render(InvitationList, { sources: [source()] });
  await page.getByRole("button", { name: "Accept" }).click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent(/could not be updated \(invalid_input\)\. The input is not valid/u);
  expect(native.send).not.toHaveBeenCalled();
});

test("a cancellation is applied only on request, and the result is told", async () => {
  setup(invitation({ method: "cancel", can_respond: false }));
  native.applyCancel.mockResolvedValue(ok("cancelled"));
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByText("Meeting cancelled", { exact: true })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
  expect(native.applyCancel).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Apply cancellation" }).click();
  await expect.element(page.getByText("Marked as cancelled in your calendar.")).toBeVisible();
  expect(native.applyCancel).toHaveBeenCalledWith("inv-1");
});

test("a reply that carries no times shows no When line (T-1167)", async () => {
  const none = "1970-01-01T00:00:00Z";
  setup(invitation({ method: "reply", can_respond: false, start: none, end: none }));
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByText("Room 4")).toBeVisible();
  await expect.element(page.getByText("Where", { exact: true })).toBeVisible();
  await expect.element(page.getByText("When", { exact: true })).not.toBeInTheDocument();
  await expect.element(page.getByText(/1970/u)).not.toBeInTheDocument();
});

test("a copy that was cancelled, an older invitation and an unreadable part are told plainly", async () => {
  setup(
    invitation({
      existing: {
        calendar_id: "cal-1",
        read_only: false,
        status: "cancelled",
        partstat: null,
        freshness: "same",
        same_organizer: true,
      },
    }),
  );
  const first = await render(InvitationList, { sources: [source()] });
  await expect.element(page.getByText("Cancelled in your calendar")).toBeVisible();
  await first.unmount();

  setup(
    invitation({
      existing: {
        calendar_id: "cal-1",
        read_only: false,
        status: "confirmed",
        partstat: null,
        freshness: "older",
        same_organizer: true,
      },
    }),
  );
  const second = await render(InvitationList, { sources: [source()] });
  await expect
    .element(page.getByText("Your calendar has a newer version than this message"))
    .toBeVisible();
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
  await second.unmount();

  native.parse.mockResolvedValue(failed("invalid_input"));
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByText("This calendar invitation could not be read.")).toBeVisible();
});

test("a message with an invitation part shows the card above its body", async () => {
  setup();
  const header = message(1, { from: [{ name: "Boss", email: "boss@example.com" }] });
  native.mailAccounts.mockResolvedValue(ok([account]));
  native.mailFolders.mockResolvedValue(ok(folders));
  native.mailMessages.mockResolvedValue(pageOf([header]));
  native.mailMessage.mockResolvedValue(
    ok(
      body(header, {
        invitations: [{ part: 1, method: "REQUEST", filename: "invite.ics", size: 120 }],
      }),
    ),
  );
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  expect(native.parse).toHaveBeenCalledWith(
    { account: "acc-1", folder: "INBOX", uid: 1, part: 1 },
    expect.any(Array),
    expect.any(Array),
  );
  expect(native.parse).toHaveBeenCalledWith(
    {
      account: "acc-1",
      folder: "INBOX",
      uid: 1,
      part: 1,
    },
    ["me@example.com"],
    ["boss@example.com"],
  );
});

test("a message with two events shows two cards", async () => {
  setup();
  native.parse
    .mockResolvedValueOnce(
      ok(invitation({ id: "inv-1", uid: "u1", summary: "Quarterly planning" })),
    )
    .mockResolvedValueOnce(ok(invitation({ id: "inv-2", uid: "u2", summary: "Budget review" })));
  const header = message(1, { from: [{ name: "Boss", email: "boss@example.com" }] });
  native.mailAccounts.mockResolvedValue(ok([account]));
  native.mailFolders.mockResolvedValue(ok(folders));
  native.mailMessages.mockResolvedValue(pageOf([header]));
  native.mailMessage.mockResolvedValue(
    ok(
      body(header, {
        invitations: [
          { part: 1, method: "REQUEST", filename: "a.ics", size: 120 },
          { part: 2, method: "REQUEST", filename: "b.ics", size: 120 },
        ],
      }),
    ),
  );
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.element(page.getByRole("heading", { name: "Budget review" })).toBeVisible();
  expect(native.parse).toHaveBeenCalledWith(
    { account: "acc-1", folder: "INBOX", uid: 1, part: 1 },
    expect.any(Array),
    expect.any(Array),
  );
  expect(native.parse).toHaveBeenCalledWith(
    { account: "acc-1", folder: "INBOX", uid: 1, part: 2 },
    expect.any(Array),
    expect.any(Array),
  );
});

test("the same event as a calendar part and an attachment shows one card", async () => {
  setup();
  native.parse
    .mockResolvedValueOnce(
      ok(invitation({ id: "inv-1", uid: "u1", summary: "Quarterly planning" })),
    )
    .mockResolvedValueOnce(
      ok(invitation({ id: "inv-2", uid: "u1", summary: "Quarterly planning" })),
    );
  const header = message(1, { from: [{ name: "Boss", email: "boss@example.com" }] });
  native.mailAccounts.mockResolvedValue(ok([account]));
  native.mailFolders.mockResolvedValue(ok(folders));
  native.mailMessages.mockResolvedValue(pageOf([header]));
  native.mailMessage.mockResolvedValue(
    ok(
      body(header, {
        invitations: [
          { part: 1, method: "REQUEST", filename: "a.ics", size: 120 },
          { part: 2, method: null, filename: "invite.ics", size: 120 },
        ],
      }),
    ),
  );
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.poll(() => document.querySelectorAll("h3, h4").length).toBeGreaterThanOrEqual(0);
  await expect(page.getByRole("heading", { name: "Quarterly planning" }).elements()).toHaveLength(
    1,
  );
});

test("an alias is passed as an own address", async () => {
  setup();
  const header = message(1, { from: [{ name: "Boss", email: "boss@example.com" }] });
  native.mailAccounts.mockResolvedValue(ok([{ ...account, aliases: ["team@example.com"] }]));
  native.mailFolders.mockResolvedValue(ok(folders));
  native.mailMessages.mockResolvedValue(pageOf([header]));
  native.mailMessage.mockResolvedValue(
    ok(
      body(header, {
        invitations: [{ part: 1, method: "REQUEST", filename: "invite.ics", size: 120 }],
      }),
    ),
  );
  native.setFlags.mockResolvedValue(ok(null));
  render(MailPage);
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  expect(native.parse).toHaveBeenCalledWith(
    { account: "acc-1", folder: "INBOX", uid: 1, part: 1 },
    ["me@example.com", "team@example.com"],
    ["boss@example.com"],
  );
});

const plain = (over: Partial<CalendarInvitationV1> = {}) =>
  invitation({
    method: "publish",
    events: 1,
    organizer: null,
    attendees: [],
    own_address: null,
    can_respond: false,
    ...over,
  });

test("a plain appointment shows title, time and place with one button that adds it", async () => {
  setup(plain());
  native.importPlain.mockResolvedValue(ok({ added: 1, skipped: 0 }));
  render(InvitationList, { sources: [source("noreply@example.net")] });
  await expect.element(page.getByRole("heading", { name: "Quarterly planning" })).toBeVisible();
  await expect.element(page.getByText("Appointment", { exact: true })).toBeVisible();
  await expect.element(page.getByText("Room 4")).toBeVisible();
  await expect.element(page.getByText(/2026/u)).toBeVisible();
  await expect.element(page.getByRole("alert")).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Accept" })).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Decline" })).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Add to calendar" }).click();
  await expect.element(page.getByText("Added to your calendar")).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Add to calendar" }))
    .not.toBeInTheDocument();
  expect(native.importPlain).toHaveBeenCalledExactlyOnceWith("inv-1", "cal-1");
  expect(native.send).not.toHaveBeenCalled();
});

test("a file with several appointments says how many", async () => {
  setup(plain({ events: 3 }));
  native.importPlain.mockResolvedValue(ok({ added: 2, skipped: 1 }));
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByRole("heading", { name: "3 appointments" })).toBeVisible();
  await page.getByRole("button", { name: "Add to calendar" }).click();
  await expect.element(page.getByText("Imported: 2 · Skipped: 1")).toBeVisible();
});

test("an appointment already in the calendar says so and has no button", async () => {
  setup(
    plain({
      existing: {
        calendar_id: "cal-1",
        read_only: false,
        status: "confirmed",
        partstat: null,
        freshness: "same",
        same_organizer: false,
      },
    }),
  );
  render(InvitationList, { sources: [source()] });
  await expect.element(page.getByText(/Already in your calendar/u)).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Add to calendar" }))
    .not.toBeInTheDocument();
});

test("a broken calendar file keeps its text", async () => {
  setup();
  native.parse.mockResolvedValue(failed("parse"));
  render(InvitationList, { sources: [source()] });
  await expect
    .element(page.getByText("This calendar invitation could not be read."))
    .toBeVisible();
});
