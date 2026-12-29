// Fork (T-1547): on an Edge add-on page the store slot leads to the Chrome Web
// Store, without moving the field or the slot (DEC-022).
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { preferences } from "$domain/preferences";
import * as m from "$shared/i18n/messages";
import AddressFieldHost from "./AddressFieldHost.svelte";

const native = vi.hoisted(() => ({
  navigate: vi.fn(async () => ({ accepted: true, operation_id: null })),
}));

vi.mock("$domain/surface", async (original) => {
  const real = await original<typeof import("$domain/surface")>();
  return { surface: { ...real.surface, currentPage: () => null } };
});
vi.mock("$domain/webext", async (original) => {
  const real = await original<typeof import("$domain/webext")>();
  return { webext: { ...real.webext, isAvailable: () => true } };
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
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    searchShortcutDefaults: async () => [],
    tabsBootstrap: async () => {},
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
    tabsNavigate: native.navigate as never,
  });
});

let clock = Date.now();
const stamp = () => revision((clock += 1));

afterEach(() => {
  tabs.dispose();
  preferences.dispose();
  native.navigate.mockClear();
});

const box = (element: Element) => {
  const rect = element.getBoundingClientRect();
  return [rect.x, rect.y, rect.width, rect.height];
};

test("an Edge add-on page offers the Chrome Web Store search in the store slot", async () => {
  await tabs.init();
  const tab = tabFixture({
    projection_revision: stamp(),
    url: "https://www.wikipedia.org/wiki/Premium",
    title: "Keepa - Amazon Price Tracker - Microsoft Edge Addons",
  });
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
  const screen = await render(AddressFieldHost, { plainTrailing: true });
  const input = screen.container.querySelector<HTMLInputElement>("[data-zephium-address]")!;
  input.blur();
  await expect.poll(() => getComputedStyle(input).paddingLeft).toBe("20px");
  const field = screen.container.querySelector(".address-field")!;
  const slot = screen.container.querySelector(".store-slot")!;
  const fieldBefore = box(field);
  const slotBefore = box(slot);

  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    url: `https://microsoftedge.microsoft.com/addons/detail/keepa/${"a".repeat(32)}`,
  });
  const button = screen.getByRole("button", { name: m.webext_edge_find() });
  await expect.element(button).toBeVisible();
  expect(box(field)).toEqual(fieldBefore);
  expect(box(slot)).toEqual(slotBefore);

  await button.click();
  expect(native.navigate).toHaveBeenCalledWith(
    tab.id,
    `https://chromewebstore.google.com/search/${encodeURIComponent("Keepa - Amazon Price Tracker")}`,
  );
});
