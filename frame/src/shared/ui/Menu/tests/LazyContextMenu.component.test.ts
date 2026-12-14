import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { MenuEntry } from "../index";
import LazyContextMenu from "../LazyContextMenu.svelte";

const entries: MenuEntry[] = [
  { kind: "item", id: "reply", label: "Reply" },
  { kind: "item", id: "delete", label: "Delete", danger: true },
];

test("renders nothing until the first open, then loads the menu and opens at the pointer", async () => {
  const onselect = vi.fn();
  const screen = await render(LazyContextMenu, { label: "Lazy actions", entries, onselect });
  expect(document.querySelector('[role="menu"]')).toBeNull();

  const target = document.createElement("button");
  target.textContent = "Row";
  document.body.append(target);
  try {
    target.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      screen.component.open(event);
    });
    target.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 140,
        clientY: 90,
        detail: 1,
      }),
    );

    const menu = page.getByRole("menu", { name: "Lazy actions" });
    await expect.element(menu).toBeVisible();
    await page.getByRole("menuitem", { name: "Reply" }).click();
    expect(onselect).toHaveBeenCalledExactlyOnceWith("reply");
    await expect.element(menu).not.toBeInTheDocument();

    // Once loaded, a second open is immediate.
    screen.component.open({ x: 40, y: 40 });
    await expect.element(page.getByRole("menu", { name: "Lazy actions" })).toBeVisible();
  } finally {
    target.remove();
  }
});
