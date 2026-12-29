import { afterEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { preferences } from "$domain/preferences";
import "$styles/global.css";
import StoreButtonStableHost from "./StoreButtonStableHost.svelte";

const native = vi.hoisted(() => ({ installed: false, uninstall: vi.fn(async () => {}) }));

vi.mock("$domain/surface", async (original) => {
  const real = await original<typeof import("$domain/surface")>();
  return { ...real, surface: { ...real.surface, currentPage: () => null } };
});
vi.mock("$domain/permissions", () => ({
  sitePermissions: { list: async () => null, set: async () => true },
  mediaDevices: { get: async () => null, set: async () => false },
}));
vi.mock("$domain/blocker", async (original) => ({
  ...(await original<typeof import("$domain/blocker")>()),
  blocker: {
    status: () => ({ protection: "unavailable", applied_enabled: null, site: null }),
    refresh: async () => {},
  },
}));
vi.mock("$domain/extensions", () => ({
  extensions: {
    chromeStoreListingId: (url: string) => (url.includes("chromewebstore") ? "abc" : null),
    edgeStoreSearchUrl: () => null,
  },
}));
vi.mock("$domain/webext", () => ({
  webext: {
    isAvailable: () => true,
    named: () => (native.installed ? { id: "e1", name: "Example" } : null),
    isRemovalAsked: () => false,
    settleRemovalAsk: () => {},
    isInstalling: () => false,
    isPreparing: () => false,
    error: () => null,
    review: () => null,
    prepare: async () => {},
    uninstall: native.uninstall,
  },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    searchShortcutDefaults: async () => [],
    tabsBootstrap: async () => {},
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
  });
});

let clock = Date.now();
const stamp = () => revision((clock += 1));

afterEach(() => {
  tabs.dispose();
  preferences.dispose();
  native.installed = false;
});

function open(url: string) {
  const tab = tabFixture({ projection_revision: stamp(), url });
  emitNativeEvent("itemsChanged", {
    projection_revision: stamp(),
    profile: null,
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
}

function rects(root: Element) {
  const box = (selector: string) => {
    const r = root.querySelector(selector)!.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height];
  };
  return {
    column: box("[data-column]"),
    field: box(".address-field"),
    list: box("[data-tab-list]"),
  };
}

const STORE = "https://chromewebstore.google.com/detail/example/abc";

for (const installed of [false, true]) {
  test(`the store button ${installed ? "Remove" : "Add"} appears and leaves without moving the field or the tab list`, async () => {
    native.installed = installed;
    await tabs.init();
    open("https://example.org/");
    const screen = await render(StoreButtonStableHost);
    const before = rects(screen.container);
    const buttonSelector = installed
      ? "[data-extension-store-remove]"
      : "[data-extension-store-install]";
    expect(screen.container.querySelector(buttonSelector)).toBeNull();

    open(STORE);
    await expect.poll(() => screen.container.querySelector(buttonSelector)).not.toBeNull();
    expect(rects(screen.container)).toEqual(before);

    open("https://example.org/");
    await expect.poll(() => screen.container.querySelector(buttonSelector)).toBeNull();
    expect(rects(screen.container)).toEqual(before);
  });
}

test("the Remove confirmation swaps in place and keeps the tab list where it was", async () => {
  native.installed = true;
  await tabs.init();
  open(STORE);
  const screen = await render(StoreButtonStableHost);
  const remove = () => screen.container.querySelector("[data-extension-store-remove]");
  await expect.poll(remove).not.toBeNull();
  const before = rects(screen.container);

  await userEvent.click(screen.getByRole("button", { name: /remove/iu }));
  await expect.poll(() => screen.container.querySelector(".store-remove")).not.toBeNull();
  expect(rects(screen.container)).toEqual(before);

  // Keeping returns the first button; the second click still confirms.
  await userEvent.click(screen.getByRole("button", { name: /keep/iu }));
  await expect.poll(remove).not.toBeNull();
  expect(rects(screen.container)).toEqual(before);
  await userEvent.click(screen.getByRole("button", { name: /remove/iu }));
  await userEvent.click(screen.getByRole("button", { name: /^remove$/iu, exact: true }));
  expect(native.uninstall).toHaveBeenCalledWith("e1");
});

test("at rail width the store button keeps the rail's rectangles too", async () => {
  await tabs.init();
  open("https://example.org/");
  const screen = await render(StoreButtonStableHost, { compact: true });
  const list = () => screen.container.querySelector("[data-tab-list]")!.getBoundingClientRect().y;
  const install = () => screen.container.querySelector("[data-extension-store-install]");
  const before = list();
  open(STORE);
  await expect.poll(install).not.toBeNull();
  expect(list()).toBe(before);
  open("https://example.org/");
  await expect.poll(install).toBeNull();
  expect(list()).toBe(before);
});
