import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { composeRequest } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { AssistSession } from "../lib/assist-session.svelte";
import type { Reply as AssistReply } from "../lib/conversation";
import Reply from "../components/Reply.svelte";

// "Use as reply" hands an AI reply to Mail as draft text. It sends nothing: the
// test checks that the reply stays where it is and Mail is asked to open.
const native = vi.hoisted(() => ({ openPage: vi.fn(), send: vi.fn() }));
vi.mock("$domain/surface", async (original) => {
  const actual = await original<typeof import("$domain/surface")>();
  return { ...actual, surface: { ...actual.surface, open: native.openPage } };
});
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mailSend: native.send } as never);
});

const WORDS = "Hello Ann, thanks for the numbers.";

/** A finished reply with one text block. */
function finished(text = WORDS): AssistReply {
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

/** The part of the assist session a finished reply reads: which preset started the conversation. */
function session(conversation: string, presets: Record<string, string>): AssistSession {
  return {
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

const useButton = () => page.getByRole("button", { name: m.assist_mail_use_reply(), exact: true });

const rect = (el: Element | null) => {
  if (!el) return null;
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

afterEach(async () => {
  composeRequest.take();
  vi.clearAllMocks();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

function renderReply(conversation = "c1", presets: Record<string, string> = { c1: "draft_reply" }) {
  return render(Reply, {
    props: {
      reply: finished(),
      session: session(conversation, presets),
      latest: true,
      onwork: () => {},
    },
  });
}

test("Use as reply shows for a reply of a conversation started as a draft reply", async () => {
  renderReply("c1", { c1: "draft_reply" });
  await expect.element(useButton()).toBeVisible();
});

test("Use as reply is absent for a conversation started another way", async () => {
  renderReply("c2", { c2: "summarize" });
  // The footer is there (its copy button shows on hover); only the Mail button is absent.
  expect(document.querySelector("footer.foot")).not.toBeNull();
  await expect.element(useButton()).not.toBeInTheDocument();
});

test("Use as reply is absent for a conversation with no recorded preset", async () => {
  renderReply("c3", {});
  await expect.element(useButton()).not.toBeInTheDocument();
});

test("Use as reply hands the reply to Mail as draft text and sends nothing", async () => {
  renderReply();
  await useButton().click();
  expect(composeRequest.pending()).toBe(WORDS);
  expect(native.openPage).toHaveBeenCalledWith("mail");
  expect(native.send).not.toHaveBeenCalled();
});

test("the reply keeps its frame still when the button is used", async () => {
  renderReply();
  const article = document.querySelector("article")!;
  await expect.element(useButton()).toBeVisible();
  const before = rect(article);
  const button = rect(useButton().element());
  await useButton().click();
  expect(rect(article)).toEqual(before);
  expect(rect(useButton().element())).toEqual(button);
});

/** The button in one language: it stays inside the reply and fits or ends in an ellipsis. */
async function checkLabelFits(locale: "de" | "ru") {
  await applyLanguage(locale);
  renderReply();
  const article = document.querySelector("article")!;
  await expect.element(useButton()).toBeVisible();
  const button = useButton().element() as HTMLElement;
  // The footer's own box (it hangs 6px into the margin for the copy control's inset).
  const frame = document.querySelector("footer.foot")!.getBoundingClientRect();
  const box = button.getBoundingClientRect();
  expect(box.right).toBeLessThanOrEqual(frame.right + 0.5);
  expect(box.left).toBeGreaterThanOrEqual(frame.left - 0.5);
  expect(box.right).toBeLessThanOrEqual(article.getBoundingClientRect().right + 0.5);
  const fits = button.scrollWidth <= button.clientWidth + 1;
  const ellipsis = getComputedStyle(button).textOverflow === "ellipsis";
  expect(fits || ellipsis).toBe(true);
}

test("the button fits German labels inside the reply", async () => {
  await checkLabelFits("de");
});

test("the button fits Russian labels inside the reply", async () => {
  await checkLabelFits("ru");
});

/** The button in one theme: visible and coloured, and the reply does not move. */
async function checkTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  renderReply();
  const article = document.querySelector("article")!;
  await expect.element(useButton()).toBeVisible();
  const before = rect(article);
  expect(getComputedStyle(useButton().element()).color).not.toBe("rgba(0, 0, 0, 0)");
  expect(rect(article)).toEqual(before);
}

test("the button shows in light theme and the reply does not move", async () => {
  await checkTheme("light");
});

test("the button shows in dark theme and the reply does not move", async () => {
  await checkTheme("dark");
});

test("the button works from the keyboard and focus stays in the reply", async () => {
  renderReply();
  const button = useButton().element() as HTMLButtonElement;
  button.focus();
  expect(document.activeElement).toBe(button);
  await userEvent.keyboard("{Enter}");
  expect(composeRequest.pending()).toBe(WORDS);
  composeRequest.take();
  button.focus();
  await userEvent.keyboard("{Space}");
  expect(composeRequest.pending()).toBe(WORDS);
  // Tab moves on to the reply's own copy button, still inside the reply.
  await userEvent.keyboard("{Tab}");
  const article = document.querySelector("article")!;
  expect(article.contains(document.activeElement)).toBe(true);
  expect(document.activeElement).not.toBe(button);
  expect(native.send).not.toHaveBeenCalled();
});
