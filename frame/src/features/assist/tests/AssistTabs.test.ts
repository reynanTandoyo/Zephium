import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type {
  PageAssistChangedV1,
  PageAssistContextV1,
  PageAssistTabV1,
} from "$shared/ipc/bindings";
import { AssistSession } from "../lib/assist-session.svelte";
import { CONVERSATION, SPACE, TAB, chatTab, chats, event, resetSeq, status } from "./fixtures";

const host = vi.hoisted(() => ({
  listener: null as null | ((message: { payload: unknown }) => void),
  status: vi.fn(),
  chats: vi.fn(),
  select: vi.fn(),
  close: vi.fn(),
  permission: vi.fn(),
  compact: vi.fn(),
  closeSpace: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pageAssistStatus: host.status,
    pageAssistChats: host.chats,
    pageAssistTabSelect: host.select,
    pageAssistTabClose: host.close,
    pageAssistPermission: host.permission,
    pageAssistCompact: host.compact,
    pageAssistClose: host.closeSpace,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    pageAssistChanged: {
      listen: (listener: (message: { payload: unknown }) => void) => {
        host.listener = listener;
        return Promise.resolve(() => {
          host.listener = null;
        });
      },
    },
  },
}));

const CONTEXT: PageAssistContextV1 = {
  used_tokens: 90000,
  limit_tokens: 500000,
  estimate: false,
  compacting: false,
  checkpoint: true,
  tainted: false,
};

let session: AssistSession;

beforeEach(() => {
  resetSeq();
  host.listener = null;
  host.status.mockReset().mockResolvedValue(status());
  host.chats.mockReset().mockResolvedValue(chats());
  host.select.mockReset().mockResolvedValue(true);
  host.close.mockReset().mockResolvedValue(true);
  host.permission.mockReset().mockResolvedValue(true);
  host.compact.mockReset().mockResolvedValue({ ok: true, fault: null });
  host.closeSpace.mockReset().mockResolvedValue(true);
  session = new AssistSession("profile");
});

afterEach(() => {
  session.dispose();
});

/** Listens, opens the Space and waits until both Rust snapshots are in. */
async function open(): Promise<void> {
  await session.start();
  session.follow(SPACE, TAB);
  await vi.waitFor(() => {
    expect(session.status).not.toBeNull();
    expect(session.tabs.length).toBeGreaterThan(0);
  });
}

/** Lets a read that already started settle, without asserting on it. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

const emit = (payload: PageAssistChangedV1) => host.listener?.({ payload });

const strip = (space: string, tabs: PageAssistTabV1[]): PageAssistChangedV1 => ({
  space,
  conversation: CONVERSATION,
  reply: 0,
  seq: 0,
  kind: { type: "tabs", tabs },
});

test("a chats snapshot fills the strip, the shown chat and its mode and meter", async () => {
  host.status.mockResolvedValue(
    status([], {
      conversation: { id: "c2", title: null, messages: [], seq: 0 },
    }),
  );
  host.chats.mockResolvedValue(
    chats({
      tabs: [
        chatTab("c1", "Worth reading"),
        chatTab("c2", "Draft reply", { running: true }),
        chatTab("c3", "", { permission: "always_allow", waiting: true }),
      ],
      active: "c2",
      permission: "always_allow",
      context: { ...CONTEXT, used_tokens: 1200, checkpoint: false },
    }),
  );
  await open();
  await vi.waitFor(() => expect(session.activeChat).toBe("c2"));
  expect(session.tabs.map((tab) => tab.id)).toEqual(["c1", "c2", "c3"]);
  expect(session.tabs[1]).toMatchObject({ title: "Draft reply", running: true, waiting: false });
  expect(session.tabs[2]).toMatchObject({ waiting: true, permission: "always_allow" });
  expect(session.permission).toBe("always_allow");
  expect(session.context).toMatchObject({ used_tokens: 1200, checkpoint: false });
  expect(host.chats).toHaveBeenCalledWith(SPACE);
});

test("a failed chats read keeps the last strip and meter", async () => {
  await open();
  expect(session.tabs).toHaveLength(1);
  host.chats.mockRejectedValueOnce(new Error("offline"));
  session.refresh();
  await settle();
  expect(host.chats).toHaveBeenCalledTimes(2);
  expect(session.tabs.map((tab) => tab.id)).toEqual([CONVERSATION]);
  expect(session.activeChat).toBe(CONVERSATION);
  // A command that cannot be called at all (not mocked here) is a failed read too.
  host.chats.mockImplementationOnce(() => {
    throw new Error("Unmocked native command");
  });
  session.refresh();
  await settle();
  expect(host.chats).toHaveBeenCalledTimes(3);
  expect(session.tabs.map((tab) => tab.id)).toEqual([CONVERSATION]);
});

test("a tabs event replaces the strip for every Space and takes the shown chat's mode", async () => {
  await open();
  emit(strip(SPACE, [chatTab(CONVERSATION, "Worth reading", { permission: "always_allow" })]));
  expect(session.tabs).toEqual([
    chatTab(CONVERSATION, "Worth reading", { permission: "always_allow" }),
  ]);
  expect(session.permission).toBe("always_allow");
  emit(strip("space-2", [chatTab(CONVERSATION, "Renamed", { running: true })]));
  expect(session.tabs[0]).toMatchObject({ title: "Renamed", running: true });
  expect(host.chats).toHaveBeenCalledTimes(1);
});

test("a tabs event that drops the shown chat reads the snapshot again", async () => {
  await open();
  host.chats.mockResolvedValueOnce(
    chats({ tabs: [chatTab("c7", "Other")], active: "c7", permission: "always_ask" }),
  );
  emit(strip(SPACE, [chatTab("c7", "Other")]));
  await vi.waitFor(() => expect(session.activeChat).toBe("c7"));
  expect(host.chats).toHaveBeenCalledTimes(2);
  expect(session.tabs.map((tab) => tab.id)).toEqual(["c7"]);
});

test("a context event replaces the meter of the shown chat only", async () => {
  await open();
  emit({
    space: SPACE,
    conversation: CONVERSATION,
    reply: 0,
    seq: 0,
    kind: { type: "context", context: CONTEXT },
  });
  expect(session.context).toEqual(CONTEXT);
  emit({
    space: SPACE,
    conversation: "other-chat",
    reply: 0,
    seq: 0,
    kind: { type: "context", context: { ...CONTEXT, used_tokens: 1 } },
  });
  expect(session.context).toEqual(CONTEXT);
});

test("a chat shown in two Spaces follows its events from either Space", async () => {
  await open();
  emit({ ...event(0, { type: "titled", title: "Renamed elsewhere" }), space: "space-2" });
  expect(session.conversation.title).toBe("Renamed elsewhere");
  emit({
    ...event(0, { type: "titled", title: "Other chat" }),
    space: "space-2",
    conversation: "c9",
  });
  expect(session.conversation.title).toBe("Renamed elsewhere");
  emit({
    ...event(0, { type: "titled", title: "Other space" }),
    space: "space-3",
    conversation: "c9",
  });
  expect(session.conversation.title).toBe("Renamed elsewhere");
});

test("selecting, closing, changing the mode and compacting call the matching command with the ids", async () => {
  await open();
  expect(await session.selectTab("c2")).toBe(true);
  expect(host.select).toHaveBeenCalledExactlyOnceWith(SPACE, "c2");
  expect(await session.closeTab("c3")).toBe(true);
  expect(host.close).toHaveBeenCalledExactlyOnceWith(SPACE, "c3");
  // Rust keeps the mode it accepted, so the snapshot read after the yes carries it.
  host.chats.mockResolvedValue(chats({ permission: "always_allow" }));
  expect(await session.setPermission("always_allow")).toBe(true);
  expect(host.permission).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION, "always_allow");
  expect(session.permission).toBe("always_allow");
  expect(await session.compact()).toEqual({ ok: true, fault: null });
  expect(host.compact).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION);
});

test("a refused mode change leaves the previous mode in place and says so", async () => {
  await open();
  host.permission.mockResolvedValueOnce(false);
  expect(await session.setPermission("always_allow")).toBe(false);
  expect(session.permission).toBe("always_ask");
  expect(session.notice).toEqual({ reason: "unavailable" });
  host.permission.mockRejectedValueOnce(new Error("offline"));
  expect(await session.setPermission("always_allow")).toBe(false);
  expect(session.permission).toBe("always_ask");
});

test("compacting returns Rust's answer, and a failed call is an unavailable refusal", async () => {
  await open();
  host.compact.mockResolvedValueOnce({ ok: false, fault: { reason: "invalid" } });
  expect(await session.compact()).toEqual({ ok: false, fault: { reason: "invalid" } });
  host.compact.mockRejectedValueOnce(new Error("offline"));
  expect(await session.compact()).toEqual({ ok: false, fault: { reason: "unavailable" } });
});

test("without a shown chat the tab actions and the mode change do nothing", async () => {
  expect(await session.selectTab("c2")).toBe(false);
  expect(await session.closeTab("c2")).toBe(false);
  expect(await session.setPermission("always_allow")).toBe(false);
  expect(host.select).not.toHaveBeenCalled();
  expect(host.close).not.toHaveBeenCalled();
  expect(host.permission).not.toHaveBeenCalled();
});
