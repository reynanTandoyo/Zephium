import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import * as m from "$shared/i18n/messages";
import * as tools from "$session/tools.svelte";
import ResourcesPage from "../components/ResourcesPage.svelte";

const native = vi.hoisted(() => ({
  resourcesSample: vi.fn(),
  resourcesStop: vi.fn(),
  runCommand: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings(native);
});

beforeEach(() => {
  native.resourcesSample.mockReset();
  native.resourcesSample.mockResolvedValue({ status: "unsupported" });
  native.resourcesStop.mockReset();
  native.resourcesStop.mockResolvedValue(undefined);
  native.runCommand.mockReset();
  native.runCommand.mockResolvedValue({ accepted: true, operation_id: null });
});
afterEach(async () => {
  tools.close();
  await cleanup();
});

test("the page has a title and a Side panel button that queues the panel", async () => {
  const screen = await render(ResourcesPage);
  await expect.element(screen.getByText(m.resources_title(), { exact: true })).toBeVisible();
  const dock = page.getByRole("button", { name: m.tool_dock_panel() });
  await expect.element(dock).toBeVisible();
  expect(tools.queuedTool()).toBeNull();
  await dock.click();
  expect(tools.queuedTool()).toBe("resources");
});
