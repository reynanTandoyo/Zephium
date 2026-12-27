import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  AssistSessionStateV1,
  PageAssistChatsV1,
  PageAssistStatusV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { PROFILE } from "$shared/testing/work-models";
import { emitNativeEvent } from "$shared/testing/native-events";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { CONVERSATION, SPACE, TAB, chats, person, reply, resetSeq, status, text } from "./fixtures";

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  globalStop: vi.fn(async () => true),
  ask: vi.fn(async () => ({ reply: 3, fault: null })),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: vi.fn(async () => true), currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistStatus: async () => native.status!,
    pageAssistChats: async () => native.chats!,
    pageAssistAsk: native.ask,
    assistGlobalStop: native.globalStop,
    pageAssistClose: async () => true,
    pageAssistStop: async () => true,
    pageAssistFocus: async () => true,
    pageAssistDecide: async () => true,
    pageAssistPickCancel: async () => true,
    pageAssistHistory: async () => ({ version: 2, conversations: [] }),
    browserOpenUrl: async () => ({ accepted: true, operation_id: null }),
    workModels: async () => {
      const view = models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" });
      return { ...view, effective: { ...view.effective, page: "claude-code/sonnet" } };
    },
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

const TALK = [person(1, "Hello"), reply(2, [text("Hi there.")])];
const settle = () => new Promise((done) => requestAnimationFrame(() => done(null)));
const rect = (element: Element | null) => {
  const { x, y, width, height } = element!.getBoundingClientRect();
  return { x, y, width, height };
};
const statusBar = () => document.querySelector<HTMLElement>("[data-session-status]");
const field = () => document.querySelector<HTMLTextAreaElement>("[data-assist] textarea");

async function emitState(state: AssistSessionStateV1) {
  await emitNativeEvent("pageAssistChanged", {
    space: SPACE,
    conversation: CONVERSATION,
    reply: 0,
    seq: 0,
    kind: { type: "session_state", state },
  });
  await settle();
}

beforeEach(() => {
  vi.clearAllMocks();
  resetSeq();
  setTabs({
    tabs: [tab(TAB, "https://example.com/", "Example")],
    active: TAB,
    space: SPACE,
  });
});

afterEach(async () => {
  await applyLanguage("en");
});

test("SessionStatus and composer stay rect-stable across states in en, de, and ru", async () => {
  native.status = status(TALK);
  native.chats = chats();
  render(PanelStage, { profile: PROFILE, width: 356 });
  await vi.waitFor(() => expect(statusBar()).not.toBeNull());
  await settle();

  const states: AssistSessionStateV1[] = [
    { state: "connecting" },
    { state: "ready" },
    { state: "working" },
    { state: "waiting" },
    { state: "failed", reason: "timed_out" },
    { state: "stopped" },
  ];

  for (const locale of ["en", "de", "ru"] as const) {
    await applyLanguage(locale);
    await settle();
    const baseStatus = rect(statusBar());
    const baseField = rect(field());
    for (const next of states) {
      await emitState(next);
      expect(rect(statusBar())).toEqual(baseStatus);
      expect(rect(field())).toEqual(baseField);
    }
  }
});

test("Retry button on failed state and Global Stop button / Esc while working", async () => {
  native.status = status(TALK);
  native.chats = chats();
  render(PanelStage, { profile: PROFILE, width: 400 });
  await vi.waitFor(() => expect(statusBar()).not.toBeNull());

  await emitState({ state: "failed", reason: "process_exited" });
  expect(statusBar()?.textContent).toContain(m.ask2_session_reason_process_exited());
  const retry = document.querySelector<HTMLButtonElement>("[data-session-retry]");
  expect(retry).not.toBeNull();
  await userEvent.click(retry!);
  await settle();
  expect(statusBar()?.dataset.state).toBe("connecting");

  await emitState({ state: "working" });
  const stopBtn = document.querySelector<HTMLButtonElement>("[data-session-global-stop]");
  expect(stopBtn).not.toBeNull();
  await userEvent.click(stopBtn!);
  expect(native.globalStop).toHaveBeenCalledTimes(1);

  await emitState({ state: "working" });
  await userEvent.keyboard("{Escape}");
  expect(native.globalStop).toHaveBeenCalledTimes(2);
});

test("Queued-message strip caps at 5 items, removes by index, and does not shift composer", async () => {
  native.status = status(TALK);
  native.chats = chats();
  render(PanelStage, { profile: PROFILE, width: 400 });
  await vi.waitFor(() => expect(field()).not.toBeNull());
  await settle();

  const beforeField = rect(field());
  await emitState({ state: "working" });

  for (let i = 1; i <= 6; i++) {
    await userEvent.fill(field()!, `queued-${i}`);
    await userEvent.keyboard("{Enter}");
    await settle();
  }

  const items = document.querySelectorAll("[data-session-queue] li");
  expect(items.length).toBe(5);
  expect(rect(field())).toEqual(beforeField);

  const removeSecond = document.querySelector<HTMLButtonElement>("[data-queue-remove='1']");
  expect(removeSecond).not.toBeNull();
  await userEvent.click(removeSecond!);
  await settle();

  const remaining = Array.from(document.querySelectorAll("[data-session-queue] .queue-text")).map(
    (el) => el.textContent,
  );
  expect(remaining).toEqual(["queued-1", "queued-3", "queued-4", "queued-5"]);
});
