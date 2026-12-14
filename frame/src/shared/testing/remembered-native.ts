import { vi } from "vitest";

/**
 * A stand-in for the native `ui.remembered` setting (T-936): `settingGet` and
 * `settingSet` over one stored string, kept apart from the module under test
 * so a test can end a "run" (reset the modules) and start the next with what
 * the first one stored. Other setting keys read as unset.
 */
export function createRememberedNative() {
  const native = {
    stored: null as string | null,
    /** When false, a read rejects as if the native side were unavailable. */
    readable: true,
    /** When false, a write is admitted as rejected. */
    accepting: true,
    /** When false, a write rejects. */
    writable: true,
    writes: [] as string[],
    get: vi.fn(async (key: string) => {
      if (key !== "ui.remembered") return null;
      if (!native.readable) throw new Error("native unavailable");
      return native.stored;
    }),
    set: vi.fn(async (key: string, value: string) => {
      if (key !== "ui.remembered") return { accepted: false, operation_id: null };
      if (!native.writable) throw new Error("native unavailable");
      native.writes.push(value);
      if (!native.accepting) return { accepted: false, operation_id: null };
      native.stored = value;
      return { accepted: true, operation_id: null };
    }),
  };
  return native;
}
