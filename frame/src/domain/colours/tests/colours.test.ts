import { beforeEach, describe, expect, it, vi } from "vitest";

const store = vi.hoisted(() => ({ value: "", failSave: false }));

vi.mock("$domain/preferences", () => ({
  preferences: {
    value: () => store.value,
    set: async (_key: string, next: string) => {
      if (!store.failSave) store.value = next;
    },
  },
}));

import { colours, DEFAULT_COLOURS, MAX_CUSTOM_COLOURS } from "..";
import { normalizeHex, parseCustom, serializeCustom } from "../custom";

beforeEach(() => {
  store.value = "";
  store.failSave = false;
});

describe("default colours", () => {
  it("are 24 with distinct lowercase hex and a name each", () => {
    expect(DEFAULT_COLOURS).toHaveLength(24);
    expect(new Set(DEFAULT_COLOURS.map((entry) => entry.hex)).size).toBe(24);
    for (const entry of DEFAULT_COLOURS) {
      expect(entry.hex).toMatch(/^#[0-9a-f]{6}$/u);
      expect(entry.name().length).toBeGreaterThan(0);
    }
  });

  it("find the nearest one to a colour", () => {
    expect(colours.nearestDefault("#d40000").id).toBe("tomato");
    expect(colours.nearestDefault("#3b6fd5").id).toBe("cobalt");
  });
});

describe("custom colour text", () => {
  it("round-trips through parse and serialize", () => {
    const list = [
      { hex: "#1188aa", name: "Sea" },
      { hex: "#aabbcc", name: "Blue grey" },
    ];
    expect(serializeCustom(list)).toBe("#1188aa Sea\n#aabbcc Blue grey");
    expect(parseCustom(serializeCustom(list))).toEqual(list);
    expect(parseCustom("")).toEqual([]);
  });

  it("drops malformed lines, repeats and anything past 24", () => {
    expect(
      parseCustom(["#1188AA Upper", "#1188aa", "#1188aa Sea", "#1188aa Again", "x y"].join("\n")),
    ).toEqual([{ hex: "#1188aa", name: "Sea" }]);
    const many = Array.from({ length: 30 }, (_, i) => `#${i.toString(16).padStart(6, "0")} C${i}`);
    expect(parseCustom(many.join("\n"))).toHaveLength(MAX_CUSTOM_COLOURS);
  });

  it("normalizes hex input", () => {
    expect(normalizeHex("#ABC")).toBe("#aabbcc");
    expect(normalizeHex("1188AA")).toBe("#1188aa");
    expect(normalizeHex("#12345")).toBeNull();
    expect(normalizeHex("nope")).toBeNull();
  });
});

describe("custom colours in the palette", () => {
  it("saves a new colour in the Rust format and offers it after the defaults", async () => {
    expect(await colours.addCustom("#1188AA", " Sea ")).toBeNull();
    expect(store.value).toBe("#1188aa Sea");
    const all = colours.all();
    expect(all).toHaveLength(25);
    expect(all.at(-1)).toEqual({ hex: "#1188aa", name: "Sea" });
    expect(colours.nameOf("#1188AA")).toBe("Sea");
    expect(colours.nameOf("#010203")).toBeNull();
  });

  it("refuses a default colour, a 25th colour and an empty name", async () => {
    expect(await colours.addCustom("#D50000", "Red")).toBe("duplicate");
    expect(await colours.addCustom("#1188aa", "  ")).toBe("invalid");
    expect(await colours.addCustom("#1188aa", "x".repeat(41))).toBe("invalid");
    expect(await colours.addCustom("nope", "Sea")).toBe("invalid");
    store.value = Array.from(
      { length: 24 },
      (_, i) => `#${(i + 1).toString(16).padStart(6, "0")} C${i}`,
    ).join("\n");
    expect(await colours.addCustom("#1188aa", "Sea")).toBe("full");
  });

  it("renames and removes", async () => {
    await colours.addCustom("#1188aa", "Sea");
    expect(await colours.renameCustom("#1188AA", "Ocean")).toBeNull();
    expect(store.value).toBe("#1188aa Ocean");
    expect(await colours.removeCustom("#1188aa")).toBeNull();
    expect(store.value).toBe("");
    expect(await colours.removeCustom("#1188aa")).toBe("failed");
  });

  it("reports a save that did not land", async () => {
    store.failSave = true;
    expect(await colours.addCustom("#1188aa", "Sea")).toBe("failed");
  });
});
