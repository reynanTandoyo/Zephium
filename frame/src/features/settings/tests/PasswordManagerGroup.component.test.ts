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
  actions: [] as Array<Record<string, unknown>>,
  profile: { id: "profile-1" } as { id: string } | null,
  tab: "tab-1" as string | null,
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
  extensions: { activeActions: () => host.actions, invoke: host.invoke },
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => host.profile, activeId: () => host.tab },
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
  host.actions = [];
  host.profile = { id: "profile-1" };
  host.tab = "tab-1";
});
afterEach(() => vi.clearAllMocks());

test("an installed manager can be switched off, opened and removed after a second click", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);

  await expect
    .element(screen.getByRole("heading", { name: "Bitwarden", exact: true }))
    .toBeVisible();
  await screen.getByRole("switch", { name: "Bitwarden", exact: true }).click();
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

const action = (id: string, enabled = true) => ({
  runtime: { install_id: `install-${id}`, generation: 1 },
  revision: "r1",
  enabled,
});

test("Open closes Settings, then invokes the manager's action on the active tab", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  host.actions = [action(BITWARDEN)];
  const screen = await render(PasswordManagerGroup);
  await screen.getByRole("button", { name: "Open", exact: true }).click();
  await vi.waitFor(() => expect(host.invoke).toHaveBeenCalled());
  expect(host.close).toHaveBeenCalled();
  expect(host.close.mock.invocationCallOrder[0]).toBeLessThan(
    host.invoke.mock.invocationCallOrder[0] ?? 0,
  );
  const call = host.invoke.mock.calls[0] ?? [];
  expect(call[0]).toBe("profile-1");
  expect(call[1]).toBe("tab-1");
  expect(call[2]).toBe(host.actions[0]);
  expect(call[3]).toBeInstanceOf(DOMRect);
});

test("Open says so and stays in Settings when the manager has no action to invoke", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await screen.getByRole("button", { name: "Open", exact: true }).click();
  await expect.element(screen.getByText(/Bitwarden is not ready to open yet/u)).toBeVisible();
  expect(host.close).not.toHaveBeenCalled();
  expect(host.invoke).not.toHaveBeenCalled();
});

test("the pin switch pins and unpins, and a full row blocks a new pin", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await screen.getByRole("switch", { name: "Show Bitwarden beside the + button" }).click();
  expect(host.setPinned).toHaveBeenCalledWith(BITWARDEN, true);
  await screen.unmount();

  host.installed = [view(BITWARDEN, "Bitwarden", { pinned: true })];
  const pinned = await render(PasswordManagerGroup);
  await pinned.getByRole("switch", { name: "Show Bitwarden beside the + button" }).click();
  expect(host.setPinned).toHaveBeenLastCalledWith(BITWARDEN, false);
  await pinned.unmount();

  host.installed = [
    view(BITWARDEN, "Bitwarden"),
    ...["a", "b", "c"].map((x) => view(`other-${x}`, x, { pinned: true })),
  ];
  const full = await render(PasswordManagerGroup);
  await expect
    .element(full.getByRole("switch", { name: "Show Bitwarden beside the + button" }))
    .toBeDisabled();
});

test("the group says where the manager lives once one is installed", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await expect.element(screen.getByText(/beside the \+ in the tab list/u)).toBeVisible();
});
