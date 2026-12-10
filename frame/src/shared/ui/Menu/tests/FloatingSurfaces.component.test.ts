import { afterEach, expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { hideTooltip, tooltip } from "$shared/ui/Tooltip";
import Host from "./FloatingSurfacesHost.svelte";

/**
 * DEC-065: every floating surface that carries text or controls is opaque in
 * light and dark: a solid background (alpha 1) and no backdrop blur. This is
 * the inventory; a new floating surface belongs in it.
 */

afterEach(() => {
  delete document.documentElement.dataset.theme;
  hideTooltip();
});

function alpha(color: string): number {
  const match = /rgba?\(([^)]+)\)/u.exec(color);
  if (!match) return color === "transparent" ? 0 : 1;
  const parts = match[1]!.split(/[\s,/]+/u).filter(Boolean);
  return parts.length === 4 ? Number(parts[3]) : 1;
}

function solid(element: Element | null, name: string) {
  expect(element, name).not.toBeNull();
  const style = getComputedStyle(element!);
  expect(alpha(style.backgroundColor), `${name} background ${style.backgroundColor}`).toBe(1);
  expect(style.backdropFilter, `${name} backdrop`).toBe("none");
}

for (const look of ["dark", "light"] as const) {
  test(`menus, dropdowns, panels, overlays, floating toolbars and tooltips are opaque in ${look}`, async () => {
    document.documentElement.dataset.theme = look;
    const screen = await render(Host);
    try {
      const open = () =>
        document.querySelector('.ui-menu[data-state="open"], .ui-menu[data-open="true"]');
      for (const label of ["Actions", "Choice", "Utilities"]) {
        await page.getByRole("button", { name: label, exact: true }).click();
        await expect.poll(open).not.toBeNull();
        solid(open(), `${label} (${look})`);
        await userEvent.keyboard("{Escape}");
      }
      solid(document.querySelector(".ui-surface[data-elevation='overlay']"), `overlay (${look})`);
      solid(document.querySelector(".ui-cluster[data-floating='true']"), `cluster (${look})`);

      const anchor = document.createElement("button");
      anchor.textContent = "Hover me";
      document.body.append(anchor);
      const handle = tooltip(anchor, { label: "A tooltip" });
      anchor.dispatchEvent(new PointerEvent("pointerenter", { bubbles: true }));
      anchor.dispatchEvent(new MouseEvent("mouseenter", { bubbles: true }));
      anchor.focus();
      const tip = () => document.querySelector<HTMLElement>("[role=tooltip]:not([hidden])");
      await expect.poll(tip, { timeout: 2000 }).not.toBeNull();
      solid(tip(), `tooltip (${look})`);
      handle?.destroy?.();
      anchor.remove();
    } finally {
      await screen.unmount();
    }
  });
}
