import { afterEach, expect, test, vi } from "vitest";
import type { McpServerApprovalV1 } from "$shared/ipc/bindings";

const host = vi.hoisted(() => ({
  approvals: vi.fn(),
  decide: vi.fn(),
  undo: vi.fn(),
  activity: vi.fn(),
  changed: null as ((event: { payload: unknown }) => void) | null,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mcpServerApprovals: host.approvals,
    mcpServerDecide: host.decide,
    mcpServerUndo: host.undo,
    mcpServerActivity: host.activity,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    mcpServerApprovals: {
      listen: (listener: (event: { payload: unknown }) => void) => {
        host.changed = listener;
        return Promise.resolve(() => {
          host.changed = null;
        });
      },
    },
  },
}));

const { McpApprovals } = await import("../approvals.svelte");
const { McpServerSession } = await import("../session.svelte");

const card = (id: string): McpServerApprovalV1 => ({
  id,
  app_label: "App",
  area: "mail",
  risk: "outward",
  label: "Send",
  rows: [],
  body: null,
  expires_in_ms: 120_000,
});

afterEach(() => {
  host.approvals.mockReset();
  host.decide.mockReset();
  host.undo.mockReset();
  host.activity.mockReset();
  host.changed = null;
});

test("an event replaces the list", async () => {
  host.approvals.mockResolvedValue([card("a")]);
  const approvals = new McpApprovals();
  await approvals.start();
  expect(approvals.current?.id).toBe("a");
  host.changed?.({ payload: [card("b"), card("c")] });
  expect(approvals.current?.id).toBe("b");
  expect(approvals.waiting).toBe(2);
  approvals.stop();
  expect(host.changed).toBeNull();
});

test("decide sends the exact decision once and keeps the card", async () => {
  host.approvals.mockResolvedValue([card("a")]);
  let answer: (value: boolean) => void = () => {};
  host.decide.mockReturnValue(new Promise<boolean>((resolve) => (answer = resolve)));
  const approvals = new McpApprovals();
  await approvals.start();
  const first = approvals.decide("a", false);
  expect(await approvals.decide("a", true)).toBe(false);
  answer(true);
  expect(await first).toBe(true);
  expect(host.decide).toHaveBeenCalledTimes(1);
  expect(host.decide).toHaveBeenCalledWith({ id: "a", approve: false });
  expect(approvals.current?.id).toBe("a");
  approvals.stop();
});

test("undo calls the command and reloads the activity", async () => {
  host.undo.mockResolvedValue(true);
  host.activity.mockResolvedValue([]);
  const session = new McpServerSession();
  expect(await session.undo("row")).toBe(true);
  expect(host.undo).toHaveBeenCalledWith("row");
  expect(host.activity).toHaveBeenCalledTimes(1);
  expect(session.error).toBeNull();
});

test("a failed undo still reloads and says so", async () => {
  host.undo.mockResolvedValue(false);
  host.activity.mockResolvedValue([]);
  const session = new McpServerSession();
  expect(await session.undo("row")).toBe(false);
  expect(host.activity).toHaveBeenCalledTimes(1);
  expect(session.error).toBe("unavailable");
});
