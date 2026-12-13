import { afterEach, expect, test, vi } from "vitest";
import type { CalendarAccountV1, MailAccountV1 } from "$shared/ipc/bindings";

const host = vi.hoisted(() => ({
  mailChanged: null as null | (() => void),
  calendarChanged: null as null | (() => void),
  off: new Set<string>(),
  mailAccounts: vi.fn(),
  calendarAccounts: vi.fn(),
  mailRemove: vi.fn(),
  calendarRemove: vi.fn(),
  signInFailed: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: host.mailAccounts,
    calendarAccounts: host.calendarAccounts,
    mailRemoveAccount: host.mailRemove,
    calendarRemoveAccount: host.calendarRemove,
    calendarSignInFailed: host.signInFailed,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    mailChanged: {
      listen: (listener: () => void) => {
        host.mailChanged = listener;
        return Promise.resolve(() => {
          host.mailChanged = null;
        });
      },
    },
    calendarChanged: {
      listen: (listener: () => void) => {
        host.calendarChanged = listener;
        return Promise.resolve(() => {
          host.calendarChanged = null;
        });
      },
    },
  },
}));
vi.mock("$domain/preferences", () => ({
  preferences: { enabled: (feature: string) => !host.off.has(feature) },
}));

const { AccountDirectory } = await import("../directory.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });

const mail: MailAccountV1 = {
  id: "m1",
  display_name: "Me",
  email: "me@gmail.com",
  imap: { host: "imap.gmail.com", port: 993, security: "tls" },
  smtp: { host: "smtp.gmail.com", port: 465, security: "tls" },
  username: "me@gmail.com",
  colour: "#3366cc",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
  oauth: { provider: "google", client_id: "c", tenant: null },
};
const calendar: CalendarAccountV1 = {
  id: "c1",
  kind: "google",
  name: "Google Calendar",
  server_url: "https://www.googleapis.com/calendar/v3",
  username: "me@gmail.com",
  oauth: { client_id: "c", tenant: null },
};

let directory: InstanceType<typeof AccountDirectory> | null = null;
afterEach(() => {
  directory?.dispose();
  directory = null;
  host.off.clear();
  for (const mock of [
    host.mailAccounts,
    host.calendarAccounts,
    host.mailRemove,
    host.calendarRemove,
    host.signInFailed,
  ])
    mock.mockReset();
});

async function started() {
  directory = new AccountDirectory();
  await directory.start();
  return directory;
}

test("reads both sides and shows one entry for one Google account", async () => {
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  const list = await started();
  expect(list.state).toBe("ready");
  expect(list.entries).toHaveLength(1);
  expect(list.entries[0]!.mail?.id).toBe("m1");
  expect(list.entries[0]!.calendar?.id).toBe("c1");
});

test("a feature that is off is not asked and shows nothing", async () => {
  host.off.add("calendar");
  host.mailAccounts.mockReturnValue(ok([mail]));
  const list = await started();
  expect(host.calendarAccounts).not.toHaveBeenCalled();
  expect(list.entries.map((entry) => entry.calendar)).toEqual([null]);
  expect(list.calendarFault).toBeNull();
});

test("one side failing keeps the other side's accounts and names the side", async () => {
  host.mailAccounts.mockReturnValue(err("private"));
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  const list = await started();
  expect(list.state).toBe("ready");
  expect(list.entries.map((entry) => entry.key)).toEqual(["c1"]);
  expect(list.mailFault).toEqual({ side: "mail", error: "private" });
  expect(list.calendarFault).toBeNull();
});

test("both sides failing on the first read is a failed page; a thrown command counts", async () => {
  host.mailAccounts.mockReturnValue(err("disabled"));
  host.calendarAccounts.mockRejectedValue(new Error("no host"));
  const list = await started();
  expect(list.state).toBe("failed");
  expect(list.calendarFault).toEqual({ side: "calendar", error: "unavailable" });
});

test("either side announcing a change reads again", async () => {
  host.mailAccounts.mockReturnValue(ok([]));
  host.calendarAccounts.mockReturnValue(ok([]));
  const list = await started();
  expect(list.entries).toEqual([]);
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  host.calendarChanged?.();
  await vi.waitFor(() => expect(list.entries).toHaveLength(1));
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.mailChanged?.();
  await vi.waitFor(() => expect(list.entries[0]!.mail?.id).toBe("m1"));
});

test("removing the mailbox leaves the calendar as its own entry, shown as native code now holds it", async () => {
  host.mailAccounts.mockReturnValueOnce(ok([mail])).mockReturnValue(ok([]));
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  host.mailRemove.mockReturnValue(ok(null));
  const list = await started();
  expect(await list.removeMail(list.entries[0]!)).toBe(true);
  expect(host.mailRemove).toHaveBeenCalledExactlyOnceWith("m1");
  expect(list.entries.map((entry) => [entry.key, entry.mail, entry.calendar?.id])).toEqual([
    ["c1", null, "c1"],
  ]);
  expect(list.changing).toBe(false);
  expect(list.changeFault).toBeNull();
});

test("a refused removal says so, changes nothing and reads the truth back", async () => {
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  host.calendarRemove.mockReturnValue(err("storage"));
  const list = await started();
  expect(await list.removeCalendar(list.entries[0]!)).toBe(false);
  expect(list.changeFault).toEqual({ side: "calendar", error: "storage" });
  expect(list.entries[0]!.calendar?.id).toBe("c1");
  expect(host.calendarAccounts).toHaveBeenCalledTimes(2);
});

test("only one change at a time, and nothing is removed that the entry does not have", async () => {
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.calendarAccounts.mockReturnValue(ok([]));
  let release!: (value: unknown) => void;
  host.mailRemove.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
  const list = await started();
  const entry = list.entries[0]!;
  const first = list.removeMail(entry);
  expect(list.changing).toBe(true);
  expect(await list.removeMail(entry)).toBe(false);
  expect(host.mailRemove).toHaveBeenCalledTimes(1);
  release({ status: "ok", data: null });
  await first;
  expect(await list.removeCalendar(entry)).toBe(false);
  expect(host.calendarRemove).not.toHaveBeenCalled();
});

test("disposing stops listening and drops the lists", async () => {
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.calendarAccounts.mockReturnValue(ok([]));
  const list = await started();
  list.dispose();
  expect(host.mailChanged).toBeNull();
  expect(host.calendarChanged).toBeNull();
  expect(list.entries).toEqual([]);
  expect(list.state).toBe("idle");
});

// T-790: Settings > Accounts offers Sign in again only when native code
// reports that the entry's mailbox or calendar sign-in failed.
test("an entry's sign-in failed when its mailbox says so or its calendar was refused", async () => {
  const other: CalendarAccountV1 = { ...calendar, id: "c2", username: "you@gmail.com" };
  host.mailAccounts.mockReturnValue(ok([mail]));
  host.calendarAccounts.mockReturnValue(ok([calendar, other]));
  host.signInFailed.mockReturnValue(ok([]));
  const list = await started();
  expect(list.entries.map((entry) => list.signInFailed(entry))).toEqual([false, false]);

  // The calendar of the Google entry was refused: the whole entry needs a new sign-in.
  host.signInFailed.mockReturnValue(ok(["c1"]));
  host.calendarChanged?.();
  await vi.waitFor(() => expect(list.refusedCalendars).toEqual(["c1"]));
  expect(list.entries.map((entry) => list.signInFailed(entry))).toEqual([true, false]);

  // The mailbox's own mark counts as well.
  host.signInFailed.mockReturnValue(ok([]));
  host.mailAccounts.mockReturnValue(ok([{ ...mail, sign_in_failed: true }]));
  host.mailChanged?.();
  await vi.waitFor(() => expect(list.entries[0]!.mail?.sign_in_failed).toBe(true));
  expect(list.signInFailed(list.entries[0]!)).toBe(true);
  expect(list.signInFailed(list.entries[1]!)).toBe(false);
});

test("a failed read of the sign-in marks keeps the last ones and is no fault", async () => {
  host.mailAccounts.mockReturnValue(ok([]));
  host.calendarAccounts.mockReturnValue(ok([calendar]));
  host.signInFailed.mockReturnValue(ok(["c1"]));
  const list = await started();
  expect(list.signInFailed(list.entries[0]!)).toBe(true);
  host.signInFailed.mockReturnValue(err("storage"));
  host.calendarChanged?.();
  await vi.waitFor(() => expect(host.signInFailed).toHaveBeenCalledTimes(2));
  // Let that read settle before looking.
  await new Promise((done) => setTimeout(done, 0));
  expect(list.refusedCalendars).toEqual(["c1"]);
  expect(list.calendarFault).toBeNull();
  expect(list.state).toBe("ready");
});

test("with Calendar off the sign-in marks are not asked and none are kept", async () => {
  host.off.add("calendar");
  host.mailAccounts.mockReturnValue(ok([mail]));
  const list = await started();
  expect(host.signInFailed).not.toHaveBeenCalled();
  expect(list.refusedCalendars).toEqual([]);
  expect(list.signInFailed(list.entries[0]!)).toBe(false);
});
