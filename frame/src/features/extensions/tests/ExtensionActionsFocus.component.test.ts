import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { mount, tick, unmount } from "svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { webext } from "$domain/webext";
import * as m from "$shared/i18n/messages";
import ExtensionActions from "../components/ExtensionActions.svelte";

// Showing a hidden extension from its row in the panel (T-1556). The real webext
// domain runs, so the row goes away as it does in the app; only the native
// commands and the other domains are mocked.
const native = vi.hoisted(() => ({
  list: vi.fn(),
  readPrefs: vi.fn(),
  setPinned: vi.fn(),
  setHidden: vi.fn(),
  invoke: vi.fn(),
  actions: [] as unknown[],
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$domain/surface", () => ({ surface: { open: vi.fn() } }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionManagerPrefs: native.readPrefs,
    webExtensionSetPinned: native.setPinned,
    webExtensionSetHidden: native.setHidden,
  });
});
vi.mock("$domain/tabs", () => ({
  tabs: {
    profile: () => ({ id: "profile" }),
    activeId: () => "tab",
  },
}));
// Not importOriginal: the real index imports the webext domain, which imports
// this module back, so the mock would load itself.
vi.mock("$domain/extensions", () => ({
  isPasswordManager: () => false,
  isVpnExtension: () => false,
  extensions: {
    activeActions: () => native.actions,
    actionShortcut: () => null,
    consumeActionShortcut: () => false,
    isInvoking: () => false,
    invoke: native.invoke,
    menu: vi.fn(),
  },
}));

function extension(install: string, name: string) {
  return {
    profile_id: "profile",
    install_id: install,
    id: `id-${install}`,
    name,
    version: "1.0.0",
    description: "",
    enabled: true,
    icon: null,
    state: "running",
    error: null,
    warnings: [],
    limitations: [],
    access: "all",
    sites: [],
    site_scoped: false,
    has_options: false,
    held_update: null,
    sideloaded: false,
    hidden: true,
    pinned: false,
  };
}

function action(install: string, label: string) {
  return {
    runtime: { install_id: install, generation: "g" },
    revision: "r1",
    label,
    badge: "",
    unread_badge: false,
    enabled: true,
    presents_popup: false,
    icon_rgba_base64: null,
  };
}

// The panel's tray body: it takes the keyboard when the panel opens, so it is the
// nearest focusable parent of the rows, as it is in the app.
let panel: HTMLDivElement;
let teardown: () => void = () => undefined;

// Mounts the rows of the given hidden extensions in the panel. It mounts after
// the list is loaded, because the rows read the actions once when they mount.
async function openPanel(...names: Array<[install: string, name: string]>) {
  native.list.mockResolvedValue({
    status: "ok",
    data: names.map(([install, name]) => extension(install, name)),
  });
  native.actions = names.map(([install, name]) => action(install, name));
  await webext.refresh();

  panel = document.createElement("div");
  panel.tabIndex = -1;
  document.body.append(panel);
  const instance = mount(ExtensionActions, { target: panel });
  teardown = () => {
    void unmount(instance);
    panel.remove();
  };
  await tick();
}

beforeEach(() => {
  vi.clearAllMocks();
  native.setHidden.mockResolvedValue({ status: "ok", data: null });
  native.setPinned.mockResolvedValue({ status: "ok", data: null });
  native.readPrefs.mockResolvedValue({
    status: "ok",
    data: { managers: [], default: null, sites: {} },
  });
});

afterEach(() => {
  teardown();
});

const showButtons = () => page.getByRole("button", { name: m.webext_show(), exact: true });
const rowCount = () => panel.querySelectorAll(".row").length;

test("showing the first of two hidden extensions moves the focus to the next row's button, never to the body", async () => {
  await openPanel(["install-a", "Alpha"], ["install-b", "Beta"]);

  await userEvent.click(showButtons().nth(0));

  await vi.waitFor(() => expect(rowCount()).toBe(1));
  await expect.element(showButtons()).toHaveFocus();
  expect(document.activeElement).not.toBe(document.body);
  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("id-install-a", false);
});

test("showing the last of two hidden extensions moves the focus to the row before, never to the body", async () => {
  await openPanel(["install-a", "Alpha"], ["install-b", "Beta"]);

  await userEvent.click(showButtons().nth(1));

  await vi.waitFor(() => expect(rowCount()).toBe(1));
  await expect.element(showButtons()).toHaveFocus();
  expect(document.activeElement).not.toBe(document.body);
  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("id-install-b", false);
});

test("showing the only hidden extension moves the focus to the panel's body, never to the document body", async () => {
  await openPanel(["install-a", "Alpha"]);

  await userEvent.click(showButtons());

  await vi.waitFor(() => expect(rowCount()).toBe(0));
  await vi.waitFor(() => expect(document.activeElement).toBe(panel));
  expect(document.activeElement).not.toBe(document.body);
});

test("two hidden extensions, one after the other: the focus follows the rows and is never the body", async () => {
  await openPanel(["install-a", "Alpha"], ["install-b", "Beta"]);

  await userEvent.click(showButtons().nth(0));
  await vi.waitFor(() => expect(rowCount()).toBe(1));
  await expect.element(showButtons()).toHaveFocus();

  await userEvent.click(showButtons());
  await vi.waitFor(() => expect(rowCount()).toBe(0));
  await vi.waitFor(() => expect(document.activeElement).toBe(panel));
  expect(document.activeElement).not.toBe(document.body);
  expect(native.setHidden).toHaveBeenCalledTimes(2);
});

test("a row that goes away while the focus is elsewhere leaves the focus where it was", async () => {
  await openPanel(["install-a", "Alpha"], ["install-b", "Beta"]);
  const elsewhere = document.createElement("button");
  elsewhere.textContent = "Elsewhere";
  panel.append(elsewhere);
  elsewhere.focus();
  expect(document.activeElement).toBe(elsewhere);

  // A programmatic click does not move the focus to the button, so the focus stays
  // on the button outside the rows.
  const first = panel.querySelector<HTMLButtonElement>(".pin");
  expect(first).not.toBeNull();
  first?.click();

  await vi.waitFor(() => expect(rowCount()).toBe(1));
  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("id-install-a", false);
  expect(document.activeElement).toBe(elsewhere);
});
