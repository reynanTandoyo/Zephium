import { afterEach, beforeEach, expect, it, vi } from "vitest";

// T-793: the side panel and Ask in full share one session per profile. A host
// that hands it over keeps it alive for the next; any other last release closes
// it at once, as closing the panel always has (a running answer goes on in Rust, T-1440).
const made = vi.hoisted(() => [] as { profile: string; start: number; dispose: number }[]);
vi.mock("../lib/assist-session.svelte", () => ({
  AssistSession: class {
    start = vi.fn(async () => {
      this.record.start++;
    });
    dispose = vi.fn(() => {
      this.record.dispose++;
    });
    record: { profile: string; start: number; dispose: number };
    constructor(readonly profile: string) {
      this.record = { profile, start: 0, dispose: 0 };
      made.push(this.record);
    }
  },
}));

beforeEach(() => {
  vi.resetModules();
  vi.useFakeTimers();
  made.length = 0;
});
afterEach(() => {
  vi.useRealTimers();
});

it("gives every host of a profile the same started session, and another profile its own", async () => {
  const { acquire, release } = await import("../lib/shared-session");
  const panel = acquire("work");
  const page = acquire("work");
  const other = acquire("home");
  expect(page).toBe(panel);
  expect(other).not.toBe(panel);
  expect(made.map((entry) => entry.profile)).toEqual(["work", "home"]);
  expect(made.every((entry) => entry.start === 1)).toBe(true);
  release(panel);
  expect(made[0]!.dispose).toBe(0);
  release(page);
  expect(made[0]!.dispose).toBe(1);
  expect(made[1]!.dispose).toBe(0);
  release(other);
});

it("closes at once when its last host lets go without handing it over", async () => {
  const { acquire, release } = await import("../lib/shared-session");
  const session = acquire("work");
  release(session);
  expect(made[0]!.dispose).toBe(1);
  // A fresh host gets a fresh session; the closed one is never reused.
  const next = acquire("work");
  expect(next).not.toBe(session);
  expect(made).toHaveLength(2);
  release(next);
});

it("outlives a hand-off until the next host takes it", async () => {
  const { acquire, handOff, release } = await import("../lib/shared-session");
  const panel = acquire("work");
  handOff(panel);
  release(panel);
  vi.advanceTimersByTime(9_000);
  expect(made[0]!.dispose).toBe(0);
  const page = acquire("work");
  expect(page).toBe(panel);
  // Taken: the wait is over, and it no longer closes on its own.
  vi.advanceTimersByTime(60_000);
  expect(made[0]!.dispose).toBe(0);
  release(page);
  expect(made[0]!.dispose).toBe(1);
});

it("closes a handed-off session nobody took once the wait is over", async () => {
  const { acquire, handOff, release } = await import("../lib/shared-session");
  const panel = acquire("work");
  handOff(panel);
  release(panel);
  vi.advanceTimersByTime(10_000);
  expect(made[0]!.dispose).toBe(1);
  expect(acquire("work")).not.toBe(panel);
});

it("keeps a held session when a hand-off goes nowhere (the page did not open)", async () => {
  const { acquire, handOff, release } = await import("../lib/shared-session");
  const panel = acquire("work");
  handOff(panel);
  vi.advanceTimersByTime(10_000);
  expect(made[0]!.dispose).toBe(0);
  // The wait has lapsed, so closing the panel later closes the chat at once.
  release(panel);
  expect(made[0]!.dispose).toBe(1);
});

it("ignores a stale or extra release and a hand-off of a closed session", async () => {
  const { acquire, handOff, release } = await import("../lib/shared-session");
  const old = acquire("work");
  release(old);
  const current = acquire("work");
  release(old);
  handOff(old);
  vi.advanceTimersByTime(10_000);
  expect(made[1]!.dispose).toBe(0);
  release(current);
  release(current);
  expect(made[1]!.dispose).toBe(1);
  expect(made[0]!.dispose).toBe(1);
});

it("waits for the new place of a panel that moves while its tool stays open", async () => {
  const { acquire, release, releaseMoving } = await import("../lib/shared-session");
  const column = acquire("work");
  releaseMoving(column, () => true);
  await Promise.resolve();
  expect(made[0]!.dispose).toBe(0);
  const sheet = acquire("work");
  expect(sheet).toBe(column);
  vi.advanceTimersByTime(60_000);
  expect(made[0]!.dispose).toBe(0);
  release(sheet);
  expect(made[0]!.dispose).toBe(1);
});

it("closes right away when the tool of a leaving panel was closed", async () => {
  const { acquire, releaseMoving } = await import("../lib/shared-session");
  releaseMoving(acquire("work"), () => false);
  expect(made[0]!.dispose).toBe(1);
});

it("closes once the teardown is over when the tool only seemed open inside it", async () => {
  const { acquire, releaseMoving } = await import("../lib/shared-session");
  let open = true;
  releaseMoving(acquire("work"), () => open);
  open = false;
  await Promise.resolve();
  expect(made[0]!.dispose).toBe(1);
});

it("keeps a hand-off made before the panel left, though its tool is closed", async () => {
  const { acquire, handOff, releaseMoving } = await import("../lib/shared-session");
  const panel = acquire("work");
  handOff(panel);
  releaseMoving(panel, () => false);
  await Promise.resolve();
  expect(made[0]!.dispose).toBe(0);
  expect(acquire("work")).toBe(panel);
});

it("closes a moving session nobody took once the wait is over", async () => {
  const { acquire, releaseMoving } = await import("../lib/shared-session");
  releaseMoving(acquire("work"), () => true);
  await Promise.resolve();
  vi.advanceTimersByTime(10_000);
  expect(made[0]!.dispose).toBe(1);
});
