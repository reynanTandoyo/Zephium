import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { tabs } from "$domain/tabs";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { emitNativeEvent } from "$shared/testing/native-events";
import TabMenu from "../components/TabMenu.svelte";

const native = vi.hoisted(() => ({ tabMenuRun: vi.fn(), tabMenuPopup: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    tabMenuRun: native.tabMenuRun,
    tabMenuPopup: native.tabMenuPopup,
    tabsBootstrap: async () => {},
  });
});

beforeEach(() => {
  vi.clearAllMocks();
  native.tabMenuRun.mockResolvedValue({ accepted: true, operation_id: "tab-menu" });
  native.tabMenuPopup.mockResolvedValue(true);
});

afterEach(() => tabs.dispose());

async function seed(tab: ReturnType<typeof tabFixture>) {
  await tabs.init();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(1),
    profile: { id: "p", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: [
      { id: tab.id, parent_id: null, section: "today", kind: { type: "tab", tab_id: tab.id } },
    ],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
}

test("openTabMenu opens the shared DOM menu with quick actions and runs tabMenuRun", async () => {
  const tab = tabFixture({ title: "Docs", url: "https://example.com" });
  await seed(tab);
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);

  const menu = screen.getByRole("menu", { name: "Docs" });
  await expect.element(menu).toBeVisible();
  expect(native.tabMenuPopup).not.toHaveBeenCalled();

  const closeAction = screen.getByRole("menuitem", { name: "Close Tab", exact: true });
  await userEvent.click(closeAction);

  expect(native.tabMenuRun).toHaveBeenCalledExactlyOnceWith(tab.id, "close", null);
  await expect.element(menu).not.toBeInTheDocument();
});

test("Escape closes the open tab menu", async () => {
  const tab = tabFixture({ title: "Docs", url: "https://example.com" });
  await seed(tab);
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);
  const menu = screen.getByRole("menu", { name: "Docs" });
  await expect.element(menu).toBeVisible();

  await userEvent.keyboard("{Escape}");
  await expect.element(menu).not.toBeInTheDocument();
});
