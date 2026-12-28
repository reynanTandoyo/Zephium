import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  stored: null as string | null,
  accepting: true,
  get: vi.fn(),
  set: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", () => ({
  commands: { settingGet: native.get, settingSet: native.set },
}));

const OLD_KEY = "zephium.work.note-hues";
const storage = new Map<string, string>();

/** A new run of the frame: fresh module state over the same native setting. */
async function run() {
  vi.resetModules();
  return import("../lib/note-hue.svelte");
}

beforeEach(() => {
  native.stored = null;
  native.accepting = true;
  native.get.mockReset().mockImplementation(async () => native.stored);
  native.set.mockReset().mockImplementation(async (_key: string, value: string) => {
    if (native.accepting) native.stored = value;
    return { accepted: native.accepting, operation_id: null };
  });
  storage.clear();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => void storage.set(key, value),
    removeItem: (key: string) => void storage.delete(key),
  });
});

describe("note hues", () => {
  it("runs the settings command and keeps the colour without local storage", async () => {
    const first = await run();
    first.chooseNoteHue("note-a", "rose");
    await first.noteHuesSettled();
    expect(native.set).toHaveBeenCalledWith("work.note_hues", '{"note-a":"rose"}');

    storage.clear();
    const next = await run();
    await next.noteHuesSettled();
    expect(next.noteHue("note-a")).toBe("rose");
  });

  it("takes old choices over once, stored ones winning", async () => {
    native.stored = '{"note-a":"mint"}';
    storage.set(OLD_KEY, '{"note-a":"sky","note-b":"lilac","note-c":"red"}');
    const first = await run();
    await first.noteHuesSettled();
    expect(JSON.parse(native.stored!)).toEqual({ "note-a": "mint", "note-b": "lilac" });
    expect(storage.has(OLD_KEY)).toBe(false);

    native.set.mockClear();
    const next = await run();
    await next.noteHuesSettled();
    expect(native.set).not.toHaveBeenCalled();
  });

  it("ignores an unknown colour", async () => {
    native.stored = '{"note-a":"red"}';
    const hues = await run();
    hues.chooseNoteHue("note-b", "red" as never);
    await hues.noteHuesSettled();
    expect(hues.NOTE_HUES).toContain(hues.noteHue("note-a"));
    expect(native.set).not.toHaveBeenCalled();
  });

  it("keeps the colour for this session while a save fails", async () => {
    native.accepting = false;
    storage.set(OLD_KEY, '{"note-a":"sky"}');
    const hues = await run();
    hues.chooseNoteHue("note-b", "peach");
    await hues.noteHuesSettled();
    expect(hues.noteHue("note-a")).toBe("sky");
    expect(hues.noteHue("note-b")).toBe("peach");
    expect(storage.has(OLD_KEY)).toBe(true);
  });

  it("writes nothing over a setting it could not read", async () => {
    native.get.mockRejectedValue(new Error("unavailable"));
    const hues = await run();
    hues.chooseNoteHue("note-a", "lemon");
    await hues.noteHuesSettled();
    expect(native.set).not.toHaveBeenCalled();
    expect(hues.noteHue("note-a")).toBe("lemon");
  });

  it("drops the oldest choices beyond 500", async () => {
    const entries = Array.from({ length: 500 }, (_, index) => [`n${index}`, "sky"]);
    native.stored = JSON.stringify(Object.fromEntries(entries));
    const hues = await run();
    hues.chooseNoteHue("new", "rose");
    await hues.noteHuesSettled();
    const stored = JSON.parse(native.stored!) as Record<string, string>;
    expect(Object.keys(stored)).toHaveLength(500);
    expect(stored).not.toHaveProperty("n0");
    expect(stored.new).toBe("rose");
  });
});
