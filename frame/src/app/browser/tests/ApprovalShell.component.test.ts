import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type {
  FloatAnchorV1,
  FloatCardV1,
  McpServerApprovalV1,
  SidebarNodeView,
} from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import * as sidebar from "$session/sidebar-mode.svelte";
import Shell from "../Shell.svelte";

const native = vi.hoisted(() => ({
  open: vi.fn<(card: FloatCardV1, anchor: FloatAnchorV1) => Promise<boolean>>(),
}));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$features/tools", () => ({ loadToolSlot: () => import("./SplitToolStub.svelte") }));
vi.mock("$features/notes", () => ({ loadNotesPage: () => import("./StageStub.svelte") }));
vi.mock("$shared/lib/motion", async (original) => ({
  ...(await original<typeof import("$shared/lib/motion")>()),
  reducedMotion: () => true,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    floatCardOpen: native.open,
    floatCardClose: async () => {},
    mcpServerApprovals: async () => [],
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    sidebarSetHidden: async () => {},
    sidebarSetWidth: async () => {},
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
  });
});

const waiting = (id: string): McpServerApprovalV1 => ({
  id,
  app_label: "Claude Code",
  area: "mail",
  risk: "outward",
  label: `Send ${id}`,
  rows: [],
  body: null,
  expires_in_ms: 120_000,
});

const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(null)));

beforeEach(async () => {
  vi.clearAllMocks();
  native.open.mockResolvedValue(true);
  vi.stubGlobal("requestIdleCallback", () => 0);
  vi.stubGlobal("cancelIdleCallback", () => {});
  await page.viewport(900, 700);
  await surface.init();
  await tabs.init();
  await uiCommands.init();
  emitNativeEvent("uiCommand", "test.reset");
  sidebar.setMode("default");
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(101),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: [
      {
        id: "a",
        parent_id: null,
        section: "today",
        kind: { type: "tab", tab_id: "a" },
      },
    ] as SidebarNodeView[],
    tabs: [tabFixture({ id: "a", title: "Tab a", projection_revision: revision(101) })],
    active: "a",
    split_group: null,
  });
});

afterEach(async () => {
  await cleanup();
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

test("each request opens the card once, and Review opens it again", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.poll(() => native.open.mock.calls.length).toBe(1);
  expect(native.open).toHaveBeenCalledWith({ kind: "approval" }, { type: "page" });

  // The same request announced again, or the window focused again: nothing.
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  window.dispatchEvent(new FocusEvent("focus"));
  await frame();
  await frame();
  expect(native.open).toHaveBeenCalledOnce();

  await screen.getByRole("button", { name: "Review" }).click();
  await expect.poll(() => native.open.mock.calls.length).toBe(2);

  emitNativeEvent("mcpServerApprovals", [waiting("b")]);
  await expect.poll(() => native.open.mock.calls.length).toBe(3);
});

test("a card refused behind another app opens at the next announcement, once", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  native.open.mockResolvedValue(false);
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.element(screen.getByText("Claude Code asks: Send a")).toBeVisible();
  await expect.poll(() => native.open.mock.calls.length).toBe(1);

  // Zephium is in front again: Rust announces the list once more.
  native.open.mockResolvedValue(true);
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.poll(() => native.open.mock.calls.length).toBe(2);
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await frame();
  await frame();
  expect(native.open).toHaveBeenCalledTimes(2);
});

test("a request that arrives while the card is being opened is offered too", async () => {
  await render(Shell);
  let taken: (value: boolean) => void = () => {};
  native.open.mockReturnValueOnce(new Promise<boolean>((resolve) => (taken = resolve)));
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.poll(() => native.open.mock.calls.length).toBe(1);
  emitNativeEvent("mcpServerApprovals", [waiting("a"), waiting("b")]);
  await frame();
  expect(native.open).toHaveBeenCalledOnce();
  taken(true);
  await expect.poll(() => native.open.mock.calls.length).toBe(2);
});

test("without a tab list a small sign opens the card again", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.element(screen.getByRole("button", { name: "Review" })).toBeVisible();
  expect(screen.container.querySelector("[data-mcp-approval-waiting]")).toBeNull();
  await expect.poll(() => native.open.mock.calls.length).toBe(1);

  sidebar.setMode("compact");
  const sign = screen.getByRole("button", { name: "Claude Code asks: Send a" });
  await expect.element(sign).toBeVisible();
  await sign.click();
  await expect.poll(() => native.open.mock.calls.length).toBe(2);
});

test("the notice comes and goes over the tab list without moving it", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  const rects = () =>
    [".browser-sidebar", ".address-field", ".sidebar-mode-body", "[data-zephium-tab-label]"].map(
      (selector) => {
        const box = screen.container.querySelector(selector)!.getBoundingClientRect();
        return [box.x, box.y, box.width, box.height];
      },
    );
  const before = rects();
  emitNativeEvent("mcpServerApprovals", [waiting("a")]);
  await expect.element(screen.getByText("Claude Code asks: Send a")).toBeVisible();
  expect(rects()).toEqual(before);
  emitNativeEvent("mcpServerApprovals", []);
  await expect.element(screen.getByText("Claude Code asks: Send a")).not.toBeInTheDocument();
  expect(rects()).toEqual(before);
});
