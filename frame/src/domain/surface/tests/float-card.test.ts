import { beforeEach, expect, it, vi } from "vitest";
import type { FloatAnchorV1, FloatCardV1 } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  open: vi.fn((_card: FloatCardV1, _anchor: FloatAnchorV1) => Promise.resolve(true)),
  close: vi.fn(() => Promise.resolve()),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ floatCardOpen: native.open, floatCardClose: native.close });
});

const card: FloatCardV1 = { kind: "qr", url: "https://example.com/" };
const anchor: FloatAnchorV1 = { type: "page" };
const settle = () => new Promise((resolve) => setTimeout(resolve));

let openFloatCard: typeof import("../float-card").openFloatCard;
let closeFloatCard: typeof import("../float-card").closeFloatCard;

beforeEach(async () => {
  // Each test starts with a fresh module, so the open flag never leaks.
  vi.resetModules();
  native.open.mockClear();
  native.open.mockImplementation(async () => true);
  native.close.mockClear();
  native.close.mockImplementation(async () => undefined);
  ({ openFloatCard, closeFloatCard } = await import("../float-card"));
});

it("sends one native close after a card was opened", async () => {
  expect(await openFloatCard(card, anchor)).toBe(true);
  expect(native.open.mock.calls).toEqual([[card, anchor]]);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).toHaveBeenCalledTimes(1);
  // The main window never claims the card's own button.
  expect(native.close).toHaveBeenCalledWith(null);
});

it("sends nothing when no card is open", async () => {
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).not.toHaveBeenCalled();
});

it("closing twice after one open sends one close", async () => {
  await openFloatCard(card, anchor);
  expect(await closeFloatCard()).toBe(true);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).toHaveBeenCalledTimes(1);
});

it("a refused open leaves the flag off, so a close sends nothing", async () => {
  native.open.mockImplementationOnce(async () => false);
  expect(await openFloatCard(card, anchor)).toBe(false);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).not.toHaveBeenCalled();
});

it("a failed open resolves false without throwing and leaves nothing to close", async () => {
  native.open.mockImplementationOnce(async () => {
    throw new Error("ipc unavailable");
  });
  expect(await openFloatCard(card, anchor)).toBe(false);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).not.toHaveBeenCalled();
});

it("a refused open after an open keeps the earlier card closable", async () => {
  await openFloatCard(card, anchor);
  native.open.mockImplementationOnce(async () => false);
  expect(await openFloatCard(card, anchor)).toBe(false);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).toHaveBeenCalledTimes(1);
});

it("a failed close resolves false and a later close retries", async () => {
  await openFloatCard(card, anchor);
  native.close.mockImplementationOnce(async () => {
    throw new Error("ipc unavailable");
  });
  expect(await closeFloatCard()).toBe(false);
  expect(await closeFloatCard()).toBe(true);
  expect(native.close).toHaveBeenCalledTimes(2);
});

it("a close asked while the open is pending waits, then closes the card it opened", async () => {
  let admit: (value: boolean) => void = () => undefined;
  native.open.mockImplementationOnce(() => new Promise<boolean>((resolve) => (admit = resolve)));
  const opened = openFloatCard(card, anchor);
  const closed = closeFloatCard();
  await settle();
  expect(native.close).not.toHaveBeenCalled();
  admit(true);
  expect(await opened).toBe(true);
  expect(await closed).toBe(true);
  expect(native.close).toHaveBeenCalledTimes(1);
});
