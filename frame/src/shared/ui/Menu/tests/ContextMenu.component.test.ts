import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { ContextMenu, contextMenuTrigger, type MenuEntry } from "../index";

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
