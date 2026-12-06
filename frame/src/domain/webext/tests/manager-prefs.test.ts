import { beforeEach, expect, test, vi } from "vitest";
import type { WebExtensionView } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  list: vi.fn(),
  setPrefs: vi.fn(),
  setPinned: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionSetManagerPrefs: native.setPrefs,
    webExtensionSetPinned: native.setPinned,
  });
});

vi.mock("$shared/ipc/native-events", () => ({
  events: { webExtensionAccessRequested: { listen: vi.fn() } },
}));

vi.mock("$shared/platform", async (importOriginal) => ({
  ...(await importOriginal<typeof import("$shared/platform")>()),
  IS_WINDOWS: true,
}));

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const OTHER = "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz";

function view(id: string): WebExtensionView {
  return { id, install_id: id, enabled: true, pinned: true, state: "running" } as WebExtensionView;
}

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  native.list.mockResolvedValue({ status: "ok", data: [view(BITWARDEN), view(OTHER)] });
  native.setPrefs.mockResolvedValue({ status: "ok", data: null });
  native.setPinned.mockResolvedValue({ status: "ok", data: null });
});

// Refreshes the installed list, then loads an empty saved choice, as the
// desktop does once it can be read.
async function loaded() {
  const webext = await import("../webext.svelte");
  await webext.refresh();
  webext.loadManagerChoice({ default: null, sites: {} });
  return webext;
}

test("a preference is sent with the whole choice and the installed managers", async () => {
  const webext = await loaded();
  await webext.setPreferred("Example.COM", BITWARDEN);
  expect(native.setPrefs).toHaveBeenCalledWith({
    managers: [BITWARDEN],
    default: null,
    sites: { "example.com": BITWARDEN },
  });
  expect(webext.preferredFor("example.com")).toBe(BITWARDEN);
  expect(webext.preferredFor("EXAMPLE.com")).toBe(BITWARDEN);
  expect(webext.preferredFor("other.test")).toBeNull();
});

test("null removes the preference for a host", async () => {
  const webext = await loaded();
  await webext.setPreferred("example.com", BITWARDEN);
  await webext.setPreferred("example.com", null);
  expect(native.setPrefs).toHaveBeenLastCalledWith({
    managers: [BITWARDEN],
    default: null,
    sites: {},
  });
  expect(webext.preferredFor("example.com")).toBeNull();
});

test("setDefault sends the default and keeps the sites", async () => {
  const webext = await loaded();
  await webext.setPreferred("example.com", BITWARDEN);
  await webext.setDefault(BITWARDEN);
  expect(native.setPrefs).toHaveBeenLastCalledWith({
    managers: [BITWARDEN],
    default: BITWARDEN,
    sites: { "example.com": BITWARDEN },
  });
  expect(webext.defaultManager()).toBe(BITWARDEN);
  await webext.setDefault(null);
  expect(webext.defaultManager()).toBeNull();
});

test("a refused change restores the previous choice and exposes the fault", async () => {
  const webext = await loaded();
  await webext.setPreferred("example.com", BITWARDEN);
  native.setPrefs.mockResolvedValueOnce({
    status: "error",
    error: "That extension isn't installed.",
  });
  await webext.setPreferred("other.test", BITWARDEN);
  expect(webext.preferredFor("other.test")).toBeNull();
  expect(webext.preferredFor("example.com")).toBe(BITWARDEN);
  expect(webext.choiceError()).toBe("That extension isn't installed.");
  expect(webext.managerChoiceAvailable()).toBe(true);
});

test("the choice is hidden once the desktop says extensions are unavailable", async () => {
  const webext = await loaded();
  expect(webext.managerChoiceAvailable()).toBe(true);
  native.setPrefs.mockResolvedValueOnce({
    status: "error",
    error: "Extensions are unavailable in this build.",
  });
  await webext.setDefault(BITWARDEN);
  expect(webext.managerChoiceAvailable()).toBe(false);
  expect(webext.defaultManager()).toBeNull();
});

test("the choice is hidden off Windows", async () => {
  vi.doMock("$shared/platform", async (importOriginal) => ({
    ...(await importOriginal<typeof import("$shared/platform")>()),
    IS_WINDOWS: false,
  }));
  const webext = await loaded();
  expect(webext.managerChoiceAvailable()).toBe(false);
});

test("a 65th site is refused locally and nothing is sent", async () => {
  const webext = await loaded();
  const sites = Object.fromEntries(
    Array.from({ length: 64 }, (_, n) => [`site${n}.example.com`, BITWARDEN]),
  );
  webext.loadManagerChoice({ default: null, sites });
  await webext.setPreferred("one-more.example.com", BITWARDEN);
  expect(native.setPrefs).not.toHaveBeenCalled();
  expect(webext.choiceError()).toBe("too_many_sites");
  await webext.setPreferred("site0.example.com", null);
  expect(native.setPrefs).toHaveBeenCalledTimes(1);
});

test("nothing is written until the saved choice has been loaded", async () => {
  const webext = await import("../webext.svelte");
  await webext.refresh();
  await webext.setPreferred("example.com", BITWARDEN);
  expect(native.setPrefs).not.toHaveBeenCalled();
  expect(webext.choiceError()).toBe("not_loaded");
});
