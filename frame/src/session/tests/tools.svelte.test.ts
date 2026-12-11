import { beforeEach, expect, it, vi } from "vitest";
const host = vi.hoisted(() => ({
  page: null as string | null,
  open: vi.fn(),
  extent: vi.fn(),
  stop: vi.fn(),
  listener: null as ((event: { payload: string }) => void) | null,
  listen: vi.fn(),
}));
vi.mock("$domain/surface", () => ({
  surface: {
    currentPage: () => host.page,
    open: host.open,
    isModePage: (page: string | null) => page === "work" || page === "mail" || page === "calendar",
  },
}));
vi.mock("../sidebar-mode.svelte", () => ({ setPanelExtent: host.extent }));
vi.mock("$shared/ipc/native-events", () => ({ events: { uiCommand: { listen: host.listen } } }));
beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  host.page = null;
  host.listener = null;
  host.listen.mockImplementation((listener: typeof host.listener) => {
    host.listener = listener;
    return Promise.resolve(host.stop);
  });
});
it("opens at once and widens the column in the same step", async () => {
  const tools = await import("../tools.svelte");
  const first = tools.init();
  expect(tools.init()).toBe(first);
  await first;
  tools.open("notes");
  expect(tools.activeTool()).toBe("notes");
  expect(host.extent).toHaveBeenCalledWith(336);
  tools.close();
  expect(tools.activeTool()).toBeNull();
  expect(host.extent).toHaveBeenLastCalledWith(0);
  tools.dispose();
  expect(host.stop).toHaveBeenCalledOnce();
});
it("the assistant takes a wider panel than a list, and gives it back on switching", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  tools.open("ai");
  expect(host.extent).toHaveBeenLastCalledWith(372);
  tools.open("notes");
  expect(host.extent).toHaveBeenLastCalledWith(336);
  tools.dispose();
});
it("explicit close invalidates a queued tool before browser return settles", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "settings";
  tools.open("notes");
  tools.close();
  host.page = null;
  host.listener?.({ payload: "browser.return" });
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});
it("releases a subscription that resolves after disposal", async () => {
  let finish!: (stop: () => void) => void;
  host.listen.mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const tools = await import("../tools.svelte");
  const pending = tools.init();
  tools.dispose();
  finish(host.stop);
  await pending;
  expect(host.stop).toHaveBeenCalledOnce();
});

it.each(["mail", "calendar", "work", "settings"])(
  "Ask from %s stays on the page and lies over it",
  async (page) => {
    const tools = await import("../tools.svelte");
    await tools.init();
    host.page = page;
    tools.open("ai");
    expect(host.open).not.toHaveBeenCalled();
    expect(tools.activeTool()).toBe("ai");
    expect(tools.overPage()).toBe(true);
    expect(host.extent).toHaveBeenLastCalledWith(0);
    host.listener?.({ payload: "tool.ai" });
    expect(tools.activeTool()).toBeNull();
    expect(tools.overPage()).toBe(false);
    expect(host.open).not.toHaveBeenCalled();
    tools.dispose();
  },
);
it("Ask in Browse is unchanged and not over a page", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  tools.open("ai");
  expect(tools.overPage()).toBe(false);
  expect(host.extent).toHaveBeenLastCalledWith(372);
  host.listener?.({ payload: "tool.ai" });
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});
it("Ask follows the page between a mode and Browse and keeps open between modes", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "mail";
  tools.open("ai");
  tools.followPage(true);
  expect(tools.overPage()).toBe(true);
  tools.followPage(false);
  expect(tools.overPage()).toBe(false);
  expect(host.extent).toHaveBeenLastCalledWith(372);
  expect(tools.activeTool()).toBe("ai");
  tools.dispose();
});
it.each([
  ["mail", "notes"],
  ["mail", "tasks"],
  ["mail", "time"],
  ["mail", "history"],
  ["mail", "downloads"],
  ["mail", "bookmarks"],
  ["calendar", "tasks"],
  ["calendar", "downloads"],
  ["work", "notes"],
  ["work", "bookmarks"],
] as const)("%s keeps its view when %s opens and lies the tool over it", async (page, kind) => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = page;
  tools.open(kind);
  expect(host.open).not.toHaveBeenCalled();
  expect(tools.activeTool()).toBe(kind);
  expect(tools.overPage()).toBe(true);
  expect(host.extent).toHaveBeenLastCalledWith(0);
  // Its own command closes it again without leaving the page.
  host.listener?.({ payload: `tool.${kind}` });
  expect(tools.activeTool()).toBeNull();
  expect(host.open).not.toHaveBeenCalled();
  tools.dispose();
});
it("Tasks in Work stays the canvas's own panel and never leaves Work", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "work";
  tools.open("tasks");
  expect(host.open).not.toHaveBeenCalled();
  expect(tools.overPage()).toBe(false);
  tools.dispose();
});
it("a tool from Settings still queues Browse", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "settings";
  tools.open("notes");
  expect(host.open).toHaveBeenCalledWith(null);
  expect(tools.activeTool()).toBeNull();
  expect(tools.overPage()).toBe(false);
  tools.dispose();
});
it("a tool over a mode follows the page back to the column and is replaced by a full page", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "calendar";
  tools.open("tasks");
  tools.followPage(false);
  expect(tools.overPage()).toBe(false);
  expect(host.extent).toHaveBeenLastCalledWith(336);
  tools.followPage(true);
  host.listener?.({ payload: "browser.tasks" });
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});
it("a page command does not close Ask lying over a mode", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "mail";
  tools.open("ai");
  host.listener?.({ payload: "browser.settings" });
  expect(tools.activeTool()).toBe("ai");
  tools.dispose();
});
