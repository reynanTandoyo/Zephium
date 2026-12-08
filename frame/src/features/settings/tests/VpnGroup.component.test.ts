import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { VPN_EXTENSIONS } from "$domain/extensions";
import VpnGroup from "../components/VpnGroup.svelte";

const native = vi.hoisted(() => ({
  openUrl: vi.fn(async (_url: string, _newTab: boolean) => ({
    accepted: true,
    operation_id: null,
  })),
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    browserOpenUrl: native.openUrl,
    runCommand: native.run,
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

test("offers standalone VPN extensions as a card grid and opens the Chrome Web Store page on Add", async () => {
  const screen = await render(VpnGroup);
  await expect.element(screen.getByText("VPN extensions").first()).toBeVisible();
  await expect.element(screen.getByText("No VPN extension installed.")).toBeVisible();
  await screen.getByRole("button", { name: "Add a VPN extension" }).click();
  await page.getByRole("menuitem", { name: VPN_EXTENSIONS[0]!.name, exact: true }).click();
  expect(native.openUrl).toHaveBeenCalledWith(
    `https://chromewebstore.google.com/detail/${VPN_EXTENSIONS[0]!.id}`,
    true,
  );
});
