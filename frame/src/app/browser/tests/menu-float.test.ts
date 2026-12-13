import { afterEach, expect, test, vi } from "vitest";

const chromeMenuFloat = vi.fn(async (_rects: unknown): Promise<void> => {});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ chromeMenuFloat });
});

afterEach(() => {
  chromeMenuFloat.mockClear();
});

test("the open menu's rectangles reach native in order, and nothing after uninstall", async () => {
  const { installMenuFloat } = await import("../menu-float");
  const { reportMenuRects } = await import("$shared/ui/Menu/float");

  const uninstall = installMenuFloat();
  const rect = { x: 1, y: 2, width: 3, height: 4 };
  reportMenuRects([rect]);
  reportMenuRects([]);
  expect(chromeMenuFloat.mock.calls).toEqual([[[rect]], [[]]]);

  uninstall();
  reportMenuRects([rect]);
  expect(chromeMenuFloat).toHaveBeenCalledTimes(2);
});

test("a refused native call never breaks the menu", async () => {
  chromeMenuFloat.mockRejectedValueOnce(new Error("refused"));
  const { installMenuFloat } = await import("../menu-float");
  const { reportMenuRects } = await import("$shared/ui/Menu/float");
  const uninstall = installMenuFloat();
  expect(() => reportMenuRects([{ x: 0, y: 0, width: 1, height: 1 }])).not.toThrow();
  await Promise.resolve();
  uninstall();
});
