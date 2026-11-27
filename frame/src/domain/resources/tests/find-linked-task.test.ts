import { beforeEach, expect, test, vi } from "vitest";
import type { ResourceSummary } from "$shared/ipc/bindings";

const host = vi.hoisted(() => ({
  call: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ resourceCall: host.call });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    resourceChanged: {
      listen: async () => () => {},
    },
  },
}));

const { findLinkedTask } = await import("../tasks.svelte");

const profile = "00000000000000000000000001";

function row(id: string, url: string | null): ResourceSummary {
  return {
    id,
    revision: "1",
    title: "Standup",
    pinned: false,
    updated_at: "1",
    completed: false,
    due_date: null,
    due_time: null,
    status: "open",
    assignee: "user",
    origin: "user",
    context: url ? { url, title: "Standup" } : null,
    sort_key: null,
    work: null,
  };
}

function page(items: ResourceSummary[], next: string | null = null) {
  return {
    profile,
    response: {
      kind: "task_page" as const,
      metadata: [],
      lists: [],
      items,
      next,
      counts: { inbox: 0, today: 0, overdue: 0, upcoming: 0, all: 1, completed: 0, trash: 0 },
    },
  };
}

beforeEach(() => {
  host.call.mockReset();
});

test("finds the task whose link names the event", async () => {
  const target = "zephium:calendar/acc/work/standup";
  host.call.mockResolvedValueOnce(
    page([row("01", "zephium:calendar/acc/work/other"), row("02", target)]),
  );

  await expect(findLinkedTask(profile, target, "  Standup  ")).resolves.toEqual({
    ok: true,
    id: "02",
  });
  expect(host.call).toHaveBeenCalledWith(profile, {
    kind: "list_tasks",
    query: {
      list: null,
      view: "all",
      today: expect.any(String),
      search: "Standup",
      limit: 100,
      after: null,
    },
  });
});

test("answers none when no task links the event", async () => {
  host.call.mockResolvedValueOnce(page([row("01", null), row("02", "zephium:calendar/other")]));

  await expect(findLinkedTask(profile, "zephium:calendar/acc/work/standup", "Standup")).resolves.toEqual(
    { ok: true, id: null },
  );
});

test("a failed lookup is not an answer", async () => {
  host.call.mockResolvedValueOnce({
    profile,
    response: { kind: "error", error: "unavailable" },
  });

  await expect(findLinkedTask(profile, "zephium:calendar/acc/work/standup", "Standup")).resolves.toEqual(
    { ok: false },
  );
});

test("reads at most five pages", async () => {
  let cursor = 1;
  host.call.mockImplementation(async () => page([row(`0${cursor}`, null)], `cursor-${cursor++}`));

  await expect(findLinkedTask(profile, "zephium:calendar/acc/work/standup", "Standup")).resolves.toEqual(
    { ok: true, id: null },
  );
  expect(host.call).toHaveBeenCalledTimes(5);
});
