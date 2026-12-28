import { afterEach, expect, test, vi } from "vitest";
import type { McpServerRightsV1, McpServerStateV1 } from "$shared/ipc/bindings";

const host = vi.hoisted(() => ({
  state: vi.fn(),
  connect: vi.fn(),
  setRights: vi.fn(),
  stopAll: vi.fn(),
  changed: null as ((event: { payload: unknown }) => void) | null,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mcpServerState: host.state,
    mcpServerConnect: host.connect,
    mcpServerSetRights: host.setRights,
    mcpServerStopAll: host.stopAll,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    mcpServerChanged: {
      listen: (listener: (event: { payload: unknown }) => void) => {
        host.changed = listener;
        return Promise.resolve(() => {
          host.changed = null;
        });
      },
    },
  },
}));

const { McpServerSession } = await import("../session.svelte");

const state = (enabled: boolean): McpServerStateV1 => ({
  enabled,
  running: enabled,
  apps: [],
  live_sessions: 0,
  pending_approvals: 0,
});

const rights: McpServerRightsV1 = {
  app_id: "app",
  mail: "read",
  calendar: "off",
  browse: "change",
  past: "ask",
};

afterEach(() => {
  host.state.mockReset();
  host.connect.mockReset();
  host.setRights.mockReset();
  host.stopAll.mockReset();
  host.changed = null;
});

test("load fills the state", async () => {
  host.state.mockResolvedValue(state(true));
  const session = new McpServerSession();
  await session.load();
  expect(session.state).toEqual(state(true));
  expect(session.error).toBeNull();
});

test("connect keeps the setup Rust answers with", async () => {
  const snippet = {
    app_id: "app",
    kind: "claude_code",
    command_line: null,
    config_json: "{}",
    config_place: "place",
    can_set_up: true,
  };
  host.connect.mockResolvedValue({ status: "ok", data: snippet });
  const session = new McpServerSession();
  expect(await session.connect("claude_code", "Claude Code")).toBe(true);
  expect(host.connect).toHaveBeenCalledWith({ kind: "claude_code", label: "Claude Code" });
  expect(session.lastSnippet).toEqual(snippet);
});

test("setRights sends exactly the rights given", async () => {
  host.setRights.mockResolvedValue({ status: "ok", data: state(true) });
  const session = new McpServerSession();
  await session.setRights(rights);
  expect(host.setRights).toHaveBeenCalledWith(rights);
  expect(session.state).toEqual(state(true));
});

test("a refusal sets the error and leaves the state unchanged", async () => {
  host.state.mockResolvedValue(state(true));
  host.setRights.mockResolvedValue({ status: "error", error: "private" });
  const session = new McpServerSession();
  await session.load();
  expect(await session.setRights(rights)).toBe(false);
  expect(session.error).toBe("private");
  expect(session.state).toEqual(state(true));
  expect(session.busy).toBe(false);
});

test("a change announced by Rust replaces the state until stopped", async () => {
  host.state.mockResolvedValue(state(false));
  const session = new McpServerSession();
  await session.start();
  host.changed?.({ payload: state(true) });
  expect(session.state).toEqual(state(true));
  session.stop();
  expect(host.changed).toBeNull();
});

test("stopAll calls the command once", async () => {
  host.stopAll.mockResolvedValue(state(false));
  const session = new McpServerSession();
  await session.stopAll();
  expect(host.stopAll).toHaveBeenCalledTimes(1);
  expect(session.state).toEqual(state(false));
});
