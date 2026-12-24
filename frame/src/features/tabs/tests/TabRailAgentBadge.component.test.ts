import { expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import TabMenu from "../components/TabMenu.svelte";
import TabRail from "../components/TabRail.svelte";

const host = vi.hoisted(() => ({
  agentTabs: vi.fn(),
  stopAgentTab: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    tabsBootstrap: async () => {},
    settingGet: async () => null,
    mcpServerAgentTabs: host.agentTabs,
    mcpServerStopAgentTab: host.stopAgentTab,
  });
});

host.agentTabs.mockResolvedValue([{ tab: "agent", app_label: "Claude Code" }]);
host.stopAgentTab.mockResolvedValue(true);

const open = [
  tabFixture({ id: "agent", title: "Docs" }),
  tabFixture({ id: "plain", title: "Mail" }),
];

async function rail() {
  await tabs.init();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(8),
    profile: { id: "p", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: open.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: "today" as const,
      kind: { type: "tab" as const, tab_id: tab.id },
    })),
    tabs: open,
    active: "plain",
    split_group: null,
  });
  await render(TabMenu);
  return render(TabRail, { entries: open, onSelect: () => {} });
}

test("the rail marks the agent tab only, at the same size, and its menu stops it", async () => {
  const screen = await rail();
  const item = (id: string) =>
    screen.container.querySelector<HTMLElement>(`[data-zephium-tab-id="${id}"] .rail-item`)!;
  await expect
    .poll(() => item("agent").querySelector<HTMLElement>(".rail-agent")?.title)
    .toBe("Claude Code is using this tab");
  expect(item("plain").querySelector(".rail-agent")).toBeNull();
  const size = (id: string) => [item(id).offsetWidth, item(id).offsetHeight];
  expect(size("agent")).toEqual(size("plain"));

  tabs.openTabMenu("plain", 100, 100);
  await expect.element(page.getByRole("menuitem", { name: "Duplicate Tab" })).toBeVisible();
  expect(page.getByRole("menuitem", { name: "Stop", exact: true }).elements()).toHaveLength(0);
  await userEvent.keyboard("{Escape}");

  tabs.openTabMenu("agent", 100, 100);
  await userEvent.click(page.getByRole("menuitem", { name: "Stop", exact: true }));
  await expect.poll(() => host.stopAgentTab.mock.calls).toEqual([["agent"]]);
});
