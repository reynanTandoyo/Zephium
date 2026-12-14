import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { layout } from "$domain/layout";
import { emitNativeEvent } from "$shared/testing/native-events";
import Harness from "./WebPanelHarness.svelte";

const native = vi.hoisted(() => ({
  show: vi.fn(async (_url: string, _rect: unknown) => {}),
  setRect: vi.fn(async (_rect: unknown, _generation: number) => {}),
  hide: vi.fn(async () => {}),
  open: vi.fn(async (_url: string, _foreground: boolean) => ({ accepted: true })),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webPanelShow: native.show,
    webPanelSetRect: native.setRect,
    webPanelHide: native.hide,
    browserOpenUrl: native.open as never,
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
  });
});

const URL_A = "https://chat.example.com/room";

afterEach(async () => {
  await cleanup();
  layout.dispose();
  vi.clearAllMocks();
});

const panel = (patch: Record<string, unknown> = {}) => ({
  tab: "w1",
  title: "Team chat",
  presented: true,
  generation: 4,
  ...patch,
});

async function emit(web_panel: ReturnType<typeof panel> | null) {
  await layout.init();
  emitNativeEvent("layoutChanged", { dividers: [], work_pane: null, glance: null, web_panel });
}

const props = () => ({ url: URL_A, onclose: vi.fn(), onunpin: vi.fn() });

test("the slot reports where it stands so Rust can lay the page over it", async () => {
  const screen = await render(Harness, props());
  await vi.waitFor(() => expect(native.show).toHaveBeenCalledOnce());
  const [url, rect] = native.show.mock.calls[0] as [
    string,
    { x: number; y: number; width: number; height: number },
  ];
  expect(url).toBe(URL_A);
  // The slot is the box under the 44px head, inside the column the harness gives it.
  expect(rect.x).toBe(64);
  expect(rect.width).toBe(336);
  expect(rect.y).toBe(40 + 44);
  expect(rect.height).toBe(600 - 44);
  await expect.element(screen.getByRole("region")).toBeVisible();
});

test("the head names the page and the page's own title replaces the address host", async () => {
  await emit(panel({ title: "Team chat" }));
  const screen = await render(Harness, props());
  await expect.element(screen.getByRole("heading", { name: "Team chat" })).toBeVisible();
});

test("a column that moves is followed with the generation Rust projected", async () => {
  await emit(panel({ generation: 9 }));
  await render(Harness, props());
  await vi.waitFor(() => expect(native.show).toHaveBeenCalledOnce());
  const host = document.querySelector<HTMLElement>("div[style*='position: absolute']");
  expect(host).not.toBeNull();
  host!.style.left = "90px";
  await vi.waitFor(() => expect(native.setRect).toHaveBeenCalled());
  const [rect, generation] = native.setRect.mock.calls.at(-1) as [{ x: number }, number];
  expect(rect.x).toBe(90);
  expect(generation).toBe(9);
});

test("the buttons open the site as a tab, unpin it, or close the panel", async () => {
  const given = props();
  const screen = await render(Harness, given);
  await screen.getByRole("button", { name: "Open as tab" }).click();
  expect(native.open).toHaveBeenCalledWith(URL_A, true);
  expect(given.onclose).toHaveBeenCalledOnce();
  await screen.getByRole("button", { name: "Unpin side panel" }).click();
  expect(given.onunpin).toHaveBeenCalledWith(URL_A);
  await screen.getByRole("button", { name: "Close side panel" }).click();
  expect(given.onclose).toHaveBeenCalledTimes(2);
});

test("leaving hides the page so the column gives its space back", async () => {
  await render(Harness, props());
  await vi.waitFor(() => expect(native.show).toHaveBeenCalled());
  await cleanup();
  expect(native.hide).toHaveBeenCalledOnce();
});

test("until the page is presented the slot says it is loading, at the size it will have", async () => {
  await emit(panel({ presented: false }));
  const screen = await render(Harness, props());
  await expect.element(screen.getByRole("status")).toHaveTextContent("Loading");
  await emit(panel({ presented: true }));
  await expect.element(screen.getByRole("status")).not.toBeInTheDocument();
});
