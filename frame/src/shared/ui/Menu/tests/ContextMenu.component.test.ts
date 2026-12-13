import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { ArrowReloadHorizontalIcon, Copy01Icon, Delete02Icon } from "@hugeicons/core-free-icons";
import {
  ContextMenu,
  contextMenuTrigger,
  setMenuFloat,
  type MenuAction,
  type MenuEntry,
  type MenuRect,
} from "../index";

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

const sampleEntries: MenuEntry[] = [
  { kind: "item", id: "reply", label: "Reply", hint: "R" },
  { kind: "item", id: "archive", label: "Archive", disabled: true },
  { kind: "separator" },
  { kind: "item", id: "delete", label: "Delete", danger: true },
];

function mountTarget(
  openFn: (event: MouseEvent | KeyboardEvent) => void,
  alignRight = false,
): {
  host: HTMLDivElement;
  target: HTMLButtonElement;
  sibling: HTMLButtonElement;
  cleanup: () => void;
} {
  const host = document.createElement("div");
  Object.assign(host.style, {
    display: "flex",
    justifyContent: alignRight ? "flex-end" : "flex-start",
    gap: "8px",
    padding: "16px",
  });
  const target = document.createElement("button");
  target.type = "button";
  target.textContent = "Message row";
  const sibling = document.createElement("button");
  sibling.type = "button";
  sibling.textContent = "Next row";
  host.append(target, sibling);
  document.body.append(host);
  const action = contextMenuTrigger(target, openFn);
  return {
    host,
    target,
    sibling,
    cleanup() {
      action.destroy();
      host.remove();
    },
  };
}

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  await page.viewport(1024, 768);
});

test("opens on right click at the pointer, renders disabled and danger rows, selects, and never shifts layout", async () => {
  const onselect = vi.fn();
  const screen = await render(ContextMenu, {
    label: "Message actions",
    entries: sampleEntries,
    onselect,
  });
  const { target, sibling, cleanup } = mountTarget((e) => screen.component.open(e));
  try {
    const targetBefore = rect(target);
    const siblingBefore = rect(sibling);

    target.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 120,
        clientY: 80,
        detail: 1,
      }),
    );

    const menu = page.getByRole("menu", { name: "Message actions" });
    await expect.element(menu).toBeVisible();
    expect(rect(target)).toEqual(targetBefore);
    expect(rect(sibling)).toEqual(siblingBefore);

    const archive = page.getByRole("menuitem", { name: "Archive" });
    await expect.element(archive).toHaveAttribute("aria-disabled", "true");
    const del = page.getByRole("menuitem", { name: "Delete" });
    await expect.element(del).toHaveAttribute("data-danger", "true");

    await page.getByRole("menuitem", { name: /Reply/u }).click();
    expect(onselect).toHaveBeenCalledExactlyOnceWith("reply");
    await expect.element(menu).not.toBeInTheDocument();
    expect(rect(target)).toEqual(targetBefore);
    expect(rect(sibling)).toEqual(siblingBefore);
  } finally {
    cleanup();
  }
});

test("opens on Shift+F10 and ContextMenu key, navigates with keyboard, and Escape returns focus", async () => {
  const onselect = vi.fn();
  const screen = await render(ContextMenu, {
    label: "Message actions",
    entries: sampleEntries,
    onselect,
  });
  const { target, cleanup } = mountTarget((e) => screen.component.open(e));
  try {
    target.focus();
    expect(document.activeElement).toBe(target);

    // Shift+F10 opens the menu.
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }),
    );
    const menu = page.getByRole("menu", { name: "Message actions" });
    await expect.element(menu).toBeVisible();

    // Escape closes and returns focus to the trigger.
    await userEvent.keyboard("{Escape}");
    await expect.element(menu).not.toBeInTheDocument();
    await vi.waitFor(() => expect(document.activeElement).toBe(target));

    // ContextMenu key opens the menu (Reply is first), ArrowDown skips disabled Archive to Delete, Enter selects it.
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true }),
    );
    await expect.element(menu).toBeVisible();
    // Keys go to the menu only once it holds focus; pressing earlier races the open.
    await vi.waitFor(() => expect(menu.element().contains(document.activeElement)).toBe(true));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(onselect).toHaveBeenCalledWith("delete");
  } finally {
    cleanup();
  }
});

test("clamps inside a 320px viewport near the right edge", async () => {
  await page.viewport(320, 400);
  const screen = await render(ContextMenu, {
    label: "Edge menu",
    entries: sampleEntries,
    onselect: vi.fn(),
  });
  const { target, cleanup } = mountTarget((e) => screen.component.open(e), true);
  try {
    target.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 310,
        clientY: 60,
        detail: 1,
      }),
    );
    const menu = page.getByRole("menu", { name: "Edge menu" });
    await expect.element(menu).toBeVisible();
    const box = rect(menu.element());
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(320);
  } finally {
    cleanup();
  }
});

for (const theme of ["dark", "light"] as const) {
  for (const [locale, longLabel] of [
    ["de", "Alle Nachrichten in diesem Ordner als gelesen markieren"],
    ["ru", "Отметить все сообщения в этой папке как прочитанные"],
  ] as const) {
    test(`renders long ${locale} labels cleanly in ${theme} theme without shifting neighbours`, async () => {
      document.documentElement.dataset.theme = theme;
      await applyLanguage(locale);
      const screen = await render(ContextMenu, {
        label: "Locale menu",
        entries: [{ kind: "item", id: "mark", label: longLabel }],
        onselect: vi.fn(),
      });
      const { target, sibling, cleanup } = mountTarget((e) => screen.component.open(e));
      try {
        const targetBefore = rect(target);
        const siblingBefore = rect(sibling);
        target.dispatchEvent(
          new MouseEvent("contextmenu", {
            bubbles: true,
            cancelable: true,
            clientX: 40,
            clientY: 40,
            detail: 1,
          }),
        );
        const menu = page.getByRole("menu", { name: "Locale menu" });
        await expect.element(menu).toBeVisible();
        await expect.element(page.getByRole("menuitem", { name: longLabel })).toBeVisible();
        expect(rect(target)).toEqual(targetBefore);
        expect(rect(sibling)).toEqual(siblingBefore);
      } finally {
        cleanup();
      }
    });
  }
}

const quickActions: MenuAction[] = [
  { id: "reload", label: "Refresh", icon: ArrowReloadHorizontalIcon },
  { id: "copy", label: "Copy link", icon: Copy01Icon, disabled: true },
  { id: "remove", label: "Remove", icon: Delete02Icon, danger: true },
];

async function openAt(screen: Awaited<ReturnType<typeof render<typeof ContextMenu>>>) {
  const { target, cleanup } = mountTarget((e) => screen.component.open(e));
  target.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 120,
      clientY: 80,
      detail: 1,
    }),
  );
  const menu = page.getByRole("menu", { name: "Quick menu" });
  await expect.element(menu).toBeVisible();
  await vi.waitFor(() => expect(menu.element().contains(document.activeElement)).toBe(true));
  return { menu, cleanup };
}

test("quick actions are a row of icon buttons named by their label, and choosing one reports its id", async () => {
  const onselect = vi.fn();
  const screen = await render(ContextMenu, {
    label: "Quick menu",
    entries: sampleEntries,
    actions: quickActions,
    onselect,
  });
  const { menu, cleanup } = await openAt(screen);
  try {
    const row = menu.element().querySelector(".ui-menu-actions");
    expect(row).not.toBeNull();
    const buttons = [...row!.querySelectorAll(".ui-menu-action")];
    expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual([
      "Refresh",
      "Copy link",
      "Remove",
    ]);
    for (const button of buttons) {
      expect(button.querySelector("svg"), "icon only").not.toBeNull();
      expect(button.textContent?.trim()).toBe("");
    }
    // The quick actions are not repeated in the list below.
    expect(menu.element().querySelectorAll(".ui-menu-item").length).toBe(sampleEntries.length - 1);

    await page.getByRole("menuitem", { name: "Refresh" }).click();
    expect(onselect).toHaveBeenCalledExactlyOnceWith("reload");
  } finally {
    cleanup();
  }
});

test("arrows walk the quick-action row and ArrowDown reaches the first list item", async () => {
  const screen = await render(ContextMenu, {
    label: "Quick menu",
    entries: sampleEntries,
    actions: quickActions,
    onselect: vi.fn(),
  });
  const { menu, cleanup } = await openAt(screen);
  try {
    const first = page.getByRole("menuitem", { name: "Refresh" });
    first.element().focus();
    expect(document.activeElement).toBe(first.element());

    // The disabled middle action is skipped.
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(page.getByRole("menuitem", { name: "Remove" }).element());
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(first.element());
    await userEvent.keyboard("{ArrowLeft}");
    expect(document.activeElement).toBe(page.getByRole("menuitem", { name: "Remove" }).element());

    // Down from the last action leaves the row for the list.
    await userEvent.keyboard("{ArrowDown}");
    await vi.waitFor(() => {
      const active = document.activeElement;
      expect(active?.closest(".ui-menu-actions")).toBeNull();
      expect(menu.element().contains(active)).toBe(true);
      expect(active?.textContent).toContain("Reply");
    });
  } finally {
    cleanup();
  }
});

test("every list row keeps the icon column, with or without an icon", async () => {
  const screen = await render(ContextMenu, {
    label: "Quick menu",
    entries: [
      { kind: "item", id: "a", label: "With icon", icon: Copy01Icon },
      { kind: "item", id: "b", label: "Without icon" },
      { kind: "submenu", label: "More", entries: [{ kind: "item", id: "c", label: "Inner" }] },
    ],
    onselect: vi.fn(),
  });
  const { menu, cleanup } = await openAt(screen);
  try {
    const rows = [...menu.element().querySelectorAll(".ui-menu-item")];
    expect(rows.length).toBe(3);
    for (const row of rows) {
      const icon = row.querySelector(".ui-menu-icon");
      expect(icon, row.textContent ?? "").not.toBeNull();
      expect((icon as HTMLElement).offsetWidth).toBe(16);
    }
  } finally {
    cleanup();
  }
});

test("the float handler gets the open menu's rectangle, and none once it closes", async () => {
  const seen: MenuRect[][] = [];
  const uninstall = setMenuFloat((rects) => seen.push(rects));
  const screen = await render(ContextMenu, {
    label: "Quick menu",
    entries: sampleEntries,
    actions: quickActions,
    onselect: vi.fn(),
  });
  const { menu, cleanup } = await openAt(screen);
  try {
    await vi.waitFor(() => {
      const last = seen.at(-1);
      expect(last?.length).toBe(1);
      expect(last![0]!.width).toBeGreaterThan(0);
      expect(last![0]!.height).toBeGreaterThan(0);
    });
    await userEvent.keyboard("{Escape}");
    await expect.element(menu).not.toBeInTheDocument();
    expect(seen.at(-1)).toEqual([]);
  } finally {
    uninstall();
    cleanup();
  }
});

test("losing the window's focus closes the menu", async () => {
  const screen = await render(ContextMenu, {
    label: "Quick menu",
    entries: sampleEntries,
    onselect: vi.fn(),
  });
  const { menu, cleanup } = await openAt(screen);
  try {
    window.dispatchEvent(new Event("blur"));
    await expect.element(menu).not.toBeInTheDocument();
  } finally {
    cleanup();
  }
});

function alpha(color: string): number {
  const match = /rgba?\(([^)]+)\)/u.exec(color);
  if (!match) return color === "transparent" ? 0 : 1;
  const parts = match[1]!.split(/[\s,/]+/u).filter(Boolean);
  return parts.length === 4 ? Number(parts[3]) : 1;
}

for (const theme of ["dark", "light"] as const) {
  test(`the menu with a quick-action row stays opaque in ${theme}`, async () => {
    document.documentElement.dataset.theme = theme;
    const screen = await render(ContextMenu, {
      label: "Quick menu",
      entries: sampleEntries,
      actions: quickActions,
      onselect: vi.fn(),
    });
    const { menu, cleanup } = await openAt(screen);
    try {
      const style = getComputedStyle(menu.element());
      expect(alpha(style.backgroundColor)).toBe(1);
      expect(style.backdropFilter).toBe("none");
    } finally {
      cleanup();
    }
  });
}
