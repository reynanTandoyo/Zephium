import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import PinnedExtensions from "../components/PinnedExtensions.svelte";

const native = vi.hoisted(() => ({
  actions: [] as unknown[],
  installed: [] as {
    install_id: string;
    name: string;
    pinned: boolean;
    enabled: boolean;
    icon: string | null;
  }[],
  invoke: vi.fn(async (..._args: unknown[]) => {}),
}));
vi.mock("$domain/webext", () => ({
  webext: {
    list: () => native.installed,
    byInstall: (install: string) =>
      native.installed.find((item) => item.install_id === install) ?? null,
    MAX_PINNED: 3,
  },
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "profile" }), activeId: () => "tab" },
}));
vi.mock("$domain/extensions", async () => ({
  // The webext domain asks the real leaf module (no import cycle through this mock).
  isPasswordManager: (
    await vi.importActual<typeof import("$domain/extensions")>("$domain/extensions")
  ).isPasswordManager,
  extensions: {
    activeActions: () => native.actions,
    isInvoking: () => false,
    invoke: native.invoke,
    menu: vi.fn(),
  },
}));

const ext = (id: string, overrides: Partial<(typeof native.installed)[number]> = {}) => ({
  install_id: id,
  name: `Extension ${id}`,
  pinned: true,
  enabled: true,
  icon: null,
  ...overrides,
});

const action = (id: string) => ({
  runtime: { install_id: id, generation: "g" },
  revision: "r1",
  label: `Extension ${id}`,
  badge: id === "a" ? "3" : "",
  unread_badge: false,
  enabled: true,
  presents_popup: true,
  icon_rgba_base64: null,
});

afterEach(() => vi.clearAllMocks());

test("only pinned and enabled extensions get a button, three at most, badges included", async () => {
  native.actions = ["a", "b", "c", "d", "e"].map(action);
  native.installed = [
    ext("a"),
    ext("b", { pinned: false }),
    ext("c"),
    ext("off", { enabled: false }),
    ext("d"),
    ext("e"),
  ];
  const screen = await render(PinnedExtensions);
  const buttons = screen.container.querySelectorAll("button[data-pinned-extension]");
  expect([...buttons].map((button) => button.getAttribute("data-pinned-extension"))).toEqual([
    "a",
    "c",
    "d",
  ]);
  await expect.element(screen.getByRole("button", { name: "Extension a" })).toHaveTextContent("3");
  await screen.getByRole("button", { name: "Extension c" }).click();
  expect(native.invoke).toHaveBeenCalledExactlyOnceWith(
    "profile",
    "tab",
    native.actions[2],
    expect.any(DOMRect),
  );
});

test("pinned extension stays visible, disabled, and at the same rect when the page has no action", async () => {
  const iconData =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  native.installed = [ext("bw", { name: "Bitwarden", icon: iconData })];
  native.actions = [action("bw")];

  const onWeb = await render(PinnedExtensions);
  const webBtn = onWeb.container.querySelector<HTMLButtonElement>(
    "button[data-pinned-extension='bw']",
  )!;
  expect(webBtn.disabled).toBe(false);
  const webRect = webBtn.getBoundingClientRect();
  await onWeb.unmount();

  native.actions = [];
  const onNewTab = await render(PinnedExtensions);
  const ntBtn = onNewTab.container.querySelector<HTMLButtonElement>(
    "button[data-pinned-extension='bw']",
  )!;
  expect(ntBtn.disabled).toBe(true);
  expect(ntBtn.title).toContain("Bitwarden");
  expect(ntBtn.title).toContain("Not available on this page");
  const img = ntBtn.querySelector<HTMLImageElement>("img.ext-icon");
  expect(img?.src).toBe(iconData);
  const ntRect = ntBtn.getBoundingClientRect();
  expect(ntRect.left).toBeCloseTo(webRect.left, 0);
  expect(ntRect.top).toBeCloseTo(webRect.top, 0);
  expect(ntRect.width).toBeCloseTo(webRect.width, 0);
  expect(ntRect.height).toBeCloseTo(webRect.height, 0);
});

test("nothing pinned draws nothing", async () => {
  native.actions = [action("a")];
  native.installed = [ext("a", { pinned: false })];
  const screen = await render(PinnedExtensions);
  expect(screen.container.querySelector(".pins")).toBeNull();
});
