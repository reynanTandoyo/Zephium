import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { remembered } from "$domain/remembered";
import { FOLDER_FOLD_KEY, FOLDER_FOLD_MAX, FOLDER_LABELS_KEY, FolderFold } from "../folder-fold";
import { folderFold } from "../index";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

/** The next run of the app: memory is gone, native keeps what it stored. */
async function restart() {
  await vi.advanceTimersByTimeAsync(300);
  remembered.dispose();
  await remembered.settled();
}

function seed(entries: Record<string, string>) {
  native.stored = JSON.stringify(entries);
  remembered.dispose();
}

const stored = () => JSON.parse(native.stored ?? "{}") as Record<string, string>;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writable = true;
  native.writes.length = 0;
  remembered.dispose();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("FolderFold", () => {
  it("saves a toggle and a later run reads it back", async () => {
    const fold = new FolderFold();
    expect(fold.isCollapsed("a1")).toBe(false);
    expect(fold.isLabelsOpen("a1")).toBe(false);
    fold.toggleAccount("a1");
    fold.toggleLabels("a2");
    expect(fold.isCollapsed("a1")).toBe(true);
    expect(fold.isLabelsOpen("a2")).toBe(true);
    await vi.advanceTimersByTimeAsync(300);
    expect(JSON.parse(stored()[FOLDER_FOLD_KEY] ?? "[]")).toEqual(["a1"]);
    expect(JSON.parse(stored()[FOLDER_LABELS_KEY] ?? "[]")).toEqual(["a2"]);

    await restart();
    const again = new FolderFold();
    expect(again.isCollapsed("a1")).toBe(true);
    expect(again.isLabelsOpen("a2")).toBe(true);
    expect(again.isCollapsed("a2")).toBe(false);

    again.toggleAccount("a1");
    await restart();
    expect(new FolderFold().isCollapsed("a1")).toBe(false);
  });

  it("starts empty from corrupt or foreign saved data", async () => {
    for (const raw of ["{not json", "null", "7", '"text"', '{"a":1}', "[1,2]"]) {
      seed({ [FOLDER_FOLD_KEY]: raw, [FOLDER_LABELS_KEY]: raw });
      await remembered.settled();
      const fold = new FolderFold();
      expect(fold.collapsed.size).toBe(0);
      expect(fold.labelsOpen.size).toBe(0);
    }
    seed({ [FOLDER_FOLD_KEY]: '["a1", 3]', [FOLDER_LABELS_KEY]: '["a2"]' });
    await remembered.settled();
    const mixed = new FolderFold();
    expect(mixed.collapsed.size).toBe(0);
    expect(mixed.isLabelsOpen("a2")).toBe(true);
  });

  it("never throws when native cannot be read or written", async () => {
    native.readable = false;
    native.writable = false;
    await remembered.settled();
    const fold = new FolderFold();
    expect(() => fold.toggleAccount("a1")).not.toThrow();
    expect(fold.isCollapsed("a1")).toBe(true);
    expect(() => fold.toggleLabels("a1")).not.toThrow();
    expect(fold.isLabelsOpen("a1")).toBe(true);
    await vi.advanceTimersByTimeAsync(300);
    expect(fold.isCollapsed("a1")).toBe(true);
  });

  it("keeps at most the bound of ids, dropping the oldest", async () => {
    const many = Array.from({ length: FOLDER_FOLD_MAX + 10 }, (_, i) => `a${i}`);
    seed({ [FOLDER_FOLD_KEY]: JSON.stringify(many), [FOLDER_LABELS_KEY]: JSON.stringify(many) });
    await remembered.settled();
    const fold = new FolderFold();
    expect(fold.collapsed.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.labelsOpen.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.isCollapsed("a0")).toBe(false);
    expect(fold.isCollapsed(`a${FOLDER_FOLD_MAX + 9}`)).toBe(true);

    fold.toggleAccount("new");
    expect(fold.collapsed.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.isCollapsed("new")).toBe(true);
    expect(fold.isCollapsed("a10")).toBe(false);
    await vi.advanceTimersByTimeAsync(300);
    expect(JSON.parse(stored()[FOLDER_FOLD_KEY] ?? "[]") as string[]).toHaveLength(FOLDER_FOLD_MAX);
  });

  it("exports one shared instance", () => {
    expect(folderFold).toBeInstanceOf(FolderFold);
  });
});
