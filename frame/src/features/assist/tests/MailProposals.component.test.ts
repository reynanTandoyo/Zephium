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
): AssistSession {
  return {
    profile: "prof-1",
    conversation: { id: conversation, title: null, messages: [], seq: 0 },
    mailPresets: presets,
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
