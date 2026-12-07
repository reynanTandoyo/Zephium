import { beforeEach, expect, test, vi } from "vitest";
import type { WebExtensionView } from "$shared/ipc/bindings";

const native = vi.hoisted(() => ({
  list: vi.fn(),
  readPrefs: vi.fn(),
  setPrefs: vi.fn(),
  setPinned: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionManagerPrefs: native.readPrefs,
    webExtensionSetManagerPrefs: native.setPrefs,
    webExtensionSetPinned: native.setPinned,
  });
});

vi.mock("$shared/ipc/native-events", () => ({
  events: { webExtensionAccessRequested: { listen: vi.fn() } },
}));

// A getter, so a test can switch the platform and the next test starts on Windows again.
const platform = vi.hoisted(() => ({ windows: true }));
vi.mock("$shared/platform", async (importOriginal) => ({
  ...(await importOriginal<typeof import("$shared/platform")>()),
  get IS_WINDOWS() {
    return platform.windows;
  },
}));

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const OTHER = "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz";

function view(id: string): WebExtensionView {
  return { id, install_id: id, enabled: true, pinned: true, state: "running" } as WebExtensionView;
}

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  platform.windows = true;
  native.list.mockResolvedValue({ status: "ok", data: [view(BITWARDEN), view(OTHER)] });
  native.readPrefs.mockResolvedValue({
    status: "ok",
    data: { managers: [], default: null, sites: {} },
  });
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

test("the choice is hidden off Windows, and no saved choice is read there", async () => {
  platform.windows = false;
  const webext = await loaded();
  expect(webext.managerChoiceAvailable()).toBe(false);
  expect(native.readPrefs).not.toHaveBeenCalled();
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

test("the saved choice is read on refresh and shown without any change", async () => {
  native.readPrefs.mockResolvedValueOnce({
    status: "ok",
    data: {
      managers: [BITWARDEN, OTHER],
      default: BITWARDEN,
      sites: { "example.com": OTHER },
    },
  });
  const webext = await import("../webext.svelte");
  await webext.refresh();
  expect(native.readPrefs).toHaveBeenCalledTimes(1);
  expect(webext.defaultManager()).toBe(BITWARDEN);
  expect(webext.preferredFor("example.com")).toBe(OTHER);
  expect(native.setPrefs).not.toHaveBeenCalled();
  await webext.setPreferred("other.test", BITWARDEN);
  expect(native.setPrefs).toHaveBeenCalledWith({
    managers: [BITWARDEN],
    default: BITWARDEN,
    sites: { "example.com": OTHER, "other.test": BITWARDEN },
  });
});

test("the saved choice is read once, and a later refresh keeps a newer change", async () => {
  const webext = await import("../webext.svelte");
  await webext.refresh();
  await webext.setPreferred("example.com", BITWARDEN);
  await webext.refresh();
  expect(native.readPrefs).toHaveBeenCalledTimes(1);
  expect(webext.preferredFor("example.com")).toBe(BITWARDEN);
});

test("a failed read leaves the choice unloaded: nothing is written, and the next refresh reads again", async () => {
  native.readPrefs.mockResolvedValueOnce({
    status: "error",
    error: "Extension state is unavailable.",
  });
  const webext = await import("../webext.svelte");
  await webext.refresh();
  await webext.setPreferred("example.com", BITWARDEN);
  expect(native.setPrefs).not.toHaveBeenCalled();
  expect(webext.choiceError()).toBe("not_loaded");
  expect(webext.managerChoiceAvailable()).toBe(true);
  await webext.refresh();
  expect(native.readPrefs).toHaveBeenCalledTimes(2);
  await webext.setPreferred("example.com", BITWARDEN);
  expect(native.setPrefs).toHaveBeenCalledTimes(1);
});

test("a read that says extensions are unavailable hides the choice", async () => {
  native.readPrefs.mockResolvedValueOnce({
    status: "error",
    error: "Extensions are unavailable in this build.",
  });
  const webext = await import("../webext.svelte");
  await webext.refresh();
  expect(webext.managerChoiceAvailable()).toBe(false);
  expect(native.setPrefs).not.toHaveBeenCalled();
});

test("nothing is written until the saved choice has been loaded", async () => {
  native.readPrefs.mockResolvedValueOnce({
    status: "error",
    error: "Extension state is unavailable.",
  });
  const webext = await import("../webext.svelte");
  await webext.refresh();
  await webext.setPreferred("example.com", BITWARDEN);
  expect(native.setPrefs).not.toHaveBeenCalled();
  expect(webext.choiceError()).toBe("not_loaded");
});
