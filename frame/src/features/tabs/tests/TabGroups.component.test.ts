import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { flushSync } from "svelte";
import "$styles/global.css";
import type { ItemsState, SidebarNodeView, SplitGroupView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs, tabGroups } from "$domain/tabs";
import { remembered } from "$domain/remembered";
import TabList from "../components/TabList.svelte";
import TabMenu from "../components/TabMenu.svelte";
import SidebarBody from "../components/SidebarBody.svelte";
import { sidebarTree } from "../lib/sidebar-model";

const rememberedNative = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
const native = vi.hoisted(() => ({
  run: vi.fn(async (_request: unknown) => ({ accepted: true, operation_id: null })),
  menu: vi.fn(async (_id: string, _action: string, _capture: string | null) => ({
    accepted: true,
    operation_id: null,
  })),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    tabsBootstrap: async () => {},
    tabGroupsRun: native.run,
    tabMenuRun: native.menu,
    tabMenuPopup: async () => true,
    tabDragOver: async () => {},
    swipeRegion: async () => false,
    settingGet: rememberedNative.get,
    settingSet: rememberedNative.set,
  });
});

beforeEach(() => {
  rememberedNative.stored = null;
  rememberedNative.writes.length = 0;
  remembered.dispose();
  tabGroups.takeExpectedGroup();
});

afterEach(() => {
  tabs.dispose();
  remembered.dispose();
  vi.clearAllMocks();
});

let sequence = 5000;
const all = ["a", "b", "c", "d"].map((id) => tabFixture({ id, title: `Tab ${id}` }));

/** a, then the group G (b, c), then d. */
const grouped: SidebarNodeView[] = [
  { id: "a", parent_id: null, section: "today", kind: { type: "tab", tab_id: "a" } },
  { id: "G", parent_id: null, section: "today", kind: { type: "folder", name: "Research" } },
  { id: "b", parent_id: "G", section: "today", kind: { type: "tab", tab_id: "b" } },
  { id: "c", parent_id: "G", section: "today", kind: { type: "tab", tab_id: "c" } },
  { id: "d", parent_id: null, section: "today", kind: { type: "tab", tab_id: "d" } },
];

function snapshot(nodes: SidebarNodeView[], split: SplitGroupView | null = null): ItemsState {
  return {
    projection_revision: revision(++sequence),
    profile: null,
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes,
    tabs: all.map((tab) => ({ ...tab, projection_revision: revision(++sequence) })),
    active: "a",
    split_group: split,
  };
}

async function list(nodes: SidebarNodeView[] = grouped, split: SplitGroupView | null = null) {
  await page.viewport(300, 500);
  await tabs.init();
  const state = snapshot(nodes, split);
  flushSync(() => emitNativeEvent("itemsChanged", state));
  const tree = sidebarTree(nodes, state.tabs);
  const screen = await render(TabList, {
    entries: tree.today,
    section: "today",
    label: "Open tabs",
    splitting: false,
    onSelect: tabs.activate,
  });
  const header = () => screen.container.querySelector<HTMLElement>("[data-tab-group]")!;
  const toggle = () => header().querySelector<HTMLButtonElement>(".group-toggle")!;
  const row = (id: string) =>
    screen.container.querySelector<HTMLElement>(`[data-zephium-tab-id="${id}"]`)!;
  const rerender = (next: SidebarNodeView[], nextSplit: SplitGroupView | null = null) => {
    const updated = snapshot(next, nextSplit);
    flushSync(() => emitNativeEvent("itemsChanged", updated));
    return screen.rerender({
      entries: sidebarTree(next, updated.tabs).today,
      section: "today",
      label: "Open tabs",
      splitting: false,
      onSelect: tabs.activate,
    });
  };
  return { screen, header, toggle, row, rerender };
}

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};

test("a group is a coloured header with its name and count, and its tabs wear its colour", async () => {
  const { header, row } = await list();
  expect(header().textContent).toContain("Research");
  expect(header().querySelector(".group-count")?.textContent).toBe("2");
  const hue = tabGroups.groupColour("G");
  expect(header().classList.contains(`group-hue-${hue}`)).toBe(true);
  for (const id of ["b", "c"]) {
    expect(row(id).classList.contains("group-member"), id).toBe(true);
    expect(row(id).classList.contains(`group-hue-${hue}`), id).toBe(true);
  }
  expect(row("b").classList.contains("group-member-last")).toBe(false);
  expect(row("c").classList.contains("group-member-last")).toBe(true);
  for (const id of ["a", "d"]) expect(row(id).classList.contains("group-member"), id).toBe(false);
  // The edge is drawn, in the group's own hue.
  const edge = getComputedStyle(row("b"), "::before");
  expect(edge.inlineSize).toBe("3px");
  expect(edge.backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
});

test("a split inside a group is one row with the group's edge and both panes counted", async () => {
  const { screen, header, row, rerender } = await list();
  const before = { tab: rect(row("a")), header: rect(header()) };
  await rerender(grouped, { members: ["b", "c"] });
  await vi.waitFor(() =>
    expect(screen.container.querySelectorAll('ul[aria-label="Split group"]')).toHaveLength(1),
  );
  const split = screen.container.querySelector<HTMLElement>('ul[aria-label="Split group"]')!;
  const splitRow = split.closest<HTMLElement>("li")!;
  const hue = tabGroups.groupColour("G");
  expect(splitRow.classList.contains("group-member")).toBe(true);
  expect(splitRow.classList.contains("group-member-last")).toBe(true);
  expect(splitRow.classList.contains(`group-hue-${hue}`)).toBe(true);
  // The panes start clear of the 3px edge drawn at 4px, and the edge is not clipped.
  expect(parseFloat(getComputedStyle(splitRow).paddingInlineStart)).toBeGreaterThanOrEqual(7);
  expect(getComputedStyle(splitRow).overflowY).toBe("visible");
  expect(header().querySelector(".group-count")?.textContent).toBe("2");
  // DEC-022: the split changes only its own row; the rows around it do not move.
  expect(rect(row("a"))).toEqual(before.tab);
  expect(rect(header())).toEqual(before.header);
});

test("folding hides the members, keeps the header in place, and is remembered", async () => {
  const { toggle, row, header } = await list();
  expect(toggle().getAttribute("aria-expanded")).toBe("true");
  const before = rect(header());
  toggle().click();
  flushSync();
  await vi.waitFor(() => expect(row("b").classList.contains("hidden")).toBe(true));
  expect(row("c").classList.contains("hidden")).toBe(true);
  expect(toggle().getAttribute("aria-expanded")).toBe("false");
  expect(rect(header())).toEqual(before);
  await vi.waitFor(() => expect(rememberedNative.writes.length).toBeGreaterThan(0));
  expect(JSON.parse(JSON.parse(rememberedNative.stored!)[tabGroups.GROUP_LOOK_KEY])).toEqual({
    G: `${tabGroups.groupColour("G")}f`,
  });
  toggle().click();
  flushSync();
  await vi.waitFor(() => expect(row("b").classList.contains("hidden")).toBe(false));
});

test("a group folded in an earlier run starts folded", async () => {
  rememberedNative.stored = JSON.stringify({
    [tabGroups.GROUP_LOOK_KEY]: JSON.stringify({ G: `${tabGroups.groupColour("G")}f` }),
  });
  remembered.dispose();
  const { row, toggle } = await list();
  await vi.waitFor(() => expect(row("b").classList.contains("hidden")).toBe(true));
  expect(toggle().getAttribute("aria-expanded")).toBe("false");
});

test("a folded group stays open while one of its tabs is in front", async () => {
  tabGroups.toggleGroupFolded("G");
  const { row } = await list();
  const updated = snapshot(grouped);
  flushSync(() => emitNativeEvent("itemsChanged", { ...updated, active: "b" }));
  await vi.waitFor(() => expect(row("b").classList.contains("hidden")).toBe(false));
  expect(row("c").classList.contains("hidden")).toBe(false);
});

test("the header's menu names Rename, Group colour, Ungroup and Close group", async () => {
  const { toggle } = await list();
  toggle().dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 60, clientY: 90 }),
  );
  await expect.element(page.getByRole("menuitem", { name: "Rename group" })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: "Group colour" })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: "Ungroup" })).toBeVisible();
  await userEvent.click(page.getByRole("menuitem", { name: "Close group" }));
  expect(native.run).toHaveBeenCalledExactlyOnceWith({ type: "close", group: "G" });
});

test("Ungroup asks native to dissolve the group", async () => {
  const { toggle } = await list();
  toggle().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  await userEvent.click(page.getByRole("menuitem", { name: "Ungroup" }));
  expect(native.run).toHaveBeenCalledExactlyOnceWith({ type: "ungroup", group: "G" });
});

test("a colour picked in the menu repaints the header and its tabs, and is remembered", async () => {
  const { toggle, header, row } = await list();
  const other = (tabGroups.groupColour("G") % 9) + 1;
  toggle().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  await userEvent.click(page.getByRole("menuitem", { name: "Group colour" }));
  const names = [
    "Graphite",
    "Blue",
    "Purple",
    "Magenta",
    "Pink",
    "Red",
    "Orange",
    "Yellow",
    "Green",
    "Cyan",
  ];
  await userEvent.click(page.getByRole("menuitemcheckbox", { name: names[other]! }));
  await vi.waitFor(() => expect(header().classList.contains(`group-hue-${other}`)).toBe(true));
  expect(row("b").classList.contains(`group-hue-${other}`)).toBe(true);
  expect(tabGroups.groupColour("G")).toBe(other);
  expect(native.run).not.toHaveBeenCalled();
});

test("Rename edits the name in place without moving the row, and Enter sends it", async () => {
  const { toggle, header, row } = await list();
  const headerBefore = rect(header());
  const nextBefore = rect(row("b"));
  toggle().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  await userEvent.click(page.getByRole("menuitem", { name: "Rename group" }));
  const input = page.getByRole("textbox", { name: "Group name" });
  await expect.element(input).toHaveValue("Research");
  await expect.element(input).toHaveFocus();
  expect(rect(header())).toEqual(headerBefore);
  expect(rect(row("b"))).toEqual(nextBefore);
  await userEvent.fill(input, "  Docs  ");
  await userEvent.keyboard("{Enter}");
  expect(native.run).toHaveBeenCalledExactlyOnceWith({
    type: "rename",
    group: "G",
    name: "Docs",
  });
  await expect.element(page.getByRole("textbox", { name: "Group name" })).not.toBeInTheDocument();
  expect(rect(header())).toEqual(headerBefore);
});

test("Escape and an empty or unchanged name leave the group as it was", async () => {
  const { toggle } = await list();
  const edit = async () => {
    toggle().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await userEvent.click(page.getByRole("menuitem", { name: "Rename group" }));
    return page.getByRole("textbox", { name: "Group name" });
  };
  let input = await edit();
  await userEvent.fill(input, "Other");
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("textbox", { name: "Group name" })).not.toBeInTheDocument();
  input = await edit();
  await userEvent.fill(input, "   ");
  await userEvent.keyboard("{Enter}");
  await edit();
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("textbox", { name: "Group name" })).not.toBeInTheDocument();
  expect(native.run).not.toHaveBeenCalled();
});

test("a group made from the menu opens its name for editing once it arrives", async () => {
  const { rerender } = await list([
    { id: "a", parent_id: null, section: "today", kind: { type: "tab", tab_id: "a" } },
    { id: "b", parent_id: null, section: "today", kind: { type: "tab", tab_id: "b" } },
    { id: "c", parent_id: null, section: "today", kind: { type: "tab", tab_id: "c" } },
    { id: "d", parent_id: null, section: "today", kind: { type: "tab", tab_id: "d" } },
  ]);
  const made = tabGroups.createGroup(["b"], "Group");
  await made;
  expect(native.run).toHaveBeenCalledExactlyOnceWith({
    type: "create",
    tabs: ["b"],
    name: "Group",
  });
  await rerender(
    grouped.map((node) =>
      node.id === "G" ? { ...node, kind: { type: "folder" as const, name: "Group" } } : node,
    ),
  );
  await expect.element(page.getByRole("textbox", { name: "Group name" })).toHaveFocus();
});

test("the tab menu adds a tab to a new group, moves it between groups and out", async () => {
  await list();
  const menu = await render(TabMenu);
  void menu;

  tabs.openTabMenu("a", 100, 100);
  await userEvent.click(page.getByRole("menuitem", { name: "Add tab to new group" }));
  expect(native.run).toHaveBeenLastCalledWith({ type: "create", tabs: ["a"], name: "Group" });
  expect(native.menu).not.toHaveBeenCalled();

  tabs.openTabMenu("a", 100, 100);
  await userEvent.click(page.getByRole("menuitem", { name: "Move to group" }));
  await userEvent.click(page.getByRole("menuitem", { name: "Research" }));
  expect(native.run).toHaveBeenLastCalledWith({
    type: "move",
    tab: "a",
    group: "G",
    before: null,
  });

  tabs.openTabMenu("b", 100, 100);
  await userEvent.click(page.getByRole("menuitem", { name: "Remove from group" }));
  expect(native.run).toHaveBeenLastCalledWith({
    type: "move",
    tab: "b",
    group: null,
    before: null,
  });
});

test("the tab menu of a pinned tab offers no group", async () => {
  await list([
    { id: "a", parent_id: null, section: "pinned", kind: { type: "tab", tab_id: "a" } },
    { id: "b", parent_id: null, section: "today", kind: { type: "tab", tab_id: "b" } },
    { id: "c", parent_id: null, section: "today", kind: { type: "tab", tab_id: "c" } },
    { id: "d", parent_id: null, section: "today", kind: { type: "tab", tab_id: "d" } },
  ]);
  await render(TabMenu);
  tabs.openTabMenu("a", 100, 100);
  await expect.element(page.getByRole("menuitem", { name: "Duplicate Tab" })).toBeVisible();
  expect(page.getByRole("menuitem", { name: "Add tab to new group" }).elements()).toHaveLength(0);
});

test("the selection bar groups the selected open tabs in one request", async () => {
  await page.viewport(300, 500);
  await tabs.init();
  const nodes: SidebarNodeView[] = all.map((tab) => ({
    id: tab.id,
    parent_id: null,
    section: "today",
    kind: { type: "tab", tab_id: tab.id },
  }));
  const state = snapshot(nodes);
  flushSync(() => emitNativeEvent("itemsChanged", state));
  const tree = sidebarTree(nodes, state.tabs);
  const screen = await render(SidebarBody, {
    pinned: tree.pinned,
    today: tree.today,
    splitting: false,
    onSelect: tabs.activate,
  });
  const click = (id: string) => {
    screen.container
      .querySelector<HTMLElement>(`[data-zephium-tab-id="${id}"] .tab-open`)!
      .dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    flushSync();
  };
  click("b");
  click("c");
  await userEvent.click(page.getByRole("button", { name: "Group selected tabs" }));
  await vi.waitFor(() => expect(native.run).toHaveBeenCalledTimes(1));
  expect(native.run).toHaveBeenCalledWith({ type: "create", tabs: ["a", "b", "c"], name: "Group" });
});
