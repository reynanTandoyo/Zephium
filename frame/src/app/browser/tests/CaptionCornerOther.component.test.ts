import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { preferences } from "$domain/preferences";
import Shell from "../Shell.svelte";

// T-221: off Windows (macOS, Linux) nothing is reserved at the top of the
// stage: no `data-caption`, no `--caption-height`, the page keeps its 8px gutter.
vi.mock("$shared/platform", () => ({ IS_MAC: true, IS_WINDOWS: false }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    sidebarSetHidden: async () => {},
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    runCommand: async () => ({ accepted: true, operation_id: null }),
    profilesGet: async () => ({
      status: "ok",
      data: { current: null, private: false, profiles: [], revision: 1 },
    }),
  });
});

afterEach(() => {
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
  vi.clearAllMocks();
});

test("off Windows the stage keeps its own top inset and reserves nothing", async () => {
  await page.viewport(1400, 900);
  await surface.init();
  await tabs.init();
  const tab = tabFixture();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(71),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(Shell);
  emitNativeEvent("uiCommand", "browser.settings");
  await expect
    .poll(() => screen.container.querySelector(".settings-page-heading"), { timeout: 8000 })
    .not.toBeNull();
  const shell = screen.container.querySelector<HTMLElement>(".shell")!;
  expect(shell.hasAttribute("data-caption")).toBe(false);
  expect(shell.style.getPropertyValue("--caption-height")).toBe("");
  const stage = screen.container.querySelector<HTMLElement>(".internal-stage")!;
  expect(getComputedStyle(stage).paddingBlockStart).toBe("0px");
  // Only the shell's own 8px gutter sits above the page, once its entrance has settled.
  await expect
    .poll(() => screen.container.querySelector(".stage-page")!.getBoundingClientRect().top)
    .toBe(8);
});
