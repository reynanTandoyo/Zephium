import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { askRequest, mailNotice, type AskRequest } from "$domain/ai";
import type { PageAssistAskV1, PageAssistStatusV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { PROFILE } from "$shared/testing/work-models";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { CONVERSATION, SPACE, TAB, person, reply, status, text } from "./fixtures";

// Rust's side, as far as the panel can see it: a Mail attach is refused until
// the notice was accepted for the AI app, and the mail itself never passes here.
const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  accepted: new Set<string>(),
  ask: vi.fn(),
  accept: vi.fn(),
  fresh: vi.fn(),
  mailSend: vi.fn(async () => true),
  mailMove: vi.fn(async () => true),
  mailDelete: vi.fn(async () => true),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: async () => true, currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistHistory: async () => ({ version: 2, conversations: [] }),
    pageAssistStatus: async () => native.status!,
    pageAssistAsk: native.ask,
    pageAssistMailNoticeAccept: native.accept,
    pageAssistNew: native.fresh,
    pageAssistClose: async () => true,
    workModels: async () => models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" }),
    mailSend: native.mailSend,
    mailMove: native.mailMove,
    mailDelete: native.mailDelete,
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  } as never);
});

const MODEL = { id: "claude-code/sonnet", name: "Sonnet", effort: null };
const REFS = [
  { account: "acct-1", folder: "INBOX", uid: 42 },
  { account: "acct-1", folder: "INBOX", uid: 41 },
];
const LABEL = "Quarterly numbers for the board";
const request = (preset: AskRequest["preset"] = "summarize"): AskRequest => ({
  preset,
  mail: { scope: "thread", refs: REFS, label: LABEL },
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};
const settle = (ms = 260) => new Promise((done) => setTimeout(done, ms));
const notice = () => document.querySelector<HTMLElement>("[role=alertdialog]");
const panel = () => document.querySelector<HTMLElement>("section.shared-tool")!;
const header = () => document.querySelector<HTMLElement>("header.shared-tool-header")!;
const composer = () => document.querySelector<HTMLElement>("form.composer")!;
const thread = () => document.querySelector<HTMLElement>("[data-assist-thread]")!;
const frame = () => ({
  panel: rect(panel()),
  header: rect(header()),
  composer: rect(composer()),
  thread: rect(thread()),
});
const sent = (call: number) => native.ask.mock.calls[call]![0] as PageAssistAskV1;

beforeEach(() => {
  vi.clearAllMocks();
  native.accepted.clear();
  mailNotice.reset();
  askRequest.clear();
  native.ask.mockImplementation(async (ask: PageAssistAskV1) =>
    ask.attachments.some((attachment) => attachment.kind === "mail") &&
    !native.accepted.has("claude_code")
      ? { reply: null, fault: { reason: "mail_notice_required" } }
      : { reply: 2, fault: null },
  );
  native.accept.mockImplementation(async ({ app }: { app: string }) => {
    native.accepted.add(app);
    return true;
  });
  native.fresh.mockImplementation(async () => {
    native.status = status([], {
      model: MODEL,
      conversation: { id: "c2", title: null, messages: [], seq: 0 },
    });
    return true;
  });
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

async function open(next: PageAssistStatusV1 = status([], { model: MODEL })) {
  native.status = next;
  await page.viewport(400, 820);
  const onclose = vi.fn();
  const screen = await render(PanelStage, { profile: PROFILE, onclose });
  const field = screen.getByRole("textbox", { name: m.assist_placeholder() });
  await expect.element(field).toBeVisible();
  await settle(120);
  return { screen, field, onclose };
}

async function refused() {
  await expect.poll(() => native.ask.mock.calls.length).toBe(1);
  await expect.poll(() => notice()).not.toBeNull();
  await settle();
}

test("a Mail ask waits for the notice, then sends the preset with the mail ids only", async () => {
  const { screen } = await open();
  askRequest.set(request());
  await refused();
  expect(askRequest.pending()).toBeNull();
  expect(notice()!.textContent).toContain("Claude Code");
  expect(native.accept).not.toHaveBeenCalled();
  expect(mailNotice.needed("claude_code")).toBe(true);

  await screen.getByRole("button", { name: m.assist_mail_notice_continue() }).click();
  await expect.poll(() => native.ask.mock.calls.length).toBe(2);
  expect(native.accept).toHaveBeenCalledExactlyOnceWith({ app: "claude_code" });
  const ask = sent(1);
  expect(ask).toEqual({
    space: SPACE,
    conversation: CONVERSATION,
    text: m.assist_mail_summarize(),
    suggestion: null,
    attachments: [{ kind: "mail", scope: "thread", refs: REFS }],
  });
  // Ids and the preset only: no subject, label or any mail text leaves.
  expect(JSON.stringify(ask)).not.toContain(LABEL);
  expect(Object.keys(ask.attachments[0]!).sort()).toEqual(["kind", "refs", "scope"]);
  for (const ref of ask.attachments[0]!.kind === "mail" ? ask.attachments[0]!.refs : [])
    expect(Object.keys(ref).sort()).toEqual(["account", "folder", "uid"]);
  await expect.poll(() => notice()).toBeNull();

  // A second request in the same session goes straight through.
  askRequest.set(request("draft_reply"));
  await expect.poll(() => native.ask.mock.calls.length).toBe(3);
  expect(sent(2).text).toBe(m.assist_mail_draft_reply());
  await settle();
  expect(notice()).toBeNull();
  expect(native.accept).toHaveBeenCalledOnce();
  expect(native.mailSend).not.toHaveBeenCalled();
  expect(native.mailMove).not.toHaveBeenCalled();
  expect(native.mailDelete).not.toHaveBeenCalled();
});

test("Cancel sends nothing more, never accepts and forgets the request", async () => {
  const { screen, field } = await open();
  askRequest.set(request());
  await refused();
  await screen.getByRole("button", { name: m.assist_mail_notice_cancel() }).click();
  await expect.poll(() => notice()).toBeNull();
  await settle();
  expect(native.ask).toHaveBeenCalledOnce();
  expect(native.accept).not.toHaveBeenCalled();
  expect(askRequest.pending()).toBeNull();
  await expect.element(field).toHaveFocus();
});

test("a chat with messages is left alone: the Mail ask starts a new conversation", async () => {
  await open(
    status([person(1, "What's new?"), reply(2, [text("Plenty.")])], {
      model: MODEL,
    }),
  );
  native.accepted.add("claude_code");
  askRequest.set(request("summarize"));
  await expect.poll(() => native.ask.mock.calls.length).toBe(1);
  expect(native.fresh).toHaveBeenCalledExactlyOnceWith(SPACE);
  expect(sent(0).conversation).toBe("c2");
});

test("Translate names the interface language and the notice never shows when Rust admits", async () => {
  await applyLanguage("de");
  await open();
  native.accepted.add("claude_code");
  askRequest.set(request("translate"));
  await expect.poll(() => native.ask.mock.calls.length).toBe(1);
  expect(sent(0).text).toBe(m.assist_mail_translate({ language: "Deutsch" }));
  await settle();
  expect(notice()).toBeNull();
});

test("never in a private window and no notice for other refusals", async () => {
  await open(status([], { model: MODEL, availability: "private", page: null }));
  askRequest.set(request());
  await settle();
  expect(native.ask).not.toHaveBeenCalled();
  expect(notice()).toBeNull();
});

test("Mail off or a stale id is a plain refusal, not the notice", async () => {
  native.ask.mockImplementation(async () => ({ reply: null, fault: { reason: "unavailable" } }));
  await open();
  askRequest.set(request());
  await expect.poll(() => native.ask.mock.calls.length).toBe(1);
  await settle();
  expect(notice()).toBeNull();
  expect(native.accept).not.toHaveBeenCalled();
});

test("keyboard only: focus starts on Continue, stays in the card, Escape cancels back to the field", async () => {
  const { field, onclose } = await open();
  askRequest.set(request());
  await refused();
  const proceed = page.getByRole("button", { name: m.assist_mail_notice_continue() });
  const cancel = page.getByRole("button", { name: m.assist_mail_notice_cancel() });
  await expect.element(proceed).toHaveFocus();
  await userEvent.tab();
  await expect.element(cancel).toHaveFocus();
  const focused = document.activeElement as HTMLElement;
  expect(notice()!.contains(focused)).toBe(true);
  expect(focused.matches(":focus-visible")).toBe(true);
  await userEvent.tab({ shift: true });
  await expect.element(proceed).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  await expect.poll(() => notice()).toBeNull();
  expect(onclose).not.toHaveBeenCalled();
  expect(native.accept).not.toHaveBeenCalled();
  await expect.element(field).toHaveFocus();

  // Again, and this time Enter on Continue sends it.
  askRequest.set(request());
  await expect.poll(() => notice()).not.toBeNull();
  await settle();
  await expect.element(proceed).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  await expect.poll(() => native.ask.mock.calls.length).toBe(3);
  expect(native.accept).toHaveBeenCalledOnce();
  await expect.element(field).toHaveFocus();
});

for (const theme of ["light", "dark"]) {
  for (const locale of ["en", "de", "ru"]) {
    test(`the notice moves nothing and fits the panel (${locale}, ${theme})`, async () => {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = theme;
      const { screen } = await open();
      const before = frame();
      askRequest.set(request());
      await refused();
      expect(frame()).toEqual(before);

      const card = notice()!;
      const box = rect(card);
      expect(box.x).toBeGreaterThanOrEqual(before.panel.x);
      expect(box.x + box.width).toBeLessThanOrEqual(before.panel.x + before.panel.width);
      expect(box.y + box.height).toBeLessThanOrEqual(before.composer.y);
      expect(box.y).toBeGreaterThanOrEqual(before.header.y + before.header.height);
      expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
      for (const child of card.querySelectorAll("h4, p, button")) {
        const r = rect(child);
        expect(r.x).toBeGreaterThanOrEqual(box.x - 0.5);
        expect(r.x + r.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
        const el = child as HTMLElement;
        const clipped = el.scrollWidth > el.clientWidth + 1;
        expect(!clipped || getComputedStyle(el).textOverflow === "ellipsis").toBe(true);
      }

      await screen.getByRole("button", { name: m.assist_mail_notice_cancel() }).click();
      await expect.poll(() => notice()).toBeNull();
      await settle();
      expect(frame()).toEqual(before);
    });
  }
}
