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
  setPinned: vi.fn().mockResolvedValue(undefined),
  invoke: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("$domain/webext", () => ({
  webext: {
    list: () => host.installed,
    setEnabled: host.setEnabled,
    uninstall: host.uninstall,
    openOptions: host.openOptions,
    setPinned: host.setPinned,
    byInstall: (install: string) => host.installed.find((entry) => entry.install_id === install),
    pinnedCount: () => host.installed.filter((entry) => entry.pinned && entry.enabled).length,
    MAX_PINNED: 3,
  },
}));
vi.mock("$domain/extensions", () => ({
  PASSWORD_MANAGERS: [
    { id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden" },
    { id: "oboonakemofpalcgghocfoadofidjkkk", name: "KeePassXC-Browser" },
  ],
  isPasswordManager: (id: string) =>
    id === "nngceckbapebfimnlniiiahkandclblb" || id === "oboonakemofpalcgghocfoadofidjkkk",
  passwordManagerListing: (id: string) => `https://chromewebstore.google.com/detail/${id}`,
  extensions: { invoke: host.invoke },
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
  pinned: false,
  install_id: `install-${id}`,
  ...extra,
});

beforeEach(() => {
  host.installed = [];
});
afterEach(() => vi.clearAllMocks());

test("an installed manager can be switched off, configured and removed after a second click", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);

  await expect
    .element(screen.getByRole("heading", { name: "Use Bitwarden", exact: true }))
    .toBeVisible();
  await screen.getByRole("switch", { name: "Use Bitwarden", exact: true }).click();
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

test("there is no Open button: the pinned button in the sidebar is the way in", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden", { pinned: true })];
  const screen = await render(PasswordManagerGroup);
  await expect.element(screen.getByRole("button", { name: "Options" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Open", exact: true }).elements()).toHaveLength(0);
  expect(host.invoke).not.toHaveBeenCalled();
  expect(host.close).not.toHaveBeenCalled();
});

test("the pin switch pins and unpins, and a full row blocks a new pin", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await screen.getByRole("switch", { name: "Show the Bitwarden button in the sidebar" }).click();
  expect(host.setPinned).toHaveBeenCalledWith(BITWARDEN, true);
  await screen.unmount();

  host.installed = [view(BITWARDEN, "Bitwarden", { pinned: true })];
  const pinned = await render(PasswordManagerGroup);
  await pinned.getByRole("switch", { name: "Show the Bitwarden button in the sidebar" }).click();
  expect(host.setPinned).toHaveBeenLastCalledWith(BITWARDEN, false);
  await pinned.unmount();

  host.installed = [
    view(BITWARDEN, "Bitwarden"),
    ...["a", "b", "c"].map((x) => view(`other-${x}`, x, { pinned: true })),
  ];
  const full = await render(PasswordManagerGroup);
  await expect
    .element(full.getByRole("switch", { name: "Show the Bitwarden button in the sidebar" }))
    .toBeDisabled();
});

test("each switch says what it does, with no paragraph row of its own", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await expect
    .element(
      screen.getByText(
        /Puts a button above your Essentials that opens Bitwarden\. Up to 3 buttons/u,
      ),
    )
    .toBeVisible();
});

test("a disabled manager keeps its pin row, switched off, so no row comes or goes", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden", { enabled: false, pinned: true })];
  const screen = await render(PasswordManagerGroup);
  await expect
    .element(screen.getByRole("switch", { name: "Show the Bitwarden button in the sidebar" }))
    .toBeDisabled();
  await expect.element(screen.getByText("Show its button in the sidebar")).toBeVisible();
  await expect
    .element(screen.getByText("Turn off to stop using it in Zephium without removing it."))
    .toBeVisible();
});
