import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import * as notices from "$session/notice.svelte";
import PinnedExtensions from "../components/PinnedExtensions.svelte";
import {
  actOnButtonChoice,
  buttonMenu,
  buttonMenuChoice,
  chooseFromButtonMenu,
} from "../lib/button-menu";

// Windows (#532): WebView2 lists none of an extension's own action items, so a
// right click asked the engine for a menu it refused, and nothing opened.
const native = vi.hoisted(() => ({
  popup: vi.fn(async (..._args: unknown[]) => true),
  engineMenu: vi.fn(),
  extensions: new Map<string, Record<string, unknown>>(),
  pinnedCount: 1,
  setPinned: vi.fn(async () => {}),
  setHidden: vi.fn(async (..._args: unknown[]) => {}),
  openOptions: vi.fn(async () => {}),
  requestRemoval: vi.fn(),
  // Password managers installed (by extension id), the page in front, and the
  // manager each site prefers (T-617).
  managerIds: [] as string[],
  activeUrl: null as string | null,
  preferred: {} as Record<string, string>,
  setPreferred: vi.fn(async (..._args: unknown[]) => {}),
}));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", () => ({
  commands: { extensionButtonMenuPopup: native.popup },
}));
vi.mock("$domain/webext", () => ({
  webext: {
    list: () => [...native.extensions.values()],
    byInstall: (install: string) => native.extensions.get(install) ?? null,
    pinnedCount: () => native.pinnedCount,
    MAX_PINNED: 3,
    setPinned: native.setPinned,
    setHidden: native.setHidden,
    openOptions: native.openOptions,
    requestRemoval: native.requestRemoval,
    managerChoiceAvailable: () => true,
    managerChoices: () => native.managerIds.map((id) => ({ id })),
    preferredFor: (host: string) => native.preferred[host] ?? null,
    setPreferred: native.setPreferred,
  },
}));
vi.mock("$domain/tabs", () => ({
  tabs: {
    profile: () => ({ id: "profile" }),
    activeId: () => "tab",
    activeTab: () => (native.activeUrl === null ? undefined : { url: native.activeUrl }),
  },
}));
vi.mock("$domain/extensions", () => ({
  isPasswordManager: (id: string) => native.managerIds.includes(id),
  extensions: {
    activeActions: () => [action("install-a")],
    isInvoking: () => false,
    invoke: vi.fn(),
    menu: native.engineMenu,
  },
}));

function action(install: string) {
  return {
    runtime: { install_id: install, generation: "g" },
    revision: "r1",
    label: "Dark Reader",
    badge: "",
    unread_badge: false,
    enabled: true,
    presents_popup: true,
    icon_rgba_base64: null,
  };
}

function installed(install: string, overrides: Record<string, unknown> = {}) {
  native.extensions.set(install, {
    id: `extension-${install}`,
    install_id: install,
    name: "Dark Reader",
    enabled: true,
    pinned: true,
    hidden: false,
    has_options: true,
    ...overrides,
  });
}

/** The icon-only actions of the open menu, by their labels, in order. */
const actionLabels = () =>
  [...document.querySelectorAll(".ui-menu-actions .ui-menu-action")].map((element) =>
    element.getAttribute("aria-label"),
  );

afterEach(() => {
  vi.clearAllMocks();
  native.extensions.clear();
  native.pinnedCount = 1;
  native.managerIds = [];
  native.activeUrl = null;
  native.preferred = {};
});

test("a pinned password manager offers Use on this site for the page, and choosing it sets the site", async () => {
  installed("install-a");
  native.managerIds = ["extension-install-a", "extension-install-b"];
  native.activeUrl = "https://Example.com/login";
  const screen = await render(PinnedExtensions);
  await userEvent.click(screen.getByRole("button", { name: "Dark Reader" }), { button: "right" });

  await expect.element(page.getByRole("menu", { name: "Dark Reader" })).toBeVisible();
  expect(native.popup).not.toHaveBeenCalled();
  const useHere = page.getByRole("menuitemcheckbox", { name: "Use on this site", exact: true });
  await expect.element(useHere).toBeVisible();
  await useHere.click();

  expect(native.setPreferred).toHaveBeenCalledExactlyOnceWith("example.com", "extension-install-a");
});

test("Use on this site is left out without a page, with one manager, or for an extension that is not a manager, and is disabled once chosen", async () => {
  installed("install-a");
  const { openButtonMenu } = await import("../lib/button-menu");
  const anchor = new DOMRect(10, 20, 30, 30);
  const hasRow = (call: number) =>
    (native.popup.mock.calls[call]?.[1] as Array<{ choice?: string }>).some(
      (entry) => entry.choice === "use_here",
    );

  native.managerIds = ["extension-install-a"];
  openButtonMenu("profile", action("install-a") as never, anchor, "example.com");
  native.managerIds = ["extension-install-a", "extension-install-b"];
  openButtonMenu("profile", action("install-a") as never, anchor, null);
  native.managerIds = ["extension-install-b", "extension-install-c"];
  openButtonMenu("profile", action("install-a") as never, anchor, "example.com");
  expect([hasRow(0), hasRow(1), hasRow(2)]).toEqual([false, false, false]);

  native.managerIds = ["extension-install-a", "extension-install-b"];
  native.preferred = { "example.com": "extension-install-a" };
  openButtonMenu("profile", action("install-a") as never, anchor, "example.com");
  expect(native.popup.mock.calls[3]?.[1]).toContainEqual({
    kind: "item",
    choice: "use_here",
    label: "Use on this site",
    enabled: false,
    checked: true,
  });
});

test("right-clicking a sidebar extension opens the browser's own entries in the shared DOM menu, Hide first", async () => {
  installed("install-a");
  const screen = await render(PinnedExtensions);
  const button = screen.getByRole("button", { name: "Dark Reader" });
  await userEvent.click(button, { button: "right" });

  expect(native.engineMenu).not.toHaveBeenCalled();
  expect(native.popup).not.toHaveBeenCalled();
  await expect.element(page.getByRole("menu", { name: "Dark Reader" })).toBeVisible();
  // No pin on Windows: the first action hides the button, the others follow.
  expect(actionLabels()).toEqual(["Hide from sidebar", "Options", "Remove…"]);
  await expect
    .element(page.getByRole("menuitem", { name: "Hide from sidebar", exact: true }))
    .toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: "Options", exact: true })).toBeVisible();
  await expect
    .element(page.getByRole("menuitem", { name: "Manage extensions", exact: true }))
    .toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: "Remove…", exact: true })).toBeVisible();
  await userEvent.keyboard("{Escape}");
});

test("a visible extension offers Hide from sidebar, and choosing it hides the button through the store with an Undo notice", async () => {
  installed("install-a");
  const screen = await render(PinnedExtensions);
  await userEvent.click(screen.getByRole("button", { name: "Dark Reader" }), { button: "right" });
  await expect.element(page.getByRole("menu", { name: "Dark Reader" })).toBeVisible();
  await page.getByRole("menuitem", { name: "Hide from sidebar", exact: true }).click();

  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("extension-install-a", true);
  const shown = notices.notice();
  expect(shown?.text).toBe(m.webext_hidden_notice());
  expect(shown?.kind).toBe("extension");
  expect(shown?.undo?.label).toBe(m.notice_undo());
  shown?.undo?.run();
  expect(native.setHidden).toHaveBeenLastCalledWith("extension-install-a", false);
  if (shown) notices.dismiss(shown.id);
});

test("a hidden extension offers Show in sidebar first, and choosing it shows the button again", () => {
  installed("install-a", { hidden: true });
  const built = buttonMenu(action("install-a") as never);
  expect(built?.actions.map((item) => [item.id, item.label])).toEqual([
    ["show", "Show in sidebar"],
    ["options", "Options"],
    ["remove", "Remove…"],
  ]);

  actOnButtonChoice("show", "install-a", vi.fn());
  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("extension-install-a", false);
});

test("an extension gone before the right click opens nothing", async () => {
  const { openButtonMenu } = await import("../lib/button-menu");
  openButtonMenu("profile", action("install-gone") as never, new DOMRect());
  expect(native.popup).not.toHaveBeenCalled();
});

test("each relayed choice acts on that extension", () => {
  installed("install-a");
  const openExtensions = vi.fn();

  expect(chooseFromButtonMenu("extension.menu=unpin:install-a", openExtensions)).toBe(true);
  expect(native.setPinned).toHaveBeenLastCalledWith("extension-install-a", false);
  expect(chooseFromButtonMenu("extension.menu=pin:install-a", openExtensions)).toBe(true);
  expect(native.setPinned).toHaveBeenLastCalledWith("extension-install-a", true);
  chooseFromButtonMenu("extension.menu=options:install-a", openExtensions);
  expect(native.openOptions).toHaveBeenCalledExactlyOnceWith("extension-install-a");
  expect(openExtensions).not.toHaveBeenCalled();

  chooseFromButtonMenu("extension.menu=manage:install-a", openExtensions);
  expect(openExtensions).toHaveBeenCalledOnce();
  expect(native.requestRemoval).not.toHaveBeenCalled();

  // Remove… asks on the Extensions page, never removes from the menu.
  chooseFromButtonMenu("extension.menu=remove:install-a", openExtensions);
  expect(native.requestRemoval).toHaveBeenCalledExactlyOnceWith("extension-install-a");
  expect(openExtensions).toHaveBeenCalledTimes(2);
});

test("a malformed or stale choice does nothing", () => {
  installed("install-a");
  const openExtensions = vi.fn();
  for (const command of [
    "extensions.manage",
    "extension.action=install-a",
    "extension.menu=",
    "extension.menu=remove",
    "extension.menu=remove:",
    "extension.menu=:install-a",
    "extension.menu=uninstall:install-a",
    "extension.menu=Remove:install-a",
  ]) {
    expect(buttonMenuChoice(command), command).toBeNull();
    expect(chooseFromButtonMenu(command, openExtensions), command).toBe(false);
  }
  // A choice for an extension removed since the menu opened is spent quietly.
  expect(chooseFromButtonMenu("extension.menu=remove:install-gone", openExtensions)).toBe(true);
  expect(native.setPinned).not.toHaveBeenCalled();
  expect(native.openOptions).not.toHaveBeenCalled();
  expect(native.requestRemoval).not.toHaveBeenCalled();
  expect(openExtensions).not.toHaveBeenCalled();
});
