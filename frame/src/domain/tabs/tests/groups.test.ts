import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { remembered } from "$domain/remembered";
import { tabGroups } from "../index";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
const run = vi.hoisted(() =>
  vi.fn(async (_request: unknown) => ({ accepted: true, operation_id: null })),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: native.get,
    settingSet: native.set,
    tabGroupsRun: run,
  });
});

const ID = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const stored = () => JSON.parse(native.stored ?? "{}") as Record<string, string>;
const looks = () =>
  JSON.parse(stored()[tabGroups.GROUP_LOOK_KEY] ?? "{}") as Record<string, string>;

async function flush() {
  await vi.advanceTimersByTimeAsync(300);
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writable = true;
  native.writes.length = 0;
  remembered.dispose();
  run.mockClear();
  tabGroups.takeExpectedGroup();
});

afterEach(() => vi.useRealTimers());

describe("group look", () => {
  it("gives every group a hue of its own id until one is picked, never graphite", () => {
    for (const id of [ID, "a", "z".repeat(26), "0".repeat(26), "x"]) {
      const colour = tabGroups.defaultColour(id);
      expect(colour).toBeGreaterThanOrEqual(1);
      expect(colour).toBeLessThan(tabGroups.GROUP_COLOURS);
      expect(tabGroups.groupColour(id)).toBe(colour);
    }
    expect(tabGroups.defaultColour(ID)).toBe(tabGroups.defaultColour(ID));
    expect(tabGroups.groupFolded(ID)).toBe(false);
  });

  it("remembers a picked colour and a fold, and a later run reads them back", async () => {
    const other = (tabGroups.defaultColour(ID) % 9) + 1;
    tabGroups.setGroupColour(ID, other);
    tabGroups.toggleGroupFolded(ID);
    expect(tabGroups.groupColour(ID)).toBe(other);
    expect(tabGroups.groupFolded(ID)).toBe(true);
    await flush();
    expect(looks()).toEqual({ [ID]: `${other}f` });

    remembered.dispose();
    await remembered.settled();
    expect(tabGroups.groupColour(ID)).toBe(other);
    expect(tabGroups.groupFolded(ID)).toBe(true);
  });

  it("keeps no entry for a group that looks like its default", async () => {
    tabGroups.toggleGroupFolded(ID);
    await flush();
    expect(looks()).toEqual({ [ID]: `${tabGroups.defaultColour(ID)}f` });
    tabGroups.toggleGroupFolded(ID);
    await flush();
    expect(stored()[tabGroups.GROUP_LOOK_KEY]).toBeUndefined();
    expect(tabGroups.groupFolded(ID)).toBe(false);
  });

  it("refuses a colour that is not one of the palette", () => {
    tabGroups.setGroupColour(ID, tabGroups.GROUP_COLOURS);
    tabGroups.setGroupColour(ID, -1);
    tabGroups.setGroupColour(ID, 1.5);
    expect(native.writes).toEqual([]);
    expect(tabGroups.groupColour(ID)).toBe(tabGroups.defaultColour(ID));
  });

  it("drops the oldest looks beyond the bound", async () => {
    for (let index = 0; index < tabGroups.GROUP_LOOK_MAX + 5; index++) {
      tabGroups.toggleGroupFolded(`g${String(index).padStart(3, "0")}`);
    }
    await flush();
    const entries = Object.keys(looks());
    expect(entries).toHaveLength(tabGroups.GROUP_LOOK_MAX);
    expect(entries).not.toContain("g000");
    expect(entries).toContain(`g${String(tabGroups.GROUP_LOOK_MAX + 4).padStart(3, "0")}`);
    // Within the 4096 characters one remembered value may hold.
    expect((stored()[tabGroups.GROUP_LOOK_KEY] ?? "").length).toBeLessThanOrEqual(4096);
  });

  it("reads a damaged value as no look at all", async () => {
    for (const raw of [
      "not json",
      "[1]",
      '{"a":"9x"}',
      `{"a":"${tabGroups.GROUP_COLOURS}"}`,
      '{"a":7}',
    ]) {
      native.stored = JSON.stringify({ [tabGroups.GROUP_LOOK_KEY]: raw });
      remembered.dispose();
      await remembered.settled();
      expect(tabGroups.groupFolded("a"), raw).toBe(false);
      expect(tabGroups.groupColour("a"), raw).toBe(tabGroups.defaultColour("a"));
    }
  });

  it("forgets a group's look", async () => {
    tabGroups.toggleGroupFolded(ID);
    await flush();
    tabGroups.forgetGroup(ID);
    await flush();
    expect(stored()[tabGroups.GROUP_LOOK_KEY]).toBeUndefined();
  });
});

describe("group nodes", () => {
  const node = (parent_id: string | null, section: string, type: string) => ({
    parent_id,
    section,
    kind: { type },
  });

  it("is a folder at the top of Today and nothing else", () => {
    expect(tabGroups.isGroupNode(node(null, "today", "folder"))).toBe(true);
    expect(tabGroups.isGroupNode(node(null, "pinned", "folder"))).toBe(false);
    expect(tabGroups.isGroupNode(node("f", "today", "folder"))).toBe(false);
    expect(tabGroups.isGroupNode(node(null, "today", "tab"))).toBe(false);
  });
});

describe("group intents", () => {
  it("sends one typed request for each action", async () => {
    await tabGroups.createGroup(["a", "b"], "Group");
    await tabGroups.renameGroup("g", "Docs");
    await tabGroups.moveTabToGroup("a", "g", "b");
    await tabGroups.moveTabToGroup("a", null);
    await tabGroups.ungroup("g");
    await tabGroups.closeGroup("g");
    expect(run.mock.calls.map(([request]) => request)).toEqual([
      { type: "create", tabs: ["a", "b"], name: "Group" },
      { type: "rename", group: "g", name: "Docs" },
      { type: "move", tab: "a", group: "g", before: "b" },
      { type: "move", tab: "a", group: null, before: null },
      { type: "ungroup", group: "g" },
      { type: "close", group: "g" },
    ]);
  });

  it("asks the list to open the new group's name once, and not after a refusal", async () => {
    expect(tabGroups.takeExpectedGroup()).toBe(false);
    const created = tabGroups.createGroup(["a"], "Group");
    expect(tabGroups.expectingGroup()).toBe(true);
    await created;
    expect(tabGroups.takeExpectedGroup()).toBe(true);
    expect(tabGroups.takeExpectedGroup()).toBe(false);

    run.mockResolvedValueOnce({ accepted: false, operation_id: null });
    await tabGroups.createGroup(["a"], "Group");
    expect(tabGroups.takeExpectedGroup()).toBe(false);
  });
});
