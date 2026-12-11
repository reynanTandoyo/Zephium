import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { MenuEntry } from "../Menu.svelte";
import Host from "./MenuMaterialHost.svelte";

/**
 * Fork (T-764): a heading names the rows after it as a group, and a separator
 * is a separator. bits-ui gives its separator role="group", which a screen
 * reader announced as unnamed groups ("bits-c200") in the composer's lock
 * menu.
 */
const lock: MenuEntry[] = [
  { kind: "item", id: "none", label: "No protection", radio: true, checked: false },
  { kind: "separator" },
  { kind: "heading", label: "OpenPGP" },
  { kind: "item", id: "openpgp-sign", label: "Sign", radio: true, checked: false },
  { kind: "item", id: "openpgp-encrypt", label: "Encrypt", radio: true, checked: true },
  { kind: "separator" },
  { kind: "heading", label: "S/MIME" },
  { kind: "item", id: "smime-sign", label: "Sign", radio: true, checked: false },
  { kind: "item", id: "smime-encrypt", label: "Encrypt", radio: true, checked: false },
];

test("headings name their rows as groups and separators are separators", async () => {
  const screen = await render(Host, { entries: lock });
  try {
    await page.getByRole("button", { name: "Actions", exact: true }).click();
    const openpgp = page.getByRole("group", { name: "OpenPGP", exact: true });
    const smime = page.getByRole("group", { name: "S/MIME", exact: true });
    await expect.element(openpgp).toBeVisible();
    await expect.element(smime).toBeVisible();
    // Each group holds its own two choices, and the checked one stays checked.
    expect(openpgp.getByRole("menuitemradio").elements()).toHaveLength(2);
    expect(smime.getByRole("menuitemradio").elements()).toHaveLength(2);
    await expect
      .element(openpgp.getByRole("menuitemradio", { name: "Encrypt" }))
      .toHaveAttribute("aria-checked", "true");
    // The row before any heading stays outside every group.
    const none = page.getByRole("menuitemradio", { name: "No protection" }).element();
    expect(none.closest("[role=group][aria-labelledby]")).toBeNull();
    // No unnamed group is left: separators are separators.
    const menu = document.querySelector<HTMLElement>('.ui-menu[data-state="open"]')!;
    expect(menu.querySelectorAll(".ui-menu-separator[role=separator]")).toHaveLength(2);
    const groups = Array.from(menu.querySelectorAll<HTMLElement>("[role=group]"));
    expect(groups).toHaveLength(2);
    for (const group of groups) {
      const named = group.getAttribute("aria-labelledby");
      expect(named, group.outerHTML.slice(0, 120)).toBeTruthy();
      expect(document.getElementById(named!)?.textContent?.trim()).toBeTruthy();
    }
    // Arrow keys still walk every row across the groups.
    await userEvent.keyboard("{Home}");
    for (let step = 0; step < 3; step += 1) await userEvent.keyboard("{ArrowDown}");
    await expect
      .element(smime.getByRole("menuitemradio", { name: "Sign" }))
      .toHaveAttribute("data-highlighted");
    await userEvent.keyboard("{Escape}");
  } finally {
    await screen.unmount();
  }
});
