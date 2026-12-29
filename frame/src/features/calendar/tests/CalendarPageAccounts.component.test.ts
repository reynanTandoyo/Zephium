// Accounts, their providers, and the calendars in the sidebar.
import { afterEach, beforeEach, expect, test, vi } from "vitest";

import "$styles/global.css";
import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";

import { err, native, ok } from "./calendar-native";
import { at, eventButton, occurrence, resetCalendar, setup, startServer } from "./calendar-page";

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});
vi.mock("$shared/ipc/bindings", async () => (await import("./calendar-native")).nativeBindings());
vi.mock("$domain/resources", async () => (await import("./calendar-native")).resources);
vi.mock("$domain/tabs", async () => (await import("./calendar-native")).profileTabs);

beforeEach(startServer);
afterEach(resetCalendar);

test("hidden calendars come from native, and a change event reloads them", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  native.server.events = native.server.events.filter((entry) => entry.uid !== "standup");
  emitNativeEvent("calendarChanged", { version: 1 });
  await expect.element(eventButton(screen, /Standup/u)).not.toBeInTheDocument();
});

test("the password is never shown back and is cleared when submitted", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  const screen = await setup();
  await screen.getByRole("button", { name: "Accounts" }).first().click();
  await screen.getByRole("button", { name: "Add account" }).click();
  await screen.getByRole("button", { name: "Add CalDAV account" }).click();
  await screen.getByLabelText("Email address or server address").fill("me@example.com");
  await screen.getByRole("button", { name: "Continue" }).click();

  const password = screen.getByLabelText("Password", { exact: true });
  await expect
    .element(screen.getByLabelText("Server address"))
    .toHaveValue("https://cal.example.com/dav");
  await expect.element(password).toHaveAttribute("type", "password");
  await password.fill("s3cret");
  await screen.getByRole("button", { name: "Sign in" }).click();

  await vi.waitFor(() => expect(native.addAccount).toHaveBeenCalledTimes(1));
  expect(native.addAccount).toHaveBeenCalledWith(
    "https://cal.example.com/dav",
    "me@example.com",
    "s3cret",
    null,
  );
  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent(/rejected the user name or password/u);
  await expect.element(password).toHaveValue("");
  expect(document.body.innerHTML).not.toContain("s3cret");
});

test("shows a way to add calendars when there are none", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  native.server.events = [];
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "No calendars yet" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "New event" }).first()).toBeDisabled();
});

async function openAccounts(screen: Awaited<ReturnType<typeof setup>>) {
  await screen.getByRole("button", { name: "Accounts" }).first().click();
}

// Calendar's "Add Google or Microsoft account" is the one shared account form. It
// starts on Google and also offers the mailbox; these tests follow the calendar
// half, so the mailbox switch goes off.
async function openProviderForm(screen: Awaited<ReturnType<typeof setup>>) {
  await openAccounts(screen);
  await screen.getByRole("button", { name: "Add account" }).click();
  await screen.getByRole("button", { name: "Add Google or Microsoft account" }).click();
  await screen.getByRole("switch", { name: "Also add my mail" }).click();
}

test("signs in with Google, clears the secret on submit and adds the account", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  const screen = await setup();
  await openProviderForm(screen);
  await expect.element(screen.getByText(/docs\/fork-oauth\.md/u)).toBeVisible();

  await screen.getByLabelText("Client ID").fill("client-123");
  const secret = screen.getByLabelText("Client secret (optional)");
  await expect.element(secret).toHaveAttribute("type", "password");
  await secret.fill("shh-secret");
  await screen.getByLabelText("Display name").fill("Gmail");
  await screen.getByRole("button", { name: "Sign in with Google" }).last().click();

  expect(native.signIn).toHaveBeenCalledWith("google", "client-123", null, "shh-secret", [
    "calendar",
  ]);
  await vi.waitFor(() => expect(native.addOauth).toHaveBeenCalledTimes(1));
  expect(native.addOauth).toHaveBeenCalledWith("grant-1", "Gmail");
  expect(document.body.innerHTML).not.toContain("shh-secret");
  // The panel closes and returns to the calendar grid.
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).toBeNull());
  expect(native.discard).not.toHaveBeenCalled();
});

test("a refused account keeps the form with its reason, secret cleared", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  native.addOauth.mockResolvedValue(err("unauthorized"));
  const screen = await setup();
  await openProviderForm(screen);
  await screen.getByLabelText("Client ID").fill("client-123");
  const secret = screen.getByLabelText("Client secret (optional)");
  await secret.fill("shh-secret");
  await screen.getByRole("button", { name: "Sign in with Google" }).last().click();

  await expect.element(screen.getByText(/The calendar could not be added/u)).toBeVisible();
  await expect.element(secret).toHaveValue("");
  await expect.element(screen.getByText(/cleared after it was sent/u)).toBeVisible();
});

test("Microsoft asks for a tenant, warns about single occurrences, and a cancelled sign-in says nothing", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  let release!: (value: unknown) => void;
  native.signIn.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
  const screen = await setup();
  await openProviderForm(screen);
  await screen.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(screen.getByLabelText("Tenant (optional)")).toBeVisible();
  await expect.element(screen.getByLabelText("Client secret (optional)")).not.toBeInTheDocument();
  await expect.element(screen.getByText(/one reminder per event/u)).toBeVisible();

  await screen.getByLabelText("Client ID").fill("ms-client");
  await screen.getByLabelText("Tenant (optional)").fill("organizations");
  await screen.getByRole("button", { name: "Sign in with Microsoft" }).last().click();
  await expect.element(screen.getByText("Waiting for the browser…")).toBeVisible();
  await screen.getByRole("button", { name: "Cancel sign-in" }).click();
  expect(native.cancel).toHaveBeenCalledTimes(1);
  release(err("cancelled" as never));

  expect(native.signIn).toHaveBeenCalledWith("microsoft", "ms-client", "organizations", null, [
    "calendar",
  ]);
  await expect.element(screen.getByLabelText("Client ID")).toBeVisible();
  await expect.element(screen.getByRole("alert")).not.toBeInTheDocument();
  expect(native.addOauth).not.toHaveBeenCalled();
});

test("the editor shows the one-reminder hint for Microsoft calendars and omits it for CalDAV", async () => {
  native.server.accounts = [
    {
      id: "a-ms",
      kind: "microsoft",
      name: "Work 365",
      server_url: "https://graph.microsoft.com/v1.0",
      username: "me@contoso.com",
      oauth: { client_id: "ms-client", tenant: "common" },
    },
    {
      id: "a-dav",
      kind: "caldav",
      name: "Personal",
      server_url: "https://cal.example.com/dav",
      username: "me@example.com",
      oauth: null,
    },
  ];
  native.server.calendars = [
    {
      id: "c-ms",
      account_id: "a-ms",
      url: "https://graph.microsoft.com/v1.0/me/calendars/c-ms",
      name: "Work 365",
      color: "#2255aa",
      read_only: false,
      visible: true,
    },
    {
      id: "c-dav",
      account_id: "a-dav",
      url: "https://cal.example.com/dav/personal",
      name: "Personal",
      color: "#aa5522",
      read_only: false,
      visible: true,
    },
  ];
  const screen = await setup();

  await screen.getByRole("button", { name: "New event" }).click();
  await expect
    .element(screen.getByText("Microsoft calendars keep one reminder per event."))
    .toBeVisible();

  await screen.getByRole("button", { name: "Calendar", exact: true }).click();
  await screen.getByRole("option", { name: "Personal" }).click();
  await expect
    .element(screen.getByText("Microsoft calendars keep one reminder per event."))
    .not.toBeInTheDocument();
});

test("editing all events of a Microsoft series locks times and repeat rule", async () => {
  native.update.mockResolvedValue(ok({ calendar_id: "c-ms", uid: "s1" }));
  native.server.accounts = [
    {
      id: "a-ms",
      kind: "microsoft",
      name: "Work 365",
      server_url: "https://graph.microsoft.com/v1.0",
      username: "me@contoso.com",
      oauth: { client_id: "ms-client", tenant: "common" },
    },
  ];
  native.server.calendars = [
    {
      id: "c-ms",
      account_id: "a-ms",
      url: "https://graph.microsoft.com/v1.0/me/calendars/c-ms",
      name: "Work 365",
      color: "#2255aa",
      read_only: false,
      visible: true,
    },
  ];
  native.server.events = [
    occurrence({
      calendar_id: "c-ms",
      uid: "s1",
      summary: "Weekly Sync",
      recurring: true,
      recurrence_id: at("10:00:00"),
      series_start: null,
      series_end: null,
      rrule: null,
      recurrence: null,
    }),
  ];
  const screen = await setup();

  await screen.getByRole("button", { name: /Weekly Sync/u }).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "All events" }).click();

  await expect.element(screen.getByLabelText("All day")).toBeDisabled();
  await expect.element(screen.getByLabelText("Start date")).toBeDisabled();
  await expect.element(screen.getByLabelText("Start time")).toBeDisabled();
  await expect.element(screen.getByLabelText("End date")).toBeDisabled();
  await expect.element(screen.getByLabelText("End time")).toBeDisabled();
  await expect.element(screen.getByLabelText("Repeat")).not.toBeInTheDocument();
  await expect
    .element(screen.getByText("The times and repeat rule of this series cannot be changed here."))
    .toBeVisible();

  await screen.getByLabelText("Title").fill("Weekly Sync Updated");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [, , sentDraft] = native.update.mock.calls[0] as [string, string, CalendarEventDraftV1];
  expect(sentDraft.summary).toBe("Weekly Sync Updated");
  expect(sentDraft.rrule).toBeNull();
  expect(sentDraft.recurrence).toBeNull();
});

test("a calendar gets its own name and colour from the sidebar (T-727)", async () => {
  native.setDisplay.mockImplementation(
    async (id: string, name: string | null, color: string | null) => {
      native.server.calendars = native.server.calendars.map((entry) =>
        entry.id === id ? { ...entry, name: name ?? "Work", color: color ?? "#3366ff" } : entry,
      );
      return ok(null);
    },
  );
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByLabelText("Name", { exact: true }).fill("Office");
  await look.getByRole("button", { name: "Colour", exact: true }).click();
  await look.getByRole("button", { name: "Basil", exact: true }).click();
  await look.getByRole("button", { name: "Save" }).click();
  await vi.waitFor(() =>
    expect(native.setDisplay).toHaveBeenCalledWith("work", "Office", "#0b8043"),
  );
  await expect.element(look).not.toBeInTheDocument();
  await expect
    .element(screen.getByRole("region", { name: "Calendars" }).getByText("Office"))
    .toBeVisible();

  await screen.getByRole("button", { name: "Name and colour of Office" }).click();
  await screen.getByRole("button", { name: "Use original" }).click();
  await vi.waitFor(() => expect(native.setDisplay).toHaveBeenLastCalledWith("work", null, null));
  await expect
    .element(screen.getByRole("button", { name: "Name and colour of Work" }))
    .toBeInTheDocument();
});

test("a refused name or colour stays in the editor with the reason (T-727)", async () => {
  native.setDisplay.mockResolvedValue(err("invalid_input"));
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByLabelText("Name", { exact: true }).fill("Office");
  await look.getByRole("button", { name: "Save" }).click();
  await expect.element(look.getByRole("alert")).toBeVisible();
  await expect.element(look).toBeVisible();
});

test("a calendar's panel imports and exports .ics files; a read-only one only exports (T-728)", async () => {
  native.importIcs.mockResolvedValue(ok({ added: 2, skipped: 1 }));
  native.exportIcs.mockResolvedValue(ok(true));
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await vi.waitFor(() => expect(native.importIcs).toHaveBeenCalledWith("work"));
  await expect.element(look.getByRole("status")).toHaveTextContent("Imported: 2 · Skipped: 1");
  await look.getByRole("button", { name: "Export as .ics file…" }).click();
  await vi.waitFor(() => expect(native.exportIcs).toHaveBeenCalledWith("work", "Work"));
  await expect.element(look.getByRole("status")).toHaveTextContent("Calendar exported.");

  // A cancelled dialog says nothing; a refused import shows its reason.
  native.importIcs.mockResolvedValueOnce(ok(null));
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await expect.element(look.getByRole("status")).not.toBeInTheDocument();
  native.importIcs.mockResolvedValueOnce(err("invalid_input"));
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await expect.element(look.getByRole("alert")).toBeVisible();

  await screen.getByRole("button", { name: "Name and colour of Holidays" }).click();
  const holidays = screen.getByRole("region", { name: "Holidays" });
  await expect
    .element(holidays.getByRole("button", { name: "Export as .ics file…" }))
    .toBeVisible();
  await expect
    .element(holidays.getByRole("button", { name: "Import .ics file…" }))
    .not.toBeInTheDocument();
});

test(".ics files dropped on the page are imported, other files are left alone (T-728)", async () => {
  native.importDropped.mockResolvedValue(ok({ added: 1, skipped: 0 }));
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  const drop = (paths: string[], target: Element) => {
    const box = target.getBoundingClientRect();
    window.dispatchEvent(
      new CustomEvent("zephium:work-paths-dropped", {
        detail: { paths, x: box.left + box.width / 2, y: box.top + box.height / 2 },
      }),
    );
  };
  const page = screen.container.querySelector("section.page")!;
  drop(["C:/files/notes.txt"], page);
  drop(["C:/files/team.ics", "C:/files/photo.png", "C:/files/more.ICS"], page);
  await vi.waitFor(() => expect(native.importDropped).toHaveBeenCalledTimes(2));
  expect(native.importDropped.mock.calls).toEqual([
    ["work", "C:/files/team.ics"],
    ["work", "C:/files/more.ICS"],
  ]);
  await expect
    .element(screen.getByRole("status").filter({ hasText: "Imported" }))
    .toHaveTextContent("Imported: 2 · Skipped: 0");
});
