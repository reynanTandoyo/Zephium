import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { layout } from "$domain/layout";
import { emitNativeEvent } from "$shared/testing/native-events";
import GlanceBar from "../components/GlanceBar.svelte";

const native = vi.hoisted(() => ({
  act: vi.fn(async (_action: string, _generation: number) => {}),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ glanceAction: native.act });
});

afterEach(async () => {
  await cleanup();
  layout.dispose();
  vi.clearAllMocks();
});

const glance = (patch: Record<string, unknown> = {}) => ({
  tab: "g1",
  title: "An article",
  host: "example.org",
  toolbar: { x: 8, y: 60, width: 380, height: 40 },
  loading: false,
  generation: 7,
  popout: false,
  ...patch,
});

async function show(value: ReturnType<typeof glance> | null) {
  await layout.init();
  emitNativeEvent("layoutChanged", {
    dividers: [],
    work_pane: null,
    glance: value,
  });
}

test("nothing is drawn while no glance stands over the page", async () => {
  await show(null);
  const screen = await render(GlanceBar);
  await expect.element(screen.getByRole("toolbar")).not.toBeInTheDocument();
});

test("the toolbar stands in the cut-out Rust opened and names the page", async () => {
  await show(glance());
  const screen = await render(GlanceBar);
  const bar = screen.getByRole("toolbar", { name: "Link preview" });
  await expect.element(bar).toBeVisible();
  const box = bar.element().getBoundingClientRect();
  expect([box.left, box.top, box.width, box.height]).toEqual([8, 60, 380, 40]);
  await expect.element(screen.getByText("An article")).toBeVisible();
  await expect.element(screen.getByText("example.org")).toBeVisible();
});

test("each way out names the glance it was drawn for", async () => {
  await show(glance({ generation: 11 }));
  const screen = await render(GlanceBar);
  await screen.getByRole("button", { name: "Open as tab" }).click();
  await screen.getByRole("button", { name: "Open in split" }).click();
  await screen.getByRole("button", { name: "Close preview" }).click();
  expect(native.act.mock.calls).toEqual([
    ["open_as_tab", 11],
    ["open_in_split", 11],
    ["close", 11],
  ]);
});

test("an extension's passkey page goes by the extension's name and has no split", async () => {
  await show(glance({ title: "Log in with passkey?", host: "Bitwarden", popout: true }));
  const screen = await render(GlanceBar);
  await expect.element(screen.getByRole("toolbar", { name: "Bitwarden" })).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Open in split" }))
    .not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Open as tab" }).click();
  await screen.getByRole("button", { name: "Close" }).click();
  expect(native.act.mock.calls).toEqual([
    ["open_as_tab", 7],
    ["close", 7],
  ]);
});

test("a page titled like its extension is named once", async () => {
  await show(glance({ title: "Bitwarden", host: "Bitwarden", popout: true }));
  const screen = await render(GlanceBar);
  await expect.element(screen.getByText("Bitwarden")).toBeVisible();
  expect(screen.getByText("Bitwarden").elements()).toHaveLength(1);
});

test("Escape closes the glance, and does nothing when none is up", async () => {
  await show(glance({ generation: 3 }));
  await render(GlanceBar);
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  expect(native.act).toHaveBeenCalledWith("close", 3);
  native.act.mockClear();
  emitNativeEvent("layoutChanged", {
    dividers: [],
    work_pane: null,
    glance: null,
  });
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  expect(native.act).not.toHaveBeenCalled();
});

test("a toolbar rect that is not finite draws nothing", async () => {
  await show(glance({ toolbar: { x: null, y: 60, width: 380, height: 40 } }));
  const screen = await render(GlanceBar);
  await expect.element(screen.getByRole("toolbar")).not.toBeInTheDocument();
});

test("a page without a title shows its host, and none shows the loading word", async () => {
  await show(glance({ title: "", host: "example.org" }));
  const screen = await render(GlanceBar);
  await expect.element(screen.getByText("example.org")).toBeVisible();
  emitNativeEvent("layoutChanged", {
    dividers: [],
    work_pane: null,
    glance: glance({ title: "", host: "" }),
  });
  await expect.element(screen.getByText("Loading")).toBeVisible();
});
