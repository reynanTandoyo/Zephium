import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import "$shared/ui/Menu/surface.css";
import ExtensionsSection from "../components/ExtensionsSection.svelte";

type Action = {
  runtime: { install_id: string; generation: string };
  revision: string;
  label: string;
  badge: string;
  unread_badge: boolean;
  enabled: boolean;
  presents_popup: boolean;
  icon_rgba_base64: string | null;
};

const native = vi.hoisted(() => ({
  available: true,
  actions: [] as unknown[],
  shortcut: null as null | {
    runtime: { install_id: string; generation: string };
    action_revision: string;
    projection_revision: string;
  },
  invoke: vi.fn(async (..._args: unknown[]) => {}),
  consume: vi.fn((_revision: string) => true),
  open: vi.fn(async (_page: string) => {}),
  hidden: [] as string[],
  setHidden: vi.fn(async (_id: string, _hidden: boolean) => {}),
}));
vi.mock("$domain/webext", () => ({
  webext: {
    isAvailable: () => native.available,
    byInstall: (install: string) => ({
      id: `ext-${install}`,
      name: `Extension ${install}`,
      hidden: native.hidden.includes(install),
    }),
    setHidden: native.setHidden,
  },
}));
vi.mock("$domain/surface", () => ({ surface: { open: native.open } }));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "profile" }), activeId: () => "tab" },
}));
vi.mock("$domain/extensions", async () => ({
  // Only the webext domain asks this; none of these tests install a password manager.
  isPasswordManager: () => false,
  extensions: {
    activeActions: () => native.actions,
    failureReason: () => null,
    isInvoking: () => false,
    actionShortcut: () => native.shortcut,
    consumeActionShortcut: native.consume,
    invoke: native.invoke,
  },
}));

const action = (id: string, over: Partial<Action> = {}): Action => ({
  runtime: { install_id: id, generation: "g" },
  revision: "r1",
  label: `Extension ${id}`,
  badge: "",
  unread_badge: false,
  enabled: true,
  presents_popup: true,
  icon_rgba_base64: null,
  ...over,
});

beforeEach(() => {
  native.available = true;
  native.actions = [];
  native.shortcut = null;
  native.hidden = [];
});
afterEach(() => vi.clearAllMocks());

test("without extensions there is nothing to draw, not even a hairline's worth", async () => {
  native.available = false;
  const screen = await render(ExtensionsSection);
  expect(screen.container.querySelector(".extensions")).toBeNull();
  await expect
    .element(screen.getByRole("button", { name: "Manage extensions" }))
    .not.toBeInTheDocument();
});

test("each hidden extension's action is a button named for it, beside the way to manage them", async () => {
  native.actions = [action("a"), action("b", { enabled: false })];
  native.hidden = ["a", "b"];
  const screen = await render(ExtensionsSection);
  await expect.element(screen.getByRole("button", { name: "Extension a" })).toBeEnabled();
  await expect.element(screen.getByRole("button", { name: "Extension b" })).toBeDisabled();
  await expect.element(screen.getByRole("button", { name: "Manage extensions" })).toBeVisible();
});

test("with no actions the way to manage them stays", async () => {
  const screen = await render(ExtensionsSection);
  await expect.element(screen.getByRole("button", { name: "Manage extensions" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: /^Extension / })).not.toBeInTheDocument();
});

test("pressing a hidden extension's action opens it from the page's tab, and leaves the panel", async () => {
  native.actions = [action("a")];
  native.hidden = ["a"];
  const screen = await render(ExtensionsSection);
  const tile = screen.getByRole("button", { name: "Extension a" });
  await expect.element(tile).toHaveAttribute("data-dismiss");
  await tile.click();
  expect(native.invoke).toHaveBeenCalledExactlyOnceWith(
    "profile",
    "tab",
    native.actions[0],
    expect.any(DOMRect),
  );
});

test("an extension's key opens its action without the panel ever being opened", async () => {
  native.actions = [action("a")];
  native.shortcut = {
    runtime: { install_id: "a", generation: "g" },
    action_revision: "r1",
    projection_revision: "p1",
  };
  await render(ExtensionsSection);
  await expect.poll(() => native.invoke.mock.calls.length).toBe(1);
  expect(native.consume).toHaveBeenCalledWith("p1");
});

test("Manage extensions opens the extensions page and leaves the panel", async () => {
  const screen = await render(ExtensionsSection);
  const manage = screen.getByRole("button", { name: "Manage extensions" });
  await expect.element(manage).toHaveAttribute("data-dismiss");
  await manage.click();
  expect(native.open).toHaveBeenCalledExactlyOnceWith("extensions");
});

// The panel's width at the default 240px column, less its own padding.
const panelWidth = "228px";

const rect = (element: Element) => element.getBoundingClientRect();

test("the way to manage them heads a row for each hidden extension", async () => {
  native.actions = [action("a"), action("b"), action("c")];
  native.hidden = ["a", "b", "c"];
  const screen = await render(ExtensionsSection);
  screen.container.style.inlineSize = panelWidth;
  const head = screen.container.querySelector<HTMLElement>(".row")!;
  const manage = screen.getByRole("button", { name: "Manage extensions" });
  await expect.element(manage).toHaveTextContent("Extensions");
  expect(head.offsetHeight).toBe(34);
  expect(Math.round(rect(manage.element().querySelector(".name")!).left - rect(head).left)).toBe(8);
  const items = [
    ...screen.container.querySelectorAll<HTMLElement>("button[data-extension-install]"),
  ];
  expect(items).toHaveLength(3);
  for (const [index, item] of items.entries()) {
    expect(rect(item).top).toBeGreaterThanOrEqual(rect(head).bottom);
    if (index > 0) expect(rect(item).top).toBeGreaterThanOrEqual(rect(items[index - 1]!).bottom);
    expect(item.textContent).toContain(`Extension ${["a", "b", "c"][index]}`);
  }
});

test("only a hidden extension has a row, with a button to show it in the sidebar", async () => {
  native.actions = [action("a"), action("b"), action("c")];
  native.hidden = ["b"];
  const screen = await render(ExtensionsSection);
  const rows = [...screen.container.querySelectorAll("button[data-extension-install]")];
  expect(rows.map((row) => row.getAttribute("data-extension-install"))).toEqual(["b"]);
  expect(screen.container.querySelectorAll("button.pin")).toHaveLength(1);
  await expect.element(screen.getByRole("button", { name: "Show in sidebar" })).toBeEnabled();
});

test("the eye button of a hidden extension shows it in the sidebar again", async () => {
  native.actions = [action("a"), action("b")];
  native.hidden = ["a", "b"];
  const screen = await render(ExtensionsSection);
  const show = screen.getByRole("button", { name: "Show in sidebar" });
  await expect.element(show.first()).toBeEnabled();
  await show.first().click();
  expect(native.setHidden).toHaveBeenCalledExactlyOnceWith("ext-a", false);
});

test("with no extension hidden the group of rows is empty and hidden", async () => {
  native.actions = [action("a"), action("b")];
  const screen = await render(ExtensionsSection);
  const group = screen.container.querySelector<HTMLElement>("[data-zephium-extension-actions]")!;
  expect(group.matches(":empty")).toBe(true);
  expect(getComputedStyle(group).display).toBe("none");
  await expect.element(screen.getByRole("button", { name: "Manage extensions" })).toBeVisible();
});

test("a visible extension's key opens it from its sidebar button", async () => {
  native.actions = [action("a")];
  native.shortcut = {
    runtime: { install_id: "a", generation: "g" },
    action_revision: "r1",
    projection_revision: "p1",
  };
  // Placed away from the panel, so the popup's anchor shows which element it used.
  const sidebar = document.createElement("button");
  sidebar.dataset.pinnedExtension = "a";
  sidebar.style.position = "fixed";
  sidebar.style.left = "300px";
  sidebar.style.top = "40px";
  document.body.append(sidebar);
  try {
    const screen = await render(ExtensionsSection);
    expect(screen.container.querySelector("button[data-extension-install]")).toBeNull();
    await expect.poll(() => native.invoke.mock.calls.length).toBe(1);
    expect(native.consume).toHaveBeenCalledWith("p1");
    expect(native.invoke).toHaveBeenCalledWith(
      "profile",
      "tab",
      native.actions[0],
      expect.any(DOMRect),
    );
    const [, , , anchor] = native.invoke.mock.calls[0]!;
    expect((anchor as DOMRect).left).toBe(sidebar.getBoundingClientRect().left);
  } finally {
    sidebar.remove();
  }
});

test("a hidden extension's key opens it from its row, the menu's own button", async () => {
  native.actions = [action("a")];
  native.hidden = ["a"];
  native.shortcut = {
    runtime: { install_id: "a", generation: "g" },
    action_revision: "r1",
    projection_revision: "p1",
  };
  const screen = await render(ExtensionsSection);
  await expect.poll(() => native.invoke.mock.calls.length).toBe(1);
  expect(native.consume).toHaveBeenCalledWith("p1");
  const row = screen.container.querySelector("button[data-extension-install='a']")!;
  const [, , , anchor] = native.invoke.mock.calls[0]!;
  expect((anchor as DOMRect).left).toBe(rect(row).left);
});

test("a hidden extension whose action is disabled is not opened by its key", async () => {
  native.actions = [action("a", { enabled: false })];
  native.hidden = ["a"];
  native.shortcut = {
    runtime: { install_id: "a", generation: "g" },
    action_revision: "r1",
    projection_revision: "p1",
  };
  await render(ExtensionsSection);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(native.invoke).not.toHaveBeenCalled();
  expect(native.consume).not.toHaveBeenCalled();
});

test("many extensions stay inside the panel", async () => {
  const ids = Array.from({ length: 9 }, (_, index) => `x${index}`);
  native.actions = ids.map((id) => action(id));
  native.hidden = ids;
  const screen = await render(ExtensionsSection);
  screen.container.style.inlineSize = panelWidth;
  await expect.element(screen.getByRole("button", { name: "Extension x8" })).toBeVisible();
  const box = rect(screen.container.querySelector(".extensions")!);
  for (const item of screen.container.querySelectorAll("button[data-extension-install]")) {
    expect(rect(item).left).toBeGreaterThanOrEqual(box.left);
    expect(rect(item).right).toBeLessThanOrEqual(box.right);
  }
});

test("each button has its own hover, and the others keep none", async () => {
  native.actions = [action("a"), action("b")];
  native.hidden = ["a", "b"];
  const screen = await render(ExtensionsSection);
  screen.container.style.inlineSize = panelWidth;
  const a = screen.getByRole("button", { name: "Extension a" });
  const b = screen.getByRole("button", { name: "Extension b" });
  const manage = screen.getByRole("button", { name: "Manage extensions" });
  // Whether a button has a plate of its own: the fill is not fully transparent.
  const lit = (locator: typeof a) => {
    const fill = getComputedStyle(locator.element()).backgroundColor;
    return Number(/,\s*([\d.]+)\)$/u.exec(fill)?.[1] ?? 1) > 0;
  };
  expect(lit(a) || lit(b) || lit(manage)).toBe(false);
  await a.hover();
  await expect.poll(() => lit(a)).toBe(true);
  expect(lit(b)).toBe(false);
  expect(lit(manage)).toBe(false);
  await manage.hover();
  await expect.poll(() => lit(manage)).toBe(true);
  await expect.poll(() => lit(a)).toBe(false);
  expect(lit(b)).toBe(false);
});

test("the keyboard reaches the manager and then each hidden extension, each with a ring", async () => {
  native.actions = [action("a")];
  native.hidden = ["a"];
  const screen = await render(ExtensionsSection);
  const manage = screen.getByRole("button", { name: "Manage extensions" });
  manage.element().focus({ focusVisible: true } as FocusOptions);
  await expect.element(manage).toHaveFocus();
  expect(getComputedStyle(manage.element()).outlineStyle).toBe("solid");
  const tile = screen.getByRole("button", { name: "Extension a" });
  tile.element().focus({ focusVisible: true } as FocusOptions);
  await expect.element(tile).toHaveFocus();
  expect(getComputedStyle(tile.element()).outlineStyle).toBe("solid");
});
