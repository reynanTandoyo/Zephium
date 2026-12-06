import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { flushSync } from "svelte";

const host = vi.hoisted(() => ({ clear: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mailClearCache: host.clear });
});
vi.mock("$shared/ipc/native-events", () => ({ events: {} }));
vi.mock("$domain/preferences", async () => ({
  preferences: (await import("./guard-fakes.svelte")).preferencesFake,
}));
vi.mock("$domain/profiles", async () => ({
  profiles: (await import("./guard-fakes.svelte")).profilesFake,
}));
vi.mock("$domain/tabs", async () => ({
  tabs: (await import("./guard-fakes.svelte")).tabsFake,
}));

const { fakes } = await import("./guard-fakes.svelte");
const { disposeAllMailStores, keptMailStore } = await import("..");
const { ALL_INBOXES } = await import("../mail.svelte");

beforeEach(() => {
  fakes.mailEnabled = "true";
  fakes.inPrivate = false;
  fakes.profileId = "p1";
  fakes.profileKind = "persistent";
  host.clear.mockReset();
  vi.useFakeTimers();
});

afterEach(() => {
  disposeAllMailStores();
  vi.useRealTimers();
});

/** The first call installs the guard; its first run must not drop the store. */
function kept(profile: string) {
  const store = keptMailStore(profile);
  flushSync();
  return store;
}

test("a kept store is reused for its profile", () => {
  expect(kept("p1")).toBe(kept("p1"));
});

test("switching Mail off disposes every kept store", () => {
  const store = kept("p1");
  const dispose = vi.spyOn(store, "dispose");
  fakes.mailEnabled = "false";
  flushSync();
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(kept("p1")).not.toBe(store);
});

test("a private window in front disposes every kept store", () => {
  const store = kept("p1");
  const dispose = vi.spyOn(store, "dispose");
  fakes.inPrivate = true;
  flushSync();
  expect(dispose).toHaveBeenCalledTimes(1);
});

test("a private profile disposes every kept store", () => {
  const store = kept("p1");
  const dispose = vi.spyOn(store, "dispose");
  fakes.profileKind = "incognito";
  flushSync();
  expect(dispose).toHaveBeenCalledTimes(1);
});

test("changing profile disposes the other profiles' stores and keeps the new one", () => {
  const old = kept("p1");
  const disposeOld = vi.spyOn(old, "dispose");
  const next = kept("p2");
  const disposeNext = vi.spyOn(next, "dispose");
  fakes.profileId = "p2";
  flushSync();
  expect(disposeOld).toHaveBeenCalledTimes(1);
  expect(disposeNext).not.toHaveBeenCalled();
  expect(kept("p2")).toBe(next);
});

test("clearing the stored mail empties that store and disposes the others", async () => {
  const shown = kept("p1");
  const other = kept("p2");
  shown.rows = [{ account: "a", folder: "INBOX", message: { uid: 1 } } as never];
  shown.query = "invoice";
  const disposeShown = vi.spyOn(shown, "dispose");
  const disposeOther = vi.spyOn(other, "dispose");
  host.clear.mockResolvedValue({ status: "ok", data: null });

  const outcome = await shown.clearCache();

  expect(outcome.ok).toBe(true);
  expect(shown.rows).toEqual([]);
  expect(shown.query).toBe("");
  expect(disposeShown).not.toHaveBeenCalled();
  expect(disposeOther).toHaveBeenCalledTimes(1);
  expect(kept("p1")).toBe(shown);
  expect(shown.selection.account).toBe(ALL_INBOXES);
});

test("a refused clear leaves every store alone", async () => {
  const shown = kept("p1");
  const other = kept("p2");
  shown.rows = [{ account: "a", folder: "INBOX", message: { uid: 1 } } as never];
  const disposeOther = vi.spyOn(other, "dispose");
  host.clear.mockResolvedValue({ status: "error", error: { kind: "private" } });

  const outcome = await shown.clearCache();

  expect(outcome.ok).toBe(false);
  expect(shown.rows).toHaveLength(1);
  expect(disposeOther).not.toHaveBeenCalled();
});
