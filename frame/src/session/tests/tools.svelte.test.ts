import { beforeEach, expect, it, vi } from "vitest";
const host = vi.hoisted(() => ({
  page: null as string | null,
  open: vi.fn(),
  close: vi.fn(),
  extent: vi.fn(),
  stop: vi.fn(),
  listener: null as ((event: { payload: string }) => void) | null,
  listen: vi.fn(),
}));
vi.mock("$domain/surface", () => ({
  surface: {
    currentPage: () => host.page,
    open: host.open,
    close: host.close,
    isModePage: (page: string | null) => page === "work" || page === "mail" || page === "calendar",
  },
}));
vi.mock("../sidebar-mode.svelte", () => ({ setPanelExtent: host.extent }));
vi.mock("$shared/ipc/native-events", () => ({ events: { uiCommand: { listen: host.listen } } }));
/** The tools land after the announcement has reached every listener (T-762). */
const landed = () => new Promise<void>((resolve) => queueMicrotask(resolve));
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
// T-837: Resources is a tool like Time, with a full page of its own.
it("tool.resources opens the Resources tool and a second one closes it", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.listener?.({ payload: "tool.resources" });
  expect(tools.activeTool()).toBe("resources");
  expect(host.extent).toHaveBeenLastCalledWith(336);
  host.listener?.({ payload: "tool.resources" });
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});
it("browser.resources clears an open tool for its full page", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  tools.open("resources");
  host.listener?.({ payload: "browser.resources" });
  expect(tools.activeTool()).toBeNull();
  expect(host.extent).toHaveBeenLastCalledWith(0);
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

// T-793: Ask has a full page too; the panel gives way to it wherever it was.
it.each([null, "mail", "settings"])("Ask from %s gives way to its own full page", async (page) => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = page;
  tools.open("ai");
  host.listener?.({ payload: "browser.ask" });
  expect(tools.activeTool()).toBeNull();
  expect(host.extent).toHaveBeenLastCalledWith(0);
  tools.dispose();
});

it("Ask's full page docks back into the panel of the view it was opened over", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "ask";
  tools.dock("ai");
  expect(host.close).toHaveBeenCalledOnce();
  expect(tools.activeTool()).toBeNull();
  host.listener?.({ payload: "browser.mail" });
  await landed();
  expect(tools.activeTool()).toBe("ai");
  expect(tools.overPage()).toBe(true);
  tools.dispose();
});

it("Ask's own shortcut on its full page brings it back to Browse as the panel", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "ask";
  host.listener?.({ payload: "tool.ai" });
  expect(host.open).toHaveBeenCalledWith(null);
  host.listener?.({ payload: "browser.return" });
  host.page = null;
  await landed();
  expect(tools.activeTool()).toBe("ai");
  expect(tools.overPage()).toBe(false);
  expect(host.extent).toHaveBeenLastCalledWith(372);
  tools.dispose();
});

// T-742 (DEC-075): a full-page tool turns back into the panel of the view it was opened over.
it("docking returns to Browse and opens the tool in the column", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "downloads";
  tools.dock("downloads");
  expect(host.close).toHaveBeenCalledOnce();
  // Nothing opens until the page has actually closed.
  expect(tools.activeTool()).toBeNull();
  host.page = null;
  host.listener?.({ payload: "browser.return" });
  await landed();
  expect(tools.activeTool()).toBe("downloads");
  expect(tools.overPage()).toBe(false);
  expect(host.extent).toHaveBeenLastCalledWith(336);
  tools.dispose();
});

it.each(["mail", "calendar", "work"])(
  "docking returns to %s and the tool lies over it",
  async (mode) => {
    const tools = await import("../tools.svelte");
    await tools.init();
    host.page = "history";
    tools.dock("history");
    // The page is not read back when the mode is announced, so a late projection does not matter.
    host.listener?.({ payload: `browser.${mode}` });
    await landed();
    expect(tools.activeTool()).toBe("history");
    expect(tools.overPage()).toBe(true);
    expect(host.extent).toHaveBeenLastCalledWith(0);
    expect(host.open).not.toHaveBeenCalled();
    tools.dispose();
  },
);

it("Tasks docked to Work stands in Work's own panel, not as a sheet", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "tasks";
  tools.dock("tasks");
  host.listener?.({ payload: "browser.work" });
  await landed();
  expect(tools.activeTool()).toBe("tasks");
  expect(tools.overPage()).toBe(false);
  tools.dispose();
});

it("a failed return does not open the tool later", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "time";
  tools.dock("time");
  host.listener?.({ payload: "browser.return-failed" });
  host.listener?.({ payload: "browser.mail" });
  host.listener?.({ payload: "browser.return" });
  await landed();
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});

it("a queued dock is dropped when another page is asked for instead", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "downloads";
  tools.dock("downloads");
  host.listener?.({ payload: "browser.settings" });
  host.listener?.({ payload: "browser.calendar" });
  await landed();
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});

// T-762: the tools listener starts before the surface's, and the surface's flushSync runs
// pending effects before it records the page. A tool placed while the announcement is still
// being delivered is seen by the sidebar on the page being left and closed.
it.each(["mail", "calendar", "work"])(
  "a docked tool lands on %s only after the announcement has reached every listener",
  async (mode) => {
    const tools = await import("../tools.svelte");
    await tools.init();
    host.page = "notes";
    tools.dock("notes");
    host.listener?.({ payload: `browser.${mode}` });
    // Still inside the dispatch: the surface has not recorded the page yet.
    expect(tools.activeTool()).toBeNull();
    host.page = mode;
    await landed();
    expect(tools.activeTool()).toBe("notes");
    expect(tools.overPage()).toBe(true);
    tools.dispose();
  },
);

it("a tool asked for from a page lands in Browse without asking for Browse again", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "settings";
  tools.open("notes");
  expect(host.open).toHaveBeenCalledOnce();
  // The surface's listener has not yet seen the return when this one runs.
  host.listener?.({ payload: "browser.return" });
  host.page = null;
  await landed();
  expect(tools.activeTool()).toBe("notes");
  expect(tools.overPage()).toBe(false);
  expect(host.open).toHaveBeenCalledOnce();
  tools.dispose();
});

it("closing the tool before a dock lands keeps it closed", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "tasks";
  tools.dock("tasks");
  host.listener?.({ payload: "browser.calendar" });
  tools.close();
  await landed();
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});

it("a page announced in the same dispatch drops a dock still landing", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "time";
  tools.dock("time");
  host.listener?.({ payload: "browser.mail" });
  host.listener?.({ payload: "browser.settings" });
  await landed();
  expect(tools.activeTool()).toBeNull();
  tools.dispose();
});

it("a dock landing after disposal does nothing", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  host.page = "history";
  tools.dock("history");
  host.listener?.({ payload: "browser.calendar" });
  tools.dispose();
  await landed();
  expect(tools.activeTool()).toBeNull();
});
it("a pinned site opens the column beside Browse at the list width (fork T-957)", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  expect(tools.openWeb()).toBe(true);
  expect(tools.activeTool()).toBe("web");
  expect(host.extent).toHaveBeenLastCalledWith(336);
  expect(tools.overPage()).toBe(false);
  tools.open("notes");
  expect(tools.activeTool()).toBe("notes");
  tools.close();
  tools.dispose();
});
it("a pinned site never lies over a page: it opens only beside Browse and leaves with one", async () => {
  const tools = await import("../tools.svelte");
  await tools.init();
  for (const page of ["work", "mail", "calendar", "settings", "history"]) {
    host.page = page;
    expect(tools.openWeb(), page).toBe(false);
    expect(tools.activeTool(), page).toBeNull();
  }
  host.page = null;
  tools.openWeb();
  tools.followPage(true);
  expect(tools.activeTool()).toBeNull();
  expect(host.extent).toHaveBeenLastCalledWith(0);
  tools.dispose();
});
