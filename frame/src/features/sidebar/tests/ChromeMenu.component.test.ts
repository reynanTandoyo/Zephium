import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { tabs } from "$domain/tabs";
import ChromeMenu from "../components/ChromeMenu.svelte";

const native = vi.hoisted(() => ({ runCommand: vi.fn(), chromeMenuPopup: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: native.runCommand,
    chromeMenuPopup: native.chromeMenuPopup,
  });
});

beforeEach(() => {
  vi.clearAllMocks();
  native.runCommand.mockResolvedValue({ accepted: true, operation_id: "cmd" });
  native.chromeMenuPopup.mockResolvedValue(true);
});

test("openChromeMenu opens the shared DOM menu and runs commands via runCommand", async () => {
  const screen = await render(ChromeMenu);

  tabs.openChromeMenu(100, 120, true);

  const menu = screen.getByRole("menu", { name: "Browser" });
  await expect.element(menu).toBeVisible();
  expect(native.chromeMenuPopup).not.toHaveBeenCalled();

  const newTab = screen.getByRole("menuitem", { name: "New Tab", exact: true });
  await userEvent.click(newTab);

  expect(native.runCommand).toHaveBeenCalledExactlyOnceWith("tab.new");
  await expect.element(menu).not.toBeInTheDocument();
});
