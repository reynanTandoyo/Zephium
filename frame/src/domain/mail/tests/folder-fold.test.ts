import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { FOLDER_FOLD_KEY, FOLDER_FOLD_MAX, FolderFold } from "../folder-fold";
import { folderFold } from "../index";

let store: Map<string, string>;

function useStorage(value: unknown) {
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value });
}

beforeEach(() => {
  store = new Map();
  useStorage({
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
  });
});

afterEach(() => {
  Reflect.deleteProperty(globalThis, "localStorage");
});

describe("FolderFold", () => {
  it("saves a toggle and a new instance reads it back", () => {
    const fold = new FolderFold();
    expect(fold.isCollapsed("a1")).toBe(false);
    expect(fold.isLabelsOpen("a1")).toBe(false);
    fold.toggleAccount("a1");
    fold.toggleLabels("a2");
    expect(fold.isCollapsed("a1")).toBe(true);
    expect(fold.isLabelsOpen("a2")).toBe(true);
    expect(JSON.parse(store.get(FOLDER_FOLD_KEY) ?? "{}")).toEqual({
      collapsed: ["a1"],
      labelsOpen: ["a2"],
    });

    const again = new FolderFold();
    expect(again.isCollapsed("a1")).toBe(true);
    expect(again.isLabelsOpen("a2")).toBe(true);
    expect(again.isCollapsed("a2")).toBe(false);

    again.toggleAccount("a1");
    expect(new FolderFold().isCollapsed("a1")).toBe(false);
  });

  it("starts empty from corrupt or foreign saved data", () => {
    for (const raw of ["{not json", "null", "7", '"text"', '{"collapsed":[1,2],"labelsOpen":{}}']) {
      store.set(FOLDER_FOLD_KEY, raw);
      const fold = new FolderFold();
      expect(fold.collapsed.size).toBe(0);
      expect(fold.labelsOpen.size).toBe(0);
    }
    store.set(FOLDER_FOLD_KEY, '{"collapsed":["a1", 3],"labelsOpen":["a2"]}');
    const mixed = new FolderFold();
    expect(mixed.collapsed.size).toBe(0);
    expect(mixed.isLabelsOpen("a2")).toBe(true);
  });

  it("never throws when storage throws or is missing", () => {
    useStorage({
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("full");
      },
    });
    const fold = new FolderFold();
    expect(() => fold.toggleAccount("a1")).not.toThrow();
    expect(fold.isCollapsed("a1")).toBe(true);

    Reflect.deleteProperty(globalThis, "localStorage");
    const bare = new FolderFold();
    expect(() => bare.toggleLabels("a1")).not.toThrow();
    expect(bare.isLabelsOpen("a1")).toBe(true);
  });

  it("keeps at most the bound of ids, dropping the oldest", () => {
    const many = Array.from({ length: FOLDER_FOLD_MAX + 10 }, (_, i) => `a${i}`);
    store.set(FOLDER_FOLD_KEY, JSON.stringify({ collapsed: many, labelsOpen: many }));
    const fold = new FolderFold();
    expect(fold.collapsed.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.labelsOpen.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.isCollapsed("a0")).toBe(false);
    expect(fold.isCollapsed(`a${FOLDER_FOLD_MAX + 9}`)).toBe(true);

    fold.toggleAccount("new");
    expect(fold.collapsed.size).toBe(FOLDER_FOLD_MAX);
    expect(fold.isCollapsed("new")).toBe(true);
    expect(fold.isCollapsed("a10")).toBe(false);
    const saved = JSON.parse(store.get(FOLDER_FOLD_KEY) ?? "{}") as { collapsed: string[] };
    expect(saved.collapsed).toHaveLength(FOLDER_FOLD_MAX);
  });

  it("exports one shared instance", () => {
    expect(folderFold).toBeInstanceOf(FolderFold);
  });
});
