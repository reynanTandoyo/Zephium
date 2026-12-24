import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { tabFixture } from "$shared/testing/fixtures";
import type { TabView } from "$shared/ipc/bindings";

const host = vi.hoisted(() => ({
  agentTabs: vi.fn(),
  stopAgentTab: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mcpServerAgentTabs: host.agentTabs,
    mcpServerStopAgentTab: host.stopAgentTab,
  });
});

host.agentTabs.mockResolvedValue([{ tab: "agent", app_label: "Claude Code" }]);
host.stopAgentTab.mockResolvedValue(true);

const { default: TabRow } = await import("../components/TabRow.svelte");

function row(tab: TabView) {
  const props = {
    tab,
    active: false,
    splitCandidate: false,
    onSelect: vi.fn(),
    onClose: vi.fn(),
    onContextMenu: vi.fn(),
    onPointerDown: vi.fn(),
    onPointerMove: vi.fn(),
    onPointerUp: vi.fn(),
    onPointerCancel: vi.fn(),
  };
  return { props, screen: render(TabRow, props) };
}

const badgeOf = (container: Element) => container.querySelector<HTMLElement>(".tab-agent");
const labelBox = (container: Element) => {
  const r = container.querySelector("[data-zephium-tab-label]")!.getBoundingClientRect();
  return [r.x, r.width, r.height];
};

test("the badge shows on the agent tab only and the title keeps its box", async () => {
  const agent = await row(tabFixture({ id: "agent", title: "Docs" })).screen;
  await expect.poll(() => badgeOf(agent.container)?.title).toBe("Claude Code is using this tab");
  const measured = labelBox(agent.container);
  agent.unmount();

  const plain = await row(tabFixture({ id: "plain", title: "Docs" })).screen;
  expect(badgeOf(plain.container)).toBeNull();
  expect(labelBox(plain.container)).toEqual(measured);
});

test("Stop calls the command and does not select the tab", async () => {
  const { props, screen } = row(tabFixture({ id: "agent", title: "Docs" }));
  const view = await screen;
  await userEvent.click(view.getByRole("button", { name: "Stop", exact: true }));
  await expect.poll(() => host.stopAgentTab.mock.calls).toEqual([["agent"]]);
  expect(props.onSelect).not.toHaveBeenCalled();
});
