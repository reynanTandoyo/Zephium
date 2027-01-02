import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/mini.css";
import type { TabView } from "$shared/ipc/bindings";
import MiniToolbar from "../components/MiniToolbar.svelte";

const tab: TabView = {
  id: "0190a5f2-0000-7000-8000-000000000001",
  projection_revision: "0000000000000000000000000000002a",
  title: "<b>Example</b>",
  url: "https://example.com/path",
  loading: false,
  can_go_back: true,
  can_go_forward: false,
  icon: null,
};

const props = () => ({
  tab: null as TabView | null,
  spaces: 1,
  pinned: false,
  maximized: false,
  frame: "lights" as "lights" | "controls",
  onAction: vi.fn(),
  onSpaceMenu: vi.fn(),
});

/** The same reads native's presentation check makes before the page shows. */
function nativeCheck(root: ParentNode, expected: TabView): boolean {
  const shell = root.querySelector<HTMLElement>("[data-zephium-mini-tab]");
  if (!shell || shell.dataset.zephiumMiniTab !== expected.id) return false;
  if (
    shell.dataset.zephiumTabUrl !== (expected.url ?? "") ||
    shell.dataset.zephiumProjectionRevision !== expected.projection_revision
  )
    return false;
  const label = shell.querySelector("[data-zephium-tab-label]");
  if (!label || label.textContent !== expected.title) return false;
  const address = shell.querySelector("[data-zephium-address]");
  return address?.textContent === new URL(expected.url!).host;
}

test("the toolbar shows the page so native's presentation check passes", async () => {
  const screen = await render(MiniToolbar, { ...props(), tab });
  expect(nativeCheck(screen.container, tab)).toBe(true);
  // An untrusted title is text, never markup.
  expect(screen.container.querySelector("b")).toBeNull();
});

test("the buttons ask for their page actions", async () => {
  const onAction = vi.fn();
  const screen = await render(MiniToolbar, { ...props(), tab, onAction });
  await expect.element(screen.getByRole("button", { name: "Forward" })).toBeDisabled();
  await screen.getByRole("button", { name: "Back" }).click();
  await screen.getByRole("button", { name: "Reload" }).click();
  await screen.getByRole("button", { name: "Open in Zephium" }).click();
  expect(onAction.mock.calls).toEqual([["back"], ["reload"], ["open_in_main"]]);
});

test("clicking the page's name asks to edit its address", async () => {
  const onAction = vi.fn();
  const screen = await render(MiniToolbar, { ...props(), tab, onAction });
  await screen.getByText("example.com").click();
  expect(onAction).toHaveBeenCalledWith("edit_address");
});

test("a page that can go to another space offers the choice", async () => {
  const onSpaceMenu = vi.fn();
  const one = await render(MiniToolbar, { ...props(), tab });
  expect(one.container.querySelector('[aria-haspopup="menu"]')).toBeNull();
  one.unmount();
  const screen = await render(MiniToolbar, { ...props(), tab, spaces: 2, onSpaceMenu });
  await screen.getByRole("button", { name: "Choose a space" }).click();
  expect(onSpaceMenu).toHaveBeenCalledOnce();
});

test("keep on top shows whether it is on and asks to toggle", async () => {
  const onAction = vi.fn();
  const off = await render(MiniToolbar, { ...props(), tab, onAction });
  const pin = off.getByRole("button", { name: "Keep on top" });
  await expect.element(pin).toHaveAttribute("aria-pressed", "false");
  await pin.click();
  expect(onAction).toHaveBeenCalledWith("keep_on_top");
  off.unmount();
  const on = await render(MiniToolbar, { ...props(), tab, pinned: true });
  await expect
    .element(on.getByRole("button", { name: "Keep on top" }))
    .toHaveAttribute("aria-pressed", "true");
});

test("only a frameless window draws its own minimize, maximize and close", async () => {
  const lights = await render(MiniToolbar, { ...props(), tab });
  expect(lights.container.querySelector(".window-button")).toBeNull();
  lights.unmount();
  const onAction = vi.fn();
  const screen = await render(MiniToolbar, { ...props(), tab, frame: "controls", onAction });
  const names = Array.from(screen.container.querySelectorAll(".mini-window-controls button")).map(
    (button) => button.getAttribute("aria-label"),
  );
  expect(names).toEqual(["Minimize", "Maximize", "Close"]);
  await screen.getByRole("button", { name: "Minimize" }).click();
  await screen.getByRole("button", { name: "Maximize" }).click();
  await screen.getByRole("button", { name: "Close" }).click();
  expect(onAction.mock.calls).toEqual([["minimize"], ["maximize"], ["close"]]);
});

test("the maximize button switches name and icon when maximized without moving its neighbours", async () => {
  const onAction = vi.fn();
  const screen = await render(MiniToolbar, { ...props(), tab, frame: "controls", onAction });
  const rectOf = (button: Element) => {
    const { left, top, width, height } = button.getBoundingClientRect();
    return { left, top, width, height };
  };
  const buttons = () =>
    Array.from(screen.container.querySelectorAll(".mini-window-controls button"));
  const before = buttons().map(rectOf);
  const maxButton = screen.getByRole("button", { name: "Maximize" });
  await expect.element(maxButton).toHaveAttribute("title", "Maximize");
  expect(maxButton.element().querySelectorAll("svg path")).toHaveLength(1);

  await screen.rerender({ ...props(), tab, frame: "controls", maximized: true, onAction });
  const restoreButton = screen.getByRole("button", { name: "Restore Down" });
  await expect.element(restoreButton).toHaveAttribute("title", "Restore Down");
  expect(restoreButton.element().querySelectorAll("svg path")).toHaveLength(2);
  expect(screen.container.querySelector('[aria-label="Maximize"]')).toBeNull();
  expect(buttons().map(rectOf)).toEqual(before);

  await restoreButton.click();
  expect(onAction).toHaveBeenCalledWith("maximize");
});

test("double clicking the toolbar bar asks to maximize only with frame controls, never on buttons", async () => {
  const onAction = vi.fn();
  const screen = await render(MiniToolbar, { ...props(), tab, frame: "controls", onAction });
  const header = screen.container.querySelector<HTMLElement>(".mini-toolbar")!;
  header.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, detail: 2 }));
  expect(onAction.mock.calls).toEqual([["maximize"]]);

  const reload = screen.getByRole("button", { name: "Reload" }).element();
  reload.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, detail: 2 }));
  expect(onAction.mock.calls).toEqual([["maximize"]]);
  screen.unmount();

  const onLightsAction = vi.fn();
  const lights = await render(MiniToolbar, {
    ...props(),
    tab,
    frame: "lights",
    onAction: onLightsAction,
  });
  const lightsHeader = lights.container.querySelector<HTMLElement>(".mini-toolbar")!;
  lightsHeader.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, detail: 2 }));
  expect(onLightsAction).not.toHaveBeenCalled();
});

test("a loading page shows a progress line, and nothing once it loaded", async () => {
  const loading = await render(MiniToolbar, { ...props(), tab: { ...tab, loading: true } });
  await expect.element(loading.getByRole("progressbar")).toBeInTheDocument();
  loading.unmount();
  const loaded = await render(MiniToolbar, { ...props(), tab });
  expect(loaded.container.querySelector('[role="progressbar"]')).toBeNull();
});

test("without a page, only reload's neighbours and the window stay usable", async () => {
  const screen = await render(MiniToolbar, { ...props(), frame: "controls" });
  await expect.element(screen.getByRole("button", { name: "Open in Zephium" })).toBeDisabled();
  await expect.element(screen.getByRole("button", { name: "Reload" })).toBeDisabled();
  await expect.element(screen.getByRole("button", { name: "Close" })).toBeEnabled();
  expect(screen.container.querySelector("[data-zephium-mini-tab]")).toBeNull();
});

test("in a 640px window with frame controls, the toolbar and window buttons stay inside the top 40px", async () => {
  const host = document.createElement("div");
  host.style.width = "760px";
  host.style.height = "640px";
  document.body.appendChild(host);
  try {
    const screen = await render(MiniToolbar, {
      target: host,
      props: { ...props(), tab, frame: "controls" },
    });
    const hostTop = host.getBoundingClientRect().top;
    const toolbar = screen.container.querySelector<HTMLElement>(".mini-toolbar")!;
    expect(toolbar.getBoundingClientRect().height).toBe(40);
    for (const name of ["Minimize", "Maximize", "Close"]) {
      const rect = screen.getByRole("button", { name }).element().getBoundingClientRect();
      expect(rect.height).toBeGreaterThan(0);
      expect(rect.top - hostTop).toBeGreaterThanOrEqual(0);
      expect(rect.bottom - hostTop).toBeLessThanOrEqual(40);
    }
    screen.unmount();
  } finally {
    host.remove();
  }
});
