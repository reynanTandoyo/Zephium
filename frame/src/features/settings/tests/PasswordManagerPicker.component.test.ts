import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import PasswordManagerPicker from "../components/PasswordManagerPicker.svelte";

const rect = (el: Element) => {
  const r = el.getBoundingClientRect();
  return {
    x: Math.round(r.x),
    y: Math.round(r.y),
    width: Math.round(r.width),
    height: Math.round(r.height),
  };
};

const OFFERED = [
  { id: "aeblfdkhhhdcdjpifhhbdiojplfjncoa", name: "1Password" },
  { id: "fihnjjcciajhdojfnbdddfaoknhalnja", name: "NordPass" },
  { id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden" },
];

afterEach(async () => {
  document.documentElement.removeAttribute("data-theme");
  await applyLanguage("en");
});

describe("PasswordManagerPicker", () => {
  it("lists offered managers including 1Password and NordPass and reports the pick", async () => {
    await page.viewport(1200, 800);
    const onpick = vi.fn();
    const screen = await render(PasswordManagerPicker, {
      props: { offered: OFFERED, onpick },
    });

    const trigger = screen.getByRole("button", { name: m.settings_passwords_add() });
    const before = rect(trigger.element());
    expect(before.width).toBe(168);
    expect(before.height).toBe(184);

    await trigger.click();
    await expect.element(page.getByRole("menuitem", { name: "1Password" })).toBeVisible();
    await expect.element(page.getByRole("menuitem", { name: "NordPass" })).toBeVisible();
    expect(rect(trigger.element())).toEqual(before);

    await page.getByRole("menuitem", { name: "NordPass" }).click();
    expect(onpick).toHaveBeenCalledWith("fihnjjcciajhdojfnbdddfaoknhalnja");
    expect(rect(trigger.element())).toEqual(before);
  });

  it("disables the trigger when offered is empty", async () => {
    await page.viewport(1200, 800);
    const screen = await render(PasswordManagerPicker, {
      props: { offered: [], onpick: vi.fn() },
    });
    const trigger = screen.getByRole("button", { name: m.settings_passwords_add() });
    await expect.element(trigger).toBeDisabled();
  });

  it("operates with keyboard, returns focus on Escape, and stays stable across locales and themes", async () => {
    await page.viewport(1200, 800);
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);
        const onpick = vi.fn();
        const screen = await render(PasswordManagerPicker, {
          props: { offered: OFFERED, onpick },
        });
        const trigger = screen.getByRole("button", { name: m.settings_passwords_add() });
        const before = rect(trigger.element());

        await userEvent.tab();
        await expect.element(trigger).toHaveFocus();
        await userEvent.keyboard("{Enter}");
        await expect.element(page.getByRole("menuitem", { name: "1Password" })).toBeVisible();
        await userEvent.keyboard("{Escape}");
        await expect
          .element(page.getByRole("menuitem", { name: "1Password" }))
          .not.toBeInTheDocument();
        await expect.element(trigger).toHaveFocus();
        expect(rect(trigger.element())).toEqual(before);
        await screen.unmount();
      }
    }
  });
});
