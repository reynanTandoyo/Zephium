import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import DockPinsHarness from "./DockPinsHarness.svelte";

const native = vi.hoisted(() => ({
  actions: [] as unknown[],
  pinned: [] as string[],
  invoke: vi.fn(async (..._args: unknown[]) => {}),
}));
vi.mock("$domain/webext", () => ({
  webext: {
    list: () =>
      native.pinned.map((install) => ({
        install_id: install,
        name: `Extension ${install}`,
        pinned: true,
        enabled: true,
        icon: null,
      })),
    byInstall: (install: string) => ({
      name: `Extension ${install}`,
      pinned: native.pinned.includes(install),
    }),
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
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const action = (id: string, label = `Extension ${id}`) => ({
  runtime: { install_id: id, generation: "g" },
  revision: "r1",
  label,
  badge: "",
  unread_badge: false,
  enabled: true,
  presents_popup: true,
  icon_rgba_base64: null,
});

afterEach(() => vi.clearAllMocks());

const rect = (element: Element | null) => {
  const box = element!.getBoundingClientRect();
  return [box.left, box.top, box.width, box.height];
};

for (const compact of [false, true]) {
  const where = compact ? "rail" : "sidebar";

  test(`${where}: pinning a button does not move the Essentials or the foot`, async () => {
    native.actions = [action("a")];
    native.pinned = [];
    const empty = await render(DockPinsHarness, { compact });
    const before = rect(empty.container.querySelector("[data-essentials]"));
    expect(empty.container.querySelector("[data-pinned-extension]")).toBeNull();
    await empty.unmount();

    native.pinned = ["a"];
    const filled = await render(DockPinsHarness, { compact });
    const button = filled.container.querySelector<HTMLElement>("[data-pinned-extension]")!;
    expect(rect(filled.container.querySelector("[data-essentials]"))).toEqual(before);
    // Above the Essentials, never beside or below them.
    expect(button.getBoundingClientRect().bottom).toBeLessThanOrEqual(before[1]!);
    expect(button.closest("[data-dock-pins]")).not.toBeNull();
  });

  test(`${where}: three pins fit the column, long names included`, async () => {
    native.actions = [
      action("a", "Bitwarden Passwortmanager Erweiterung für sichere Anmeldedaten"),
      action("b", "Менеджер паролей с очень длинным названием расширения"),
      action("c"),
    ];
    native.pinned = ["a", "b", "c"];
    const screen = await render(DockPinsHarness, { compact });
    const column = screen.container.querySelector("[data-column]")!.getBoundingClientRect();
    const buttons = [...screen.container.querySelectorAll("[data-pinned-extension]")];
    expect(buttons).toHaveLength(3);
    for (const button of buttons) {
      const box = button.getBoundingClientRect();
      // The label is a name and a tooltip, never drawn, so the button keeps its size.
      expect([box.width, box.height]).toEqual([30, 30]);
      expect(box.left).toBeGreaterThanOrEqual(column.left);
      expect(box.right).toBeLessThanOrEqual(column.right);
    }
    const first = buttons[0]!;
    expect(first.getAttribute("aria-label")).toMatch(/Bitwarden/u);
    expect(first.getAttribute("title")).toMatch(/Bitwarden/u);
    expect(first.hasAttribute("disabled")).toBe(false);
  });

  test(`${where}: right to left keeps the buttons inside the column`, async () => {
    native.actions = [action("a"), action("b")];
    native.pinned = ["a", "b"];
    const screen = await render(DockPinsHarness, { compact, dir: "rtl" });
    const column = screen.container.querySelector("[data-column]")!.getBoundingClientRect();
    const [first, second] = [...screen.container.querySelectorAll("[data-pinned-extension]")];
    const one = first!.getBoundingClientRect();
    expect(one.right).toBeLessThanOrEqual(column.right);
    expect(one.left).toBeGreaterThanOrEqual(column.left);
    if (!compact) expect(second!.getBoundingClientRect().right).toBeLessThanOrEqual(one.left);
  });
}

test("a pinned button invokes its popup from its own rectangle", async () => {
  native.actions = [action("a")];
  native.pinned = ["a"];
  const screen = await render(DockPinsHarness, {});
  const button = screen.container.querySelector<HTMLElement>("[data-pinned-extension]")!;
  button.click();
  expect(native.invoke).toHaveBeenCalledOnce();
  const anchor = native.invoke.mock.calls[0]![3] as DOMRect;
  const box = button.getBoundingClientRect();
  expect([anchor.left, anchor.top, anchor.width, anchor.height]).toEqual([
    box.left,
    box.top,
    box.width,
    box.height,
  ]);
});
