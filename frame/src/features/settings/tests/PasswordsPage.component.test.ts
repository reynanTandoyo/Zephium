// Fork (T-1252): every installed extension stands on the page once, by its kind.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { WebExtensionView } from "$shared/ipc/bindings";
import { PASSWORD_MANAGERS, VPN_EXTENSIONS } from "$domain/extensions";
import PasswordsPage from "../components/sections/PasswordsPage.svelte";

const host = vi.hoisted(() => ({ list: [] as unknown[], set: vi.fn(), open: vi.fn() }));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings();
});
vi.mock("$domain/webext", () => ({
  webext: {
    list: () => host.list,
    refresh: async () => {},
    setEnabled: host.set,
    uninstall: vi.fn(),
    openOptions: vi.fn(),
  },
}));
vi.mock("$domain/surface", () => ({ surface: { open: host.open } }));
vi.mock("../components/PasswordManagerSites.svelte", async () => ({
  default: (await import("./Nothing.svelte")).default,
}));
vi.mock("../components/PasskeysGroup.svelte", async () => ({
  default: (await import("./Nothing.svelte")).default,
}));

const view = (id: string, name: string, enabled = true) =>
  ({ id, name, enabled, icon: null, has_options: false }) as WebExtensionView;
const NORD = "VPN for Chrome: NordVPN proxy protection";

afterEach(() => vi.clearAllMocks());

test("a password manager, a VPN and another extension each stand there once, with a switch", async () => {
  host.list = [
    view(PASSWORD_MANAGERS[0]!.id, "Bitwarden Password Manager"),
    view(VPN_EXTENSIONS[0]!.id, NORD),
    view("cccccccccccccccccccccccccccccccc", "Dark pages", false),
  ];
  const screen = await render(PasswordsPage);
  for (const name of ["Bitwarden Password Manager", NORD, "Dark pages"]) {
    expect(screen.getByText(name, { exact: true }).elements()).toHaveLength(1);
    await expect.element(screen.getByRole("switch", { name: `Use ${name}` })).toBeVisible();
  }
  await screen.getByRole("switch", { name: "Use Dark pages" }).click();
  expect(host.set).toHaveBeenCalledExactlyOnceWith("cccccccccccccccccccccccccccccccc", true);
  await screen.getByRole("button", { name: "Manage extensions" }).click();
  expect(host.open).toHaveBeenCalledExactlyOnceWith("extensions");

  // The whole name can be read: it takes a second line instead of being cut.
  const label = screen.getByText("Bitwarden Password Manager", { exact: true }).element();
  expect(label.scrollHeight).toBeLessThanOrEqual(label.clientHeight + 1);
});

test("with no extension the page still offers a password manager, a VPN and the manager", async () => {
  host.list = [];
  const screen = await render(PasswordsPage);
  await expect
    .element(screen.getByRole("button", { name: "Add a password manager" }))
    .toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Add a VPN extension" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Manage extensions" })).toBeVisible();
});
