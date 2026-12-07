import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { webext } from "$domain/webext";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import PinnedExtensions from "../components/PinnedExtensions.svelte";
import { chooseFromButtonMenu } from "../lib/button-menu";

// "Use on this site" on a pinned password manager's button menu (T-487). The
// real webext domain runs; only the native commands and the page are mocked.
// Real password manager ids (Bitwarden, Kee) and an extension that is not one.
const { BITWARDEN, KEE, OTHER } = vi.hoisted(() => ({
  BITWARDEN: "nngceckbapebfimnlniiiahkandclblb",
  KEE: "mmhlniccooihdimnnjhamobppdhaolme",
  OTHER: "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
}));

const native = vi.hoisted(() => ({
  list: vi.fn(),
  readPrefs: vi.fn(),
  setPrefs: vi.fn(),
  setPinned: vi.fn(),
  popup: vi.fn(),
  invoke: vi.fn(),
  actions: [] as unknown[],
  activeUrl: null as string | null,
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionManagerPrefs: native.readPrefs,
    webExtensionSetManagerPrefs: native.setPrefs,
    webExtensionSetPinned: native.setPinned,
    extensionButtonMenuPopup: native.popup,
  });
});
vi.mock("$domain/tabs", () => ({
  tabs: {
    profile: () => ({ id: "profile" }),
    activeId: () => "tab",
    activeTab: () => (native.activeUrl === null ? undefined : { url: native.activeUrl }),
  },
}));
// Not importOriginal: the real index imports the webext domain, which imports
// this module back, so the mock would load itself.
vi.mock("$domain/extensions", () => ({
  isPasswordManager: (id: string) => id === BITWARDEN || id === KEE,
  extensions: {
    activeActions: () => native.actions,
    isInvoking: () => false,
    invoke: native.invoke,
    menu: vi.fn(),
  },
}));

function view(id: string, install: string, name: string) {
  return {
    profile_id: "profile",
    install_id: install,
    id,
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
    has_options: true,
    held_update: null,
    sideloaded: false,
    pinned: true,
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
    presents_popup: true,
    icon_rgba_base64: null,
  };
}

const bitwarden = view(BITWARDEN, "install-bw", "Bitwarden");
const kee = view(KEE, "install-kee", "Kee");
const other = view(OTHER, "install-other", "Ad blocker");

beforeEach(async () => {
  vi.clearAllMocks();
  native.list.mockResolvedValue({ status: "ok", data: [bitwarden, kee, other] });
  native.readPrefs.mockResolvedValue({
    status: "ok",
    data: { managers: [], default: null, sites: {} },
  });
  native.setPrefs.mockResolvedValue({ status: "ok", data: null });
  native.setPinned.mockResolvedValue({ status: "ok", data: null });
  native.popup.mockResolvedValue(true);
  native.actions = [
    action("install-bw", "Bitwarden"),
    action("install-kee", "Kee"),
    action("install-other", "Ad blocker"),
  ];
  native.activeUrl = "https://Example.com/login";
  // Each test starts with no saved choice loaded and nothing written.
  webext.loadManagerChoice({ default: null, sites: {} });
  await webext.refresh();
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

function rect(element: Element) {
  const box = element.getBoundingClientRect();
  return { x: box.x, y: box.y, width: box.width, height: box.height };
}

// The pinned row and each button in it: the stable frame the menu must not move.
function stage() {
  const container = document.querySelector(".pins");
  if (!(container instanceof HTMLElement)) throw new Error("the pinned row is missing");
  return {
    container: rect(container),
    buttons: [...document.querySelectorAll("[data-pinned-extension]")].map(rect),
  };
}

function insideRow(snapshot: ReturnType<typeof stage>): boolean {
  const { container, buttons } = snapshot;
  return buttons.every(
    (button) =>
      button.x >= container.x &&
      button.x + button.width <= container.x + container.width + 0.5 &&
      button.y >= container.y &&
      button.y + button.height <= container.y + container.height + 0.5,
  );
}

// The entries of the menu opened last; the native menu draws them.
function lastEntries(): Array<Record<string, unknown>> {
  return (native.popup.mock.lastCall?.[1] ?? []) as Array<Record<string, unknown>>;
}

function useHere(entries: Array<Record<string, unknown>>) {
  return entries.find((entry) => entry.choice === "use_here");
}

test("a pinned manager offers Use on this site for the page, the row keeps its place, and the choice is saved for the page's host", async () => {
  const screen = await render(PinnedExtensions);
  const before = stage();
  const bitwardenButton = screen.getByRole("button", { name: "Bitwarden" });

  await userEvent.click(bitwardenButton, { button: "right" });
  expect(native.popup).toHaveBeenCalledOnce();
  expect(stage()).toEqual(before);
  expect(useHere(lastEntries())).toEqual({
    kind: "item",
    choice: "use_here",
    label: m.extensions_use_here(),
    enabled: true,
  });

  expect(chooseFromButtonMenu("extension.menu=use_here:install-bw", vi.fn())).toBe(true);
  await vi.waitFor(() => expect(native.setPrefs).toHaveBeenCalledOnce());
  expect(native.setPrefs).toHaveBeenLastCalledWith({
    managers: [BITWARDEN, KEE],
    default: null,
    sites: { "example.com": BITWARDEN },
  });
  expect(stage()).toEqual(before);

  // Once chosen, the row says so by being disabled.
  await userEvent.click(bitwardenButton, { button: "right" });
  expect(useHere(lastEntries())).toMatchObject({ choice: "use_here", enabled: false });
  expect(stage()).toEqual(before);
});

test("Use on this site is left out for an extension that is not a password manager, and with one manager installed", async () => {
  const screen = await render(PinnedExtensions);

  await userEvent.click(screen.getByRole("button", { name: "Ad blocker" }), { button: "right" });
  expect(useHere(lastEntries())).toBeUndefined();

  native.list.mockResolvedValue({ status: "ok", data: [bitwarden, other] });
  await webext.refresh();
  await userEvent.click(screen.getByRole("button", { name: "Bitwarden" }), { button: "right" });
  expect(useHere(lastEntries())).toBeUndefined();

  expect(native.setPrefs).not.toHaveBeenCalled();
});

test("the pinned buttons keep their rectangles in light and dark themes, and under German and Russian labels", async () => {
  const screen = await render(PinnedExtensions);
  const baseline = stage();
  expect(insideRow(baseline)).toBe(true);
  const bitwardenButton = screen.getByRole("button", { name: "Bitwarden" });

  for (const theme of ["light", "dark"]) {
    document.documentElement.dataset.theme = theme;
    expect(stage()).toEqual(baseline);
    await userEvent.click(bitwardenButton, { button: "right" });
    expect(stage()).toEqual(baseline);
    expect(useHere(lastEntries())?.label).toBe(m.extensions_use_here());
  }

  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    // The label is translated, so the test really reads the locale's text.
    expect(m.extensions_use_here()).not.toBe("Use on this site");
    expect(stage()).toEqual(baseline);
    await userEvent.click(bitwardenButton, { button: "right" });
    expect(useHere(lastEntries())?.label).toBe(m.extensions_use_here());
    expect(stage()).toEqual(baseline);
    expect(insideRow(stage())).toBe(true);
  }
});

test("the keyboard reaches a pinned manager, Enter and Space act on it, and the menu key opens the same menu with focus kept on the button", async () => {
  const screen = await render(PinnedExtensions);
  const bitwardenButton = screen.getByRole("button", { name: "Bitwarden" });
  bitwardenButton.element().focus({ focusVisible: true } as FocusOptions);
  await expect.element(bitwardenButton).toHaveFocus();
  expect(getComputedStyle(bitwardenButton.element()).outlineStyle).toBe("solid");

  await userEvent.keyboard("{Enter}");
  expect(native.invoke).toHaveBeenCalledTimes(1);
  await userEvent.keyboard(" ");
  expect(native.invoke).toHaveBeenCalledTimes(2);

  await userEvent.tab();
  await expect.element(screen.getByRole("button", { name: "Kee" })).toHaveFocus();
  await userEvent.tab({ shift: true });
  await expect.element(bitwardenButton).toHaveFocus();

  // The keyboard's menu key sends the same contextmenu event as a right click.
  bitwardenButton
    .element()
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  expect(useHere(lastEntries())).toMatchObject({ choice: "use_here", enabled: true });
  // The native menu takes no DOM focus, so the button keeps it and its ring.
  await expect.element(bitwardenButton).toHaveFocus();
  expect(getComputedStyle(bitwardenButton.element()).outlineStyle).toBe("solid");
});

// Last on purpose: the domain keeps "unavailable" for the rest of the page. Every
// host but Windows answers unavailable to a choice, which hides the row there.
test("a desktop that answers the choice as unavailable hides Use on this site", async () => {
  const screen = await render(PinnedExtensions);
  native.setPrefs.mockResolvedValueOnce({
    status: "error",
    error: "Extensions are unavailable in this build.",
  });
  await webext.setDefault(BITWARDEN);
  expect(native.setPrefs).toHaveBeenCalledOnce();
  expect(webext.managerChoiceAvailable()).toBe(false);

  await userEvent.click(screen.getByRole("button", { name: "Bitwarden" }), { button: "right" });
  expect(native.popup).toHaveBeenCalledOnce();
  expect(useHere(lastEntries())).toBeUndefined();
});
