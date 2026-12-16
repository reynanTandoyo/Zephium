// Fork (T-968): layout checks of the address field that need the app's real
// styles. Kept apart from AddressField.component.test.ts, whose checks run
// without the global stylesheet.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { preferences } from "$domain/preferences";
import * as m from "$shared/i18n/messages";
import AddressFieldHost from "./AddressFieldHost.svelte";

vi.mock("$domain/surface", async (original) => {
  const real = await original<typeof import("$domain/surface")>();
  return { surface: { ...real.surface, currentPage: () => null } };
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
  });
});

let clock = Date.now();
const stamp = () => revision((clock += 1));

afterEach(() => {
  tabs.dispose();
  preferences.dispose();
});

const box = (element: Element) => {
  const rect = element.getBoundingClientRect();
  return [rect.x, rect.y, rect.width, rect.height];
};

// DEC-022: the field's box stays put when Reader and Translate appear.
test("the field keeps its box when Reader/Translate appear", async () => {
  await tabs.init();
  const tab = tabFixture({ projection_revision: stamp(), url: null });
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
  // A blank tab starts out editing its address; measure the field at rest.
  input.blur();
  await expect.poll(() => getComputedStyle(input).paddingLeft).toBe("20px");
  const field = screen.container.querySelector(".address-field")!;
  const before = box(field);

  emitNativeEvent("tabChanged", {
    ...tabs.activeTab()!,
    projection_revision: stamp(),
    url: "https://de.wikipedia.org/wiki/Webbrowser",
  });
  await expect.element(screen.getByRole("button", { name: m.translate_title() })).toBeVisible();
  expect(box(field)).toEqual(before);
});
