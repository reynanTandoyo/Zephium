import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  PageAssistChatsV1,
  PageAssistCompactV1,
  PageAssistContextV1,
  PageAssistStatusV1,
  WorkModelsV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { formatCompactTokens } from "$shared/lib/tokens";
import { effortName } from "$domain/ai";
import { faultView } from "../lib/faults";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { PROFILE, models } from "$shared/testing/work-models";
import { emitNativeEvent } from "$shared/testing/native-events";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { CONVERSATION, SPACE, TAB, chats, person, reply, resetSeq, status, text } from "./fixtures";

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  /** The model list; null gives a page model without thinking levels. */
  view: null as WorkModelsV1 | null,
  compact: vi.fn(async (): Promise<PageAssistCompactV1> => ({ ok: true, fault: null })),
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
    pageAssistCompact: native.compact,
    pageAssistAsk: native.ask,
    pageAssistClose: async () => true,
    pageAssistStop: async () => true,
    pageAssistFocus: async () => true,
    pageAssistDecide: async () => true,
    pageAssistPickCancel: async () => true,
    pageAssistHistory: async () => ({ version: 2, conversations: [] }),
    browserOpenUrl: async () => ({ accepted: true, operation_id: null }),
    workModels: async () => {
      if (native.view) return native.view;
      const view = models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" });
      return { ...view, effective: { ...view.effective, page: "claude-code/sonnet" } };
    },
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

const TALK = [person(1, "What is worth reading?"), reply(2, [text("Three things, mostly.")])];
const WORKING = [person(1, "Still thinking"), reply(2, [], { state: "working" })];

const settle = () => new Promise((done) => requestAnimationFrame(() => done(null)));
const rect = (element: Element | null) => {
  const { x, y, width, height } = element!.getBoundingClientRect();
  return { x, y, width, height };
};
const meter = () => document.querySelector<HTMLElement>("[data-assist] .bar .meter");
const ringButton = () =>
  document.querySelector<HTMLButtonElement>("[data-assist] .bar .meter .ring-btn");
const popover = () => document.querySelector<HTMLElement>("[data-assist] .bar .meter .popover");
const gauge = () => document.querySelector<HTMLElement>("[data-assist] .bar .gauge");
const compactButton = () =>
  document.querySelector<HTMLButtonElement>(
    `[data-assist] .bar .meter button[aria-label="${m.ask2_compact()}"]`,
  );
const field = () => document.querySelector<HTMLTextAreaElement>("[data-assist] textarea");

/** A context with the given numbers; the default is a quarter of a 500,000 limit. */
const context = (patch: Partial<PageAssistContextV1> = {}): PageAssistContextV1 => ({
  used_tokens: 120000,
  limit_tokens: 500000,
  estimate: false,
  compacting: false,
  checkpoint: false,
  tainted: false,
  ...patch,
});
const withContext = (patch: Partial<PageAssistContextV1>) => chats({ context: context(patch) });

beforeEach(() => {
  vi.clearAllMocks();
  resetSeq();
  native.view = null;
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

afterEach(async () => {
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

/** Mounts the panel on a chat and waits until the meter shows Rust's numbers. */
async function open(
  snapshot: PageAssistChatsV1,
  next: PageAssistStatusV1 = status(TALK),
  width = 400,
  onclose: () => void = vi.fn(),
) {
  native.status = next;
  native.chats = snapshot;
  await page.viewport(width, 820);
  const screen = await render(PanelStage, { profile: PROFILE, onclose });
  await expect.element(screen.getByRole("textbox")).toBeVisible();
  await vi.waitFor(() => expect(meter()).not.toBeNull());
  // The model picker loads lazily beside the meter and sets how wide the meter is.
  await vi.waitFor(() =>
    expect(document.querySelector("[data-assist] .bar .model")?.childElementCount).toBeGreaterThan(
      0,
    ),
  );
  await vi.waitFor(() =>
    expect(gauge()?.getAttribute("aria-valuetext") ?? "").toBe(expectedLine(snapshot)),
  );
  return screen;
}

/** What the ring tooltip/aria-valuetext should say for a snapshot, in the current language. */
function expectedLine(snapshot: PageAssistChatsV1): string {
  const c = snapshot.context;
  if (c.compacting) return m.ask2_compacting();
  if (c.checkpoint) return m.ask2_compacted_note();
  if (c.limit_tokens === 0) return "";
  const numbers = {
    used: formatCompactTokens(c.used_tokens),
    limit: formatCompactTokens(c.limit_tokens),
    percent: String(Math.min(100, Math.round((c.used_tokens / c.limit_tokens) * 100))),
  };
  return c.estimate ? m.ask2_context_estimate(numbers) : m.ask2_context_used(numbers);
}

/** Tells the panel that Rust's answer changed, and waits for the ring it now shows. */
async function change(snapshot: PageAssistChatsV1, next?: PageAssistStatusV1) {
  native.chats = snapshot;
  if (next) native.status = next;
  emitNativeEvent("pageAssistChanged", {
    space: SPACE,
    conversation: CONVERSATION,
    reply: 0,
    seq: 0,
    kind: { type: "invalidated" },
  });
  await vi.waitFor(() =>
    expect(gauge()?.getAttribute("aria-valuetext") ?? "").toBe(expectedLine(snapshot)),
  );
  await settle();
}

test("the ring and click popover show Rust's context in K/M format", async () => {
  await open(withContext({ used_tokens: 120000, limit_tokens: 500000 }));
  expect(gauge()?.getAttribute("aria-valuetext")).toBe("120K of 500K tokens (24%)");
  expect(gauge()?.getAttribute("aria-valuenow")).toBe("24");
  expect(gauge()?.getAttribute("role")).toBe("progressbar");
  expect(popover()).toBeNull();

  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(popover()).not.toBeNull());
  expect(popover()?.textContent).toContain("24%");
  expect(popover()?.textContent).toContain("120K used");
  expect(popover()?.textContent).toContain("Compacts at 500K");
  expect(popover()?.textContent).not.toContain("120K / 500K");
  expect(popover()?.textContent).toContain("380K");

  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(popover()).toBeNull());
});

test("Escape closes only the open popup; a second Escape closes the panel (T-783)", async () => {
  const onclose = vi.fn();
  await open(withContext({}), status(TALK), 400, onclose);
  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(popover()).not.toBeNull());

  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(popover()).toBeNull());
  await settle();
  expect(onclose).not.toHaveBeenCalled();
  expect(document.querySelector("[data-assist] .composer")).not.toBeNull();

  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(onclose).toHaveBeenCalledTimes(1));
});

test("at the default width every Claude Code model and level shows whole and never moves (T-783)", async () => {
  for (const model of ["opus", "sonnet", "haiku"]) {
    let first: {
      effort: number;
      chip: ReturnType<typeof rect>;
      ring: ReturnType<typeof rect>;
    } | null = null;
    for (const level of ["low", "medium", "high", "xhigh", "max"] as const) {
      native.view = models({
        apps: { claude_code: "ready" },
        lead: "claude-code/sonnet",
        page: `claude-code/${model}`,
        pageEffort: level,
      });
      const screen = await open(withContext({}));
      const bar = document.querySelector<HTMLElement>("[data-assist] .bar")!;
      const effort = await vi.waitFor(() => {
        const found = bar.querySelector<HTMLElement>(".model .effort-trigger");
        expect(found?.querySelector(".level-word:not(.unused)")?.textContent).toBe(
          effortName(level),
        );
        return found!;
      });
      const chip = bar.querySelector<HTMLElement>(".model .model-trigger:not(.effort-trigger)")!;
      const name = chip.querySelector<HTMLElement>(".trigger-name")!;
      const words = effort.querySelector<HTMLElement>(".trigger-level")!;
      await settle();

      // Nothing is cut short: the name and the level are whole, and the bar holds them.
      expect(name.textContent?.toLowerCase()).toContain(model);
      expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth);
      expect(words.scrollWidth).toBeLessThanOrEqual(words.clientWidth);
      expect(bar.scrollWidth).toBeLessThanOrEqual(bar.clientWidth);
      const action = bar.querySelector<HTMLElement>(".action")!.getBoundingClientRect();
      expect(effort.getBoundingClientRect().right).toBeLessThanOrEqual(action.left + 1);

      // Each level takes the same room: the chip, the ring and the effort hold still.
      const now = { effort: rect(effort).width, chip: rect(chip), ring: rect(ringButton()) };
      if (first) expect(now).toEqual(first);
      else first = now;
      await screen.unmount();
    }
  }
});

const LOCALES = [
  "en",
  "de",
  "es",
  "fr",
  "it",
  "ja",
  "ko",
  "pt-BR",
  "ru",
  "tr",
  "uk",
  "zh-CN",
  "zh-TW",
];

test("in every language the model and every level fit whole in the bar at the default width (T-783)", async () => {
  // Sonnet is the longest Claude Code name; Russian has the longest levels.
  native.view = models({
    apps: { claude_code: "ready" },
    lead: "claude-code/sonnet",
    page: "claude-code/sonnet",
    pageEffort: "xhigh",
  });
  for (const locale of LOCALES) {
    await applyLanguage(locale);
    const screen = await open(withContext({}));
    const bar = document.querySelector<HTMLElement>("[data-assist] .bar")!;
    const effort = await vi.waitFor(() => {
      const found = bar.querySelector<HTMLElement>(".model .effort-trigger");
      expect(found?.querySelector(".level-word:not(.unused)")?.textContent).toBe(
        effortName("xhigh"),
      );
      return found!;
    });
    const chip = bar.querySelector<HTMLElement>(".model .model-trigger:not(.effort-trigger)")!;
    const name = chip.querySelector<HTMLElement>(".trigger-name")!;
    await settle();

    expect(bar.scrollWidth, locale).toBeLessThanOrEqual(bar.clientWidth);
    // The model's name is whole, not cut with an ellipsis.
    expect(name.textContent, locale).toBe("Sonnet");
    expect(name.scrollWidth, locale).toBeLessThanOrEqual(name.clientWidth);
    // Every level, the hidden ones too, fits in the room the effort keeps.
    const room = effort.getBoundingClientRect();
    const levels = [...effort.querySelectorAll<HTMLElement>(".level-word")];
    expect(levels, locale).toHaveLength(5);
    for (const word of levels) {
      const box = word.getBoundingClientRect();
      expect(box.left, `${locale} ${word.textContent}`).toBeGreaterThanOrEqual(room.left - 0.5);
      expect(box.right, `${locale} ${word.textContent}`).toBeLessThanOrEqual(room.right + 0.5);
    }
    // The mode is the lock, named in this language's words.
    const toggle = bar.querySelector<HTMLElement>(".toggle .permission")!;
    expect(toggle.getAttribute("aria-label"), locale).toContain(m.ask2_permission_ask());
    // Mode, meter, model, effort and the round action sit in order, apart, inside the bar.
    const barBox = bar.getBoundingClientRect();
    const boxes = [toggle, meter()!, chip, effort, bar.querySelector<HTMLElement>(".action")!].map(
      (element) => element.getBoundingClientRect(),
    );
    for (const box of boxes) {
      expect(box.width, locale).toBeGreaterThan(0);
      expect(box.left, locale).toBeGreaterThanOrEqual(barBox.left - 1);
      expect(box.right, locale).toBeLessThanOrEqual(barBox.right + 1);
    }
    for (let i = 0; i < boxes.length - 1; i++)
      expect(boxes[i]!.right, locale).toBeLessThanOrEqual(boxes[i + 1]!.left + 1);
    await screen.unmount();
  }
});

const limitLine = (kind: "compaction" | "window") =>
  popover()?.querySelector<HTMLElement>(`[data-limit="${kind}"]`) ?? null;

test("the popup names the compaction point and the model's whole window apart (T-774)", async () => {
  // Haiku 4.5 holds 200K; Rust compacts at 85% of it, 170K, and sends both.
  const haiku = {
    model: { id: "anthropic/claude-haiku-4-5-20251001", name: "Claude Haiku 4.5", effort: null },
  };
  const snapshot = withContext({ used_tokens: 15200, limit_tokens: 170000, window_tokens: 200000 });
  const screen = await open(snapshot, status(TALK, haiku));
  expect(gauge()?.getAttribute("aria-valuetext")).toBe("15.2K of 170K tokens (9%)");

  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(limitLine("window")).not.toBeNull());
  expect(popover()?.querySelector(".pop-of")?.textContent).toBe("15.2K used");
  expect(limitLine("compaction")?.textContent).toBe("Compacts at 170K");
  expect(limitLine("window")?.textContent).toBe("Model holds 200K");
  expect(popover()?.textContent).not.toContain("/ 170K");
  await screen.unmount();

  // Other catalogs have the words too, with the meter's own number format.
  await applyLanguage("de");
  await open(snapshot, status(TALK, haiku));
  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(limitLine("window")).not.toBeNull());
  expect(limitLine("compaction")?.textContent).toBe(m.ask2_context_compacts_at({ limit: "170K" }));
  expect(limitLine("window")?.textContent).toBe(m.ask2_context_model_window({ size: "200K" }));
  expect(popover()?.querySelector(".pop-of")?.textContent).toBe(
    m.ask2_context_pop_used({ used: "15.2K" }),
  );
});

test("with the model's window unknown the popup shows only the compaction point", async () => {
  // A model the list does not know: Rust names no window.
  const unknown = { model: { id: "compatible/local-model", name: "Local model", effort: null } };
  await open(withContext({ used_tokens: 15200, limit_tokens: 108800 }), status(TALK, unknown));
  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(limitLine("compaction")).not.toBeNull());
  await settle();
  await settle();
  expect(limitLine("compaction")?.textContent).toBe("Compacts at 108.8K");
  expect(limitLine("window")).toBeNull();
  expect(popover()?.textContent).not.toContain("Model holds");

  // No limit from Rust and no window: neither line, and the headline says nothing is known.
  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(popover()).toBeNull());
  await change(withContext({ used_tokens: 0, limit_tokens: 0 }));
  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(popover()).not.toBeNull());
  await settle();
  expect(limitLine("compaction")).toBeNull();
  expect(limitLine("window")).toBeNull();
  expect(popover()?.querySelector(".pop-of")?.textContent).toBe("—");
});

/** Rust's meter event for the shown chat, as a model switch sends it. */
function pushContext(next: PageAssistContextV1) {
  emitNativeEvent("pageAssistChanged", {
    space: SPACE,
    conversation: CONVERSATION,
    reply: 0,
    seq: 0,
    kind: { type: "context", context: next },
  });
}

const freeValue = () => popover()?.querySelectorAll<HTMLElement>(".pop-row .pop-val")[1] ?? null;

test("the popup's numbers agree and follow a model switch: the point inside the window, Free = point - Used (T-797)", async () => {
  // A chat answered by Claude Code Haiku (1M): the 500K setting holds.
  await open(withContext({ used_tokens: 27500, limit_tokens: 500000, window_tokens: 1000000 }));
  await userEvent.click(ringButton()!);
  await vi.waitFor(() => expect(limitLine("window")).not.toBeNull());
  expect(limitLine("compaction")?.textContent).toBe("Compacts at 500K");
  expect(limitLine("window")?.textContent).toBe("Model holds 1M");
  expect(freeValue()?.textContent).toBe("472.5K");

  // Switched to Claude Code Sonnet (200K): Rust moves the point to 85% of it at once.
  pushContext(context({ used_tokens: 27500, limit_tokens: 170000, window_tokens: 200000 }));
  await vi.waitFor(() => expect(limitLine("window")?.textContent).toBe("Model holds 200K"));
  expect(limitLine("compaction")?.textContent).toBe("Compacts at 170K");
  expect(freeValue()?.textContent).toBe("142.5K");
  expect(popover()?.textContent).not.toContain("472.5K");
  expect(popover()?.textContent).toContain("16%");
  expect(gauge()?.getAttribute("aria-valuetext")).toBe("27.5K of 170K tokens (16%)");
  // The popup stays open and in place while the numbers change.
  expect(popover()).not.toBeNull();
});

test("an estimate is said to be one", async () => {
  await open(withContext({ used_tokens: 120000, limit_tokens: 500000, estimate: true }));
  expect(gauge()?.getAttribute("aria-valuetext")).toBe("About 120K of 500K tokens (24%)");
});

test("Compact asks Rust once; it is off while the chat answers, compacts or is empty", async () => {
  await open(withContext({}));
  expect(compactButton()?.disabled).toBe(false);
  await userEvent.click(compactButton()!);
  expect(native.compact).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION);

  await change(withContext({ compacting: true }));
  expect(compactButton()?.disabled).toBe(true);
  expect(gauge()?.getAttribute("aria-valuetext")).toBe(m.ask2_compacting());

  await change(withContext({}), status(WORKING));
  await vi.waitFor(() => expect(compactButton()?.disabled).toBe(true));

  await change(withContext({}), status([]));
  await vi.waitFor(() => expect(compactButton()?.disabled).toBe(true));
  expect(native.compact).toHaveBeenCalledTimes(1);
});

test("/compact compacts and sends no message; /compact now is an ordinary message", async () => {
  await open(withContext({}));
  await userEvent.click(field()!);
  await userEvent.keyboard("/compact");
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() =>
    expect(native.compact).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION),
  );
  expect(native.ask).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(field()?.value).toBe(""));

  await userEvent.keyboard("/compact now");
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.ask).toHaveBeenCalledTimes(1));
  expect(native.ask).toHaveBeenCalledWith(expect.objectContaining({ text: "/compact now" }));
  expect(native.compact).toHaveBeenCalledTimes(1);
});

test("a failed compaction says so in the notice line, and nothing to compact says that", async () => {
  await open(withContext({}));
  native.compact.mockResolvedValueOnce({ ok: false, fault: { reason: "unavailable" } });
  await userEvent.click(compactButton()!);
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent(faultView({ reason: "unavailable" }).message);

  native.compact.mockResolvedValueOnce({ ok: false, fault: { reason: "invalid" } });
  await userEvent.click(field()!);
  await userEvent.keyboard("/compact");
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("alert")).toHaveTextContent(m.ask2_compact_nothing());
});

test("the meter keeps its size with no limit, with numbers, with a checkpoint and while compacting", async () => {
  await open(withContext({ limit_tokens: 0, used_tokens: 0 }));
  const measure = () => ({
    meter: rect(meter()),
    bar: rect(document.querySelector("[data-assist] .bar")),
  });
  const before = measure();
  expect(gauge()?.getAttribute("aria-valuetext")).toBeNull();
  expect(gauge()?.getAttribute("aria-valuenow")).toBe("0");

  await change(withContext({}));
  expect(measure()).toEqual(before);
  await change(withContext({ checkpoint: true }));
  expect(measure()).toEqual(before);
  expect(gauge()?.getAttribute("aria-valuetext")).toBe(m.ask2_compacted_note());
  await change(withContext({ compacting: true }));
  expect(measure()).toEqual(before);
});

test("long German and Russian states keep the bar intact without widening it", async () => {
  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    const screen = await open(withContext({ checkpoint: true }));
    const barBox = document.querySelector<HTMLElement>("[data-assist] .bar")!;
    expect(barBox.scrollWidth).toBeLessThanOrEqual(barBox.clientWidth);
    await screen.unmount();
  }
});

test("at the 356 px panel minimum the mode toggle, meter, model picker and action fit without overlap", async () => {
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    const screen = await open(withContext({ checkpoint: true }));
    const bar = document.querySelector<HTMLElement>("[data-assist] .bar")!;
    const toggle = bar.querySelector<HTMLElement>(".toggle")!;
    const meterEl = bar.querySelector<HTMLElement>(".meter")!;
    const model = bar.querySelector<HTMLElement>(".model")!;
    const action = bar.querySelector<HTMLElement>(".action")!;

    expect(bar.scrollWidth).toBeLessThanOrEqual(bar.clientWidth);
    const barRect = bar.getBoundingClientRect();
    expect(Math.round(barRect.height)).toBe(32);

    const boxes = [toggle, meterEl, model, action].map((el) => el.getBoundingClientRect());
    for (const box of boxes) {
      expect(box.width).toBeGreaterThan(0);
      expect(box.left).toBeGreaterThanOrEqual(barRect.left - 1);
      expect(box.right).toBeLessThanOrEqual(barRect.right + 1);
    }
    for (let i = 0; i < boxes.length - 1; i++) {
      expect(boxes[i]!.right).toBeLessThanOrEqual(boxes[i + 1]!.left + 1);
    }
    await screen.unmount();
  }
});

test("at 356 px the ring keeps its size beside the effort dropdown in English, German and Russian (T-758)", async () => {
  // A page model without levels: the ring and meter as they should stay.
  const plain = await open(withContext({}));
  const ring = rect(ringButton());
  const slot = rect(meter());
  expect(document.querySelector("[data-assist] .bar .effort-trigger")).toBeNull();
  await plain.unmount();

  // Claude Code Sonnet takes thinking levels, so the Ask bar shows the effort dropdown.
  native.view = models({
    apps: { claude_code: "ready" },
    lead: "claude-code/sonnet",
    page: "claude-code/sonnet",
  });
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    const screen = await open(withContext({}));
    const bar = document.querySelector<HTMLElement>("[data-assist] .bar")!;
    const effort = await vi.waitFor(() => {
      const found = bar.querySelector<HTMLElement>(".model .effort-trigger");
      expect(found).not.toBeNull();
      return found!;
    });
    const chip = bar.querySelector<HTMLElement>(".model .model-trigger:not(.effort-trigger)")!;
    await settle();

    // The ring never shrinks: same size as without the effort, and it is what shows there.
    expect(bar.scrollWidth).toBeLessThanOrEqual(bar.clientWidth);
    const now = rect(ringButton());
    expect(now.width).toBe(ring.width);
    expect(now.height).toBe(ring.height);
    expect(rect(meter()).width).toBe(slot.width);
    const hit = document.elementFromPoint(now.x + now.width / 2, now.y + now.height / 2);
    expect(ringButton()!.contains(hit)).toBe(true);

    // Mode, meter, model, effort and the round action sit in order, apart, inside the bar.
    const barBox = bar.getBoundingClientRect();
    const boxes = [
      bar.querySelector<HTMLElement>(".toggle")!,
      meter()!,
      chip,
      effort,
      bar.querySelector<HTMLElement>(".action")!,
    ].map((element) => element.getBoundingClientRect());
    for (const box of boxes) {
      expect(box.width).toBeGreaterThan(0);
      expect(box.left).toBeGreaterThanOrEqual(barBox.left - 1);
      expect(box.right).toBeLessThanOrEqual(barBox.right + 1);
    }
    for (let i = 0; i < boxes.length - 1; i++) {
      expect(boxes[i]!.right).toBeLessThanOrEqual(boxes[i + 1]!.left + 1);
    }

    // The level is said once, in the dropdown; the chip names the model only.
    expect(effort.innerText).toContain(m.model_effort_medium());
    expect(chip.innerText).not.toContain(m.model_effort_medium());
    // A name or level cut short keeps its whole words as a tooltip.
    expect(chip.querySelector(".trigger-name")?.getAttribute("title")).toContain("Sonnet");
    expect(effort.querySelector(".trigger-level")?.getAttribute("title")).toBe(
      m.model_effort_choose({ level: m.model_effort_medium() }),
    );
    await screen.unmount();
  }
});

test("the popover opens inside the panel above the composer when the ring sits mid-bar", async () => {
  // With the effort dropdown beside the model chip the ring sits left of the
  // middle; a popover hung from the ring's right edge ran out of the panel.
  native.view = models({
    apps: { claude_code: "ready" },
    lead: "claude-code/sonnet",
    page: "claude-code/sonnet",
  });
  for (const width of [356, 400]) {
    const screen = await open(withContext({}), status(TALK), width);
    await vi.waitFor(() =>
      expect(document.querySelector("[data-assist] .bar .model .effort-trigger")).not.toBeNull(),
    );
    await userEvent.click(ringButton()!);
    await vi.waitFor(() => expect(popover()).not.toBeNull());
    await settle();
    const composer = document.querySelector<HTMLElement>("[data-assist] .composer")!;
    const box = composer.getBoundingClientRect();
    const pop = popover()!.getBoundingClientRect();
    expect(pop.left).toBeGreaterThanOrEqual(box.left - 1);
    expect(pop.right).toBeLessThanOrEqual(box.right + 1);
    // Above the composer, never over the field or the bar.
    expect(pop.bottom).toBeLessThanOrEqual(box.top + 1);
    expect(pop.top).toBeGreaterThanOrEqual(0);
    await screen.unmount();
  }
});

test("the meter reads the same in light and dark themes", async () => {
  for (const theme of ["dark", "light"]) {
    document.documentElement.dataset.theme = theme;
    const screen = await open(withContext({}));
    expect(getComputedStyle(ringButton()!).color).not.toBe("rgba(0, 0, 0, 0)");
    await screen.unmount();
  }
});

test("the keyboard reaches Compact and runs it once", async () => {
  await open(withContext({}));
  // A key press first: from here on Chromium shows the focus ring for focus moved in code.
  await userEvent.keyboard("{Shift}");
  compactButton()!.focus();
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.compact).toHaveBeenCalledTimes(1));
  expect(compactButton()?.matches(":focus-visible")).toBe(true);
});

/** What draws around the ring: its corner, outline, shadow, border and fill. */
function ringBox(ring: HTMLElement) {
  const style = getComputedStyle(ring);
  return {
    radius: parseFloat(style.borderTopLeftRadius),
    outline: style.outlineStyle,
    shadow: style.boxShadow,
    border: style.borderTopWidth,
    appearance: style.appearance,
    background: style.backgroundColor,
  };
}

test("the ring is a circle with no square box at rest, on hover, open or after a click", async () => {
  await open(withContext({}));
  const ring = ringButton()!;
  const before = rect(ring);
  const noBox = () => {
    const box = ringBox(ring);
    expect(box).toMatchObject({
      outline: "none",
      shadow: "none",
      border: "0px",
      appearance: "none",
    });
    expect(box.radius).toBeGreaterThanOrEqual(ring.offsetWidth / 2);
  };

  noBox();
  expect(ringBox(ring).background).toBe("rgba(0, 0, 0, 0)");
  // The box the person saw was Tailwind's `ring` utility (a 1px box-shadow)
  // matching a `class="ring"` on the gauge's svg. Nothing inside draws one.
  for (const inner of ring.querySelectorAll("*")) {
    expect(getComputedStyle(inner).boxShadow).toBe("none");
  }

  await userEvent.hover(ring);
  await settle();
  noBox();
  expect(rect(ring)).toEqual(before);

  // A pointer click moves focus to the ring without keyboard focus: no ring shows.
  await userEvent.click(ring);
  await vi.waitFor(() => expect(popover()).not.toBeNull());
  expect(ring.getAttribute("aria-expanded")).toBe("true");
  expect(ring.matches(":focus-visible")).toBe(false);
  noBox();
  expect(rect(ring)).toEqual(before);

  await userEvent.click(ring);
  await vi.waitFor(() => expect(popover()).toBeNull());
  noBox();
  expect(rect(ring)).toEqual(before);
});

test("keyboard focus draws one inset circle on the ring and moves nothing", async () => {
  await open(withContext({}));
  const ring = ringButton()!;
  const before = rect(ring);
  const compact = rect(compactButton());
  // A key press first: from here on Chromium shows the focus ring for focus moved in code.
  await userEvent.keyboard("{Shift}");
  ring.focus();
  await settle();

  expect(ring.matches(":focus-visible")).toBe(true);
  const box = ringBox(ring);
  expect(box.outline).toBe("none");
  expect(box.shadow).toContain("inset");
  expect(box.radius).toBeGreaterThanOrEqual(ring.offsetWidth / 2);
  expect(rect(ring)).toEqual(before);
  expect(rect(compactButton())).toEqual(compact);
});
