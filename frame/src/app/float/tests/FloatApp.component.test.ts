import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import type {
  FloatCardStateV1,
  McpServerApprovalV1,
  McpServerDecisionV1,
} from "$shared/ipc/bindings";
import FloatApp from "../FloatApp.svelte";

const native = vi.hoisted(() => ({
  state: vi.fn<() => Promise<FloatCardStateV1>>(),
  layout:
    vi.fn<
      (generation: number | null, width: number | null, height: number | null) => Promise<boolean>
    >(),
  close: vi.fn(async (_button: boolean | null) => {}),
  approvals: vi.fn<() => Promise<McpServerApprovalV1[]>>(),
  decide: vi.fn<(decision: McpServerDecisionV1) => Promise<boolean>>(),
}));

vi.mock("$domain/appearance", () => ({
  theme: {
    init: vi.fn(async () => {}),
    dispose: vi.fn(),
    customize: vi.fn(),
    customizationKeys: [],
    setReducedMotion: vi.fn(),
  },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async () => null,
    floatCardState: native.state,
    floatCardLayout: native.layout,
    floatCardClose: native.close,
    mcpServerApprovals: native.approvals,
    mcpServerDecide: native.decide,
  });
});

const qr = (generation: number, url: string): FloatCardStateV1 => ({
  generation,
  card: { kind: "qr", url },
});

function box(screen: { container: HTMLElement }): HTMLElement {
  const element = screen.container.querySelector<HTMLElement>(".float-card");
  if (!element) throw new Error("the float card container is missing");
  return element;
}

const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(null)));

beforeEach(() => {
  vi.clearAllMocks();
  native.layout.mockResolvedValue(true);
  native.decide.mockResolvedValue(true);
});

afterEach(async () => {
  await cleanup();
  document.documentElement.removeAttribute("lang");
});

test("renders the QR card for a qr state and reports its size once for the generation", async () => {
  native.state.mockResolvedValue(qr(7, "https://example.com/page"));
  const screen = await render(FloatApp);

  await expect.poll(() => native.layout.mock.calls.length).toBe(1);
  expect(screen.container.querySelector(".qr-host")?.textContent).toBe("example.com");
  const rect = box(screen).getBoundingClientRect();
  expect(native.layout).toHaveBeenCalledWith(7, Math.ceil(rect.width), Math.ceil(rect.height));
  expect(rect.height).toBeGreaterThan(0);

  // Nothing about the card changed, so nothing more is reported.
  await frame();
  await frame();
  expect(native.layout).toHaveBeenCalledOnce();
});

test("a card that replaces the first one is reported under its own generation", async () => {
  native.state.mockResolvedValue(qr(7, "https://example.com/page"));
  const screen = await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBe(1);
  const before = box(screen);

  emitNativeEvent("floatCard", qr(8, "https://example.org/other"));

  await expect.poll(() => native.layout.mock.calls.length).toBe(2);
  expect(native.layout.mock.calls[1]?.[0]).toBe(8);
  expect(screen.container.querySelector(".qr-host")?.textContent).toBe("example.org");
  // The container stays the same element at the same width (DEC-022).
  expect(box(screen)).toBe(before);
  expect(before.getBoundingClientRect().width).toBe(native.layout.mock.calls[1]?.[1]);
});

test("a late answer about an older card is ignored", async () => {
  native.state.mockResolvedValue(qr(9, "https://example.com/page"));
  const screen = await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBe(1);

  emitNativeEvent("floatCard", qr(8, "https://example.org/stale"));
  await frame();
  await frame();

  expect(screen.container.querySelector(".qr-host")?.textContent).toBe("example.com");
  expect(native.layout).toHaveBeenCalledOnce();
});

test("when native removes the card the container stays and nothing is reported", async () => {
  native.state.mockResolvedValue(qr(3, "https://example.com/page"));
  const screen = await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBe(1);
  const before = box(screen);
  const width = before.getBoundingClientRect().width;

  emitNativeEvent("floatCard", { generation: 4, card: null });

  await expect.poll(() => screen.container.querySelector(".qr-card")).toBeNull();
  expect(box(screen)).toBe(before);
  expect(before.getBoundingClientRect().width).toBe(width);
  await frame();
  expect(native.layout).toHaveBeenCalledOnce();
});

test("Escape and the card's close button ask native to close the card", async () => {
  native.state.mockResolvedValue(qr(5, "https://example.com/page"));
  const screen = await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBe(1);

  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  await expect.poll(() => native.close.mock.calls.length).toBe(1);
  expect(native.close).toHaveBeenLastCalledWith(false);

  screen.container.querySelector<HTMLButtonElement>(".qr-head button")?.click();
  await expect.poll(() => native.close.mock.calls.length).toBe(2);
  // The card's own button is told apart from Escape, so native can log it.
  expect(native.close).toHaveBeenLastCalledWith(true);
});

test("other keys do not close the card", async () => {
  native.state.mockResolvedValue(qr(5, "https://example.com/page"));
  await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBe(1);

  window.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
  await frame();
  expect(native.close).not.toHaveBeenCalled();
});

const waiting = (id: string, body: string | null = null): McpServerApprovalV1 => ({
  id,
  app_label: "Claude Code",
  area: "mail",
  risk: "outward",
  label: `Send ${id}`,
  rows: [],
  body,
  expires_in_ms: 120_000,
});

test("an approval card is 420px wide and measured again for the next request", async () => {
  native.state.mockResolvedValue({ generation: 4, card: { kind: "approval" } });
  native.approvals.mockResolvedValue([waiting("a"), waiting("b", "one\ntwo\nthree")]);
  const screen = await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBeGreaterThan(0);
  const [generation, width, height] = native.layout.mock.calls.at(-1)!;
  expect([generation, width]).toEqual([4, 420]);

  emitNativeEvent("mcpServerApprovals", [waiting("b", "one\ntwo\nthree")]);
  await expect.element(screen.getByText("Claude Code wants to Send b")).toBeVisible();
  await expect.poll(() => native.layout.mock.calls.at(-1)![2]).toBeGreaterThan(height!);
  expect(native.layout.mock.calls.at(-1)!.slice(0, 2)).toEqual([4, 420]);
});

test("Escape denies the request first; the card closes once nothing waits", async () => {
  native.state.mockResolvedValue({ generation: 4, card: { kind: "approval" } });
  native.approvals.mockResolvedValue([waiting("a")]);
  await render(FloatApp);
  await expect.poll(() => native.layout.mock.calls.length).toBeGreaterThan(0);
  await new Promise((resolve) => setTimeout(resolve, 550));

  // A real key goes to the focused element, so the card's listener comes first.
  const escape = () =>
    document.activeElement!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    );
  escape();
  await expect.poll(() => native.decide.mock.calls.length).toBe(1);
  expect(native.decide).toHaveBeenCalledExactlyOnceWith({ id: "a", approve: false });
  expect(native.close).not.toHaveBeenCalled();

  emitNativeEvent("mcpServerApprovals", []);
  await expect.poll(() => native.close.mock.calls.length).toBe(1);
});
