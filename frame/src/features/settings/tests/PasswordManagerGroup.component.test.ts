import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import PasswordManagerGroup from "../components/PasswordManagerGroup.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const KEEPASSXC = "oboonakemofpalcgghocfoadofidjkkk";

const host = vi.hoisted(() => ({
  installed: [] as Array<Record<string, unknown>>,
  setEnabled: vi.fn().mockResolvedValue(undefined),
  uninstall: vi.fn().mockResolvedValue(undefined),
  openOptions: vi.fn().mockResolvedValue(undefined),
  openUrl: vi.fn().mockResolvedValue({}),
  close: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("$domain/webext", () => ({
  webext: {
    list: () => host.installed,
    setEnabled: host.setEnabled,
    uninstall: host.uninstall,
    openOptions: host.openOptions,
  },
}));
vi.mock("$domain/surface", () => ({ surface: { close: host.close } }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ browserOpenUrl: host.openUrl });
});

const view = (id: string, name: string, extra: Record<string, unknown> = {}) => ({
  id,
  name,
  enabled: true,
  has_options: true,
  ...extra,
});

beforeEach(() => {
  host.installed = [];
});
afterEach(() => vi.clearAllMocks());

test("an installed manager can be switched off, opened and removed after a second click", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);

  await expect.element(screen.getByRole("heading", { name: "Bitwarden" })).toBeVisible();
  await screen.getByRole("switch", { name: "Bitwarden" }).click();
  expect(host.setEnabled).toHaveBeenCalledWith(BITWARDEN, false);

  await screen.getByRole("button", { name: "Options" }).click();
  expect(host.openOptions).toHaveBeenCalledWith(BITWARDEN);

  await screen.getByRole("button", { name: "Remove", exact: true }).click();
  expect(host.uninstall).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: /Click again to remove Bitwarden/u }).click();
  expect(host.uninstall).toHaveBeenCalledWith(BITWARDEN);
});

test("Add opens the chosen manager's store page in a new tab and leaves Settings", async () => {
  const screen = await render(PasswordManagerGroup);
  await expect.element(screen.getByText(/No password manager added yet/u)).toBeVisible();

  await screen.getByRole("button", { name: "Add", exact: true }).click();
  expect(host.openUrl).toHaveBeenCalledWith(
    `https://chromewebstore.google.com/detail/${BITWARDEN}`,
    true,
  );
  expect(host.close).toHaveBeenCalled();
});

test("an installed manager is not offered again and KeePassXC explains its limit", async () => {
  host.installed = [view(KEEPASSXC, "KeePassXC-Browser")];
  const screen = await render(PasswordManagerGroup);
  await expect
    .element(screen.getByText("KeePassXC cannot connect to its app on Windows yet."))
    .toBeVisible();
  await screen.getByRole("button", { name: "Add", exact: true }).click();
  expect(host.openUrl).toHaveBeenCalledWith(
    `https://chromewebstore.google.com/detail/${BITWARDEN}`,
    true,
  );
});
