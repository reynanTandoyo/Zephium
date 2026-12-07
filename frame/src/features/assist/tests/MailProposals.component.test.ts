import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import * as m from "$shared/i18n/messages";
import type { AssistSession } from "../lib/assist-session.svelte";
import type { Reply as AssistReply } from "../lib/conversation";
import Reply from "../components/Reply.svelte";

const native = vi.hoisted(() => ({
  createTask: vi.fn(async () => "task-1"),
  createEvent: vi.fn(async () => true),
  openPage: vi.fn(async () => true),
  mailMove: vi.fn(async () => true),
  mailSetFlags: vi.fn(async () => true),
}));

vi.mock("$domain/resources", () => ({
  taskSession: () => ({ create: native.createTask }),
}));
vi.mock("$domain/calendar", () => ({
  calendar: {
    calendars: () => [{ id: "cal-1", read_only: false }],
    createEvent: native.createEvent,
  },
}));
vi.mock("$domain/surface", async (original) => {
  const actual = await original<typeof import("$domain/surface")>();
  return { ...actual, surface: { ...actual.surface, open: native.openPage } };
});
vi.mock("$shared/ipc/bindings", async (original) => {
  const actual = await original<typeof import("$shared/ipc/bindings")>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      mailMove: native.mailMove,
      mailSetFlags: native.mailSetFlags,
    },
  };
});

const EXTRACTED = JSON.stringify({
  tasks: [{ title: "Send Q4 budget", deadline: "2026-12-10" }],
  events: [{ title: "Budget sync", start: "2026-12-11T10:00:00", end: "2026-12-11T11:00:00" }],
});

function finished(text: string): AssistReply {
  return {
    kind: "reply",
    id: 1,
    state: "done",
    phase: null,
    blocks: [{ kind: "text", text, cites: [] }],
    cost: null,
    fault: null,
    inert: false,
  } as unknown as AssistReply;
}

function session(
  conversation = "c1",
  presets: Record<string, string> = { c1: "extract" },
  mailRefs: Record<string, Array<{ account: string; folder: string; uid: number }>> = {},
): AssistSession {
  return {
    profile: "prof-1",
    conversation: { id: conversation, title: null, messages: [], seq: 0 },
    mailPresets: presets,
    mailRefs,
    status: null,
    arrivals: {},
    styles: null,
    focus: () => {},
    cite: () => {},
    decide: () => {},
    resume: () => {},
    retry: () => {},
    toggleStyle: () => {},
    removeStyle: () => {},
    continueWork: () => {},
  } as unknown as AssistSession;
}

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  vi.clearAllMocks();
});

test("extract proposals render with confirmation buttons and create nothing without a click", async () => {
  render(Reply, {
    props: {
      reply: finished(EXTRACTED),
      session: session(),
      latest: true,
      onwork: () => {},
    },
  });

  await expect.element(page.getByText("Send Q4 budget", { exact: true })).toBeVisible();
  await expect
    .element(page.getByText("Budget sync (2026-12-11T10:00:00)", { exact: true }))
    .toBeVisible();

  // Nothing created automatically on render.
  expect(native.createTask).not.toHaveBeenCalled();
  expect(native.createEvent).not.toHaveBeenCalled();

  const addTaskBtn = page.getByRole("button", { name: m.assist_mail_add_task(), exact: true });
  await userEvent.click(addTaskBtn);
  expect(native.createTask).toHaveBeenCalledExactlyOnceWith({
    title: "Send Q4 budget",
    deadline: "2026-12-10",
  });
  await expect
    .element(page.getByRole("button", { name: m.assist_mail_task_added(), exact: true }))
    .toBeDisabled();

  const addEventBtn = page.getByRole("button", { name: m.assist_mail_add_event(), exact: true });
  await userEvent.click(addEventBtn);
  expect(native.createEvent).toHaveBeenCalledTimes(1);
  await expect
    .element(page.getByRole("button", { name: m.assist_mail_event_added(), exact: true }))
    .toBeDisabled();
});

test("suggest proposals render folder and rule actions and move nothing without a click", async () => {
  const suggested = JSON.stringify({
    folder: "Finance/Invoices",
    rule: { field: "from", value: "billing@vendor.test", folder: "Finance/Invoices" },
  });
  render(Reply, {
    props: {
      reply: finished(suggested),
      session: session(
        "c1",
        { c1: "suggest" },
        {
          c1: [{ account: "acc-1", folder: "INBOX", uid: 42 }],
        },
      ),
      latest: true,
      onwork: () => {},
    },
  });

  await expect
    .element(
      page.getByText(m.assist_mail_suggested_folder({ folder: "Finance/Invoices" }), {
        exact: true,
      }),
    )
    .toBeVisible();
  await expect
    .element(
      page.getByText(
        m.assist_mail_suggested_rule({ field: "from", value: "billing@vendor.test" }),
        { exact: true },
      ),
    )
    .toBeVisible();

  expect(native.mailMove).not.toHaveBeenCalled();
  expect(native.openPage).not.toHaveBeenCalled();

  await userEvent.click(
    page.getByRole("button", { name: m.assist_mail_move_message(), exact: true }),
  );
  expect(native.mailMove).toHaveBeenCalledExactlyOnceWith(
    "acc-1",
    "INBOX",
    [42],
    "Finance/Invoices",
  );
  await expect
    .element(page.getByRole("button", { name: m.assist_mail_moved_message(), exact: true }))
    .toBeDisabled();

  await userEvent.click(
    page.getByRole("button", { name: m.assist_mail_open_rule_editor(), exact: true }),
  );
  expect(native.openPage).toHaveBeenCalledExactlyOnceWith("settings");
});

test("sort_label checklist applies only checked items after Apply click", async () => {
  const sorted = JSON.stringify({
    items: [
      { uid: 10, label: "Invoice #1", folder: "Finance", flag: true },
      { uid: 11, label: "Newsletter", folder: "Archive", flag: false },
    ],
  });
  render(Reply, {
    props: {
      reply: finished(sorted),
      session: session(
        "c1",
        { c1: "sort_label" },
        {
          c1: [
            { account: "acc-1", folder: "INBOX", uid: 10 },
            { account: "acc-1", folder: "INBOX", uid: 11 },
          ],
        },
      ),
      latest: true,
      onwork: () => {},
    },
  });

  await expect
    .element(page.getByText("Invoice #1 -> Finance (Flag)", { exact: true }))
    .toBeVisible();
  await expect.element(page.getByText("Newsletter -> Archive", { exact: true })).toBeVisible();

  expect(native.mailMove).not.toHaveBeenCalled();
  expect(native.mailSetFlags).not.toHaveBeenCalled();

  const checkboxes = page.getByRole("checkbox");
  await userEvent.click(checkboxes.nth(1));

  await userEvent.click(
    page.getByRole("button", { name: m.assist_mail_apply_sort(), exact: true }),
  );
  expect(native.mailSetFlags).toHaveBeenCalledExactlyOnceWith(
    "acc-1",
    "INBOX",
    [10],
    "flagged",
    true,
  );
  expect(native.mailMove).toHaveBeenCalledExactlyOnceWith("acc-1", "INBOX", [10], "Finance");
  await expect
    .element(page.getByRole("button", { name: m.assist_mail_applied_sort(), exact: true }))
    .toBeDisabled();
});

test("find matches render as clickable items that open Mail on click", async () => {
  const found = JSON.stringify({
    matches: [{ uid: 10, subject: "Q4 Budget", reason: "Mentions deadline" }],
  });
  render(Reply, {
    props: {
      reply: finished(found),
      session: session(
        "c1",
        { c1: "find" },
        {
          c1: [{ account: "acc-1", folder: "INBOX", uid: 10 }],
        },
      ),
      latest: true,
      onwork: () => {},
    },
  });

  await expect
    .element(page.getByText("Q4 Budget — Mentions deadline", { exact: true }))
    .toBeVisible();
  expect(native.openPage).not.toHaveBeenCalled();

  await userEvent.click(
    page.getByRole("button", { name: m.assist_mail_open_message(), exact: true }),
  );
  expect(native.openPage).toHaveBeenCalledExactlyOnceWith("mail");
});
