import { describe, expect, it } from "vitest";
import { resolveDestination } from "../lib/pdf-destinations";

const doc = {
  numPages: 3,
  getDestination: async (id: string) =>
    id === "chapter" ? [{ num: 7, gen: 0 }, { name: "XYZ" }] : null,
  getPageIndex: async (ref: { num: number }) => (ref.num === 7 ? 2 : ref.num === 9 ? 5 : 0),
};

describe("where an outline entry or link leads (T-812)", () => {
  it("follows a named or an explicit destination to its page", async () => {
    expect(await resolveDestination(doc, "chapter")).toBe(2);
    expect(await resolveDestination(doc, [{ num: 7, gen: 0 }, { name: "Fit" }])).toBe(2);
    expect(await resolveDestination(doc, [1, { name: "Fit" }])).toBe(1);
  });

  it("leads nowhere for unknown, malformed or out-of-range destinations", async () => {
    expect(await resolveDestination(doc, "missing")).toBeNull();
    expect(await resolveDestination(doc, [])).toBeNull();
    expect(await resolveDestination(doc, null)).toBeNull();
    expect(await resolveDestination(doc, [{ num: 9, gen: 0 }])).toBeNull();
    expect(await resolveDestination(doc, [7])).toBeNull();
    expect(await resolveDestination(doc, "x".repeat(2000))).toBeNull();
    const failing = { ...doc, getPageIndex: async () => Promise.reject(new Error("bad")) };
    expect(await resolveDestination(failing, [{ num: 7, gen: 0 }])).toBeNull();
  });
});
