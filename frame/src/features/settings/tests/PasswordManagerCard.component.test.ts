import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { WebExtensionView } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import PasswordManagerCard from "../components/PasswordManagerCard.svelte";

const rect = (el: Element) => {
  const r = el.getBoundingClientRect();
  return {
    x: Math.round(r.x),
    y: Math.round(r.y),
    width: Math.round(r.width),
    height: Math.round(r.height),
  };
};

const makeView = (overrides: Partial<WebExtensionView> = {}): WebExtensionView => ({
  profile_id: "00000000000000000000000001",
  install_id: "install-1",
  id: "nngceckbapebfimnlniiiahkandclblb",
  name: "Bitwarden",
  version: "2026.1.0",
  description: "Password manager",
  enabled: true,
  pinned: false,
  icon: null,
  state: "running",
  error: null,
  warnings: [],
  limitations: [],
  access: "all",
  sites: [],
  site_scoped: true,
  has_options: false,
  held_update: null,
  sideloaded: false,
  ...overrides,
});

afterEach(async () => {
  vi.useRealTimers();
  document.documentElement.removeAttribute("data-theme");
  await applyLanguage("en");
});

describe("PasswordManagerCard", () => {
  it("renders logo, name, Remove on left and Use switch on right, and keeps fixed card rect", async () => {
    await page.viewport(1200, 800);
    const onuse = vi.fn();
    const onpin = vi.fn();
    const onremove = vi.fn();

    const screen = await render(PasswordManagerCard, {
      props: {
        view: makeView(),
        name: "Bitwarden",
        canPin: true,
        pinReason: "Up to 3 pinned",
        onuse,
        onpin,
        onremove,
      },
    });

    const card = screen.container.querySelector<HTMLElement>(".pm-card")!;
    const base = rect(card);
    expect(base.width).toBe(168);
    expect(base.height).toBe(184);

    const removeBtn = screen.getByRole("button", { name: m.action_remove() });
    const useSwitch = screen.getByRole("switch", {
      name: m.settings_passwords_use({ name: "Bitwarden" }),
    });
    expect(removeBtn.element().getBoundingClientRect().x).toBeLessThan(
      useSwitch.element().getBoundingClientRect().x,
    );

    // Disabled state greys the logo and keeps the same card rect.
    await screen.rerender({
      view: makeView({ enabled: false }),
      name: "Bitwarden",
      canPin: true,
      pinReason: "Up to 3 pinned",
      onuse,
      onpin,
      onremove,
    });
    const logo = screen.container.querySelector<HTMLElement>(".pm-logo")!;
    expect(logo.dataset.disabled).toBe("true");
    await expect.poll(() => getComputedStyle(logo).opacity).toBe("0.4");
    expect(rect(card)).toEqual(base);

    // Pin disabled at limit shows reason without changing card rect.
    await screen.rerender({
      view: makeView({ enabled: true, pinned: false }),
      name: "Bitwarden",
      canPin: false,
      pinReason: "Limit 3 reached",
      onuse,
      onpin,
      onremove,
    });
    const pinBtn = screen.getByRole("button", {
      name: m.settings_passwords_pin_label({ name: "Bitwarden" }),
    });
    await expect.element(pinBtn).toBeDisabled();
    await expect.element(screen.getByText("Limit 3 reached")).toBeVisible();
    expect(rect(card)).toEqual(base);
  });

  it("arms Remove on first click, calls onremove on second click, and disarms after 3 seconds", async () => {
    await page.viewport(1200, 800);
    vi.useFakeTimers();
    const onremove = vi.fn();

    const screen = await render(PasswordManagerCard, {
      props: {
        view: makeView(),
        name: "Bitwarden",
        canPin: true,
        pinReason: "",
        onuse: vi.fn(),
        onpin: vi.fn(),
        onremove,
      },
    });
    const card = screen.container.querySelector<HTMLElement>(".pm-card")!;
    const base = rect(card);

    const removeBtn = screen.getByRole("button", { name: m.action_remove() });
    await removeBtn.click();
    expect(onremove).not.toHaveBeenCalled();
    await expect
      .element(
        screen.getByRole("button", {
          name: m.webext_store_remove_again({ name: "Bitwarden" }),
        }),
      )
      .toBeVisible();
    expect(rect(card)).toEqual(base);

    // Disarms after 3 seconds.
    vi.advanceTimersByTime(3100);
    await expect.element(screen.getByRole("button", { name: m.action_remove() })).toBeVisible();

    // Two clicks in a row calls onremove once.
    await screen.getByRole("button", { name: m.action_remove() }).click();
    await screen
      .getByRole("button", { name: m.webext_store_remove_again({ name: "Bitwarden" }) })
      .click();
    expect(onremove).toHaveBeenCalledTimes(1);
    expect(rect(card)).toEqual(base);
  });

  it("handles long German and Russian names, dark/light themes, and keyboard Tab order", async () => {
    await page.viewport(1200, 800);

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);
        const longName =
          locale === "de"
            ? "Passwortmanager Erweiterung Sehr Langer Name"
            : "Менеджер паролей Очень Длинное Название";
        const screen = await render(PasswordManagerCard, {
          props: {
            view: makeView({ name: longName }),
            name: longName,
            canPin: true,
            pinReason: "",
            onuse: vi.fn(),
            onpin: vi.fn(),
            onremove: vi.fn(),
          },
        });
        const card = screen.container.querySelector<HTMLElement>(".pm-card")!;
        expect(rect(card).width).toBe(168);
        expect(rect(card).height).toBe(184);
        const nameEl = screen.container.querySelector<HTMLElement>(".pm-name")!;
        expect(nameEl.getBoundingClientRect().right).toBeLessThanOrEqual(
          card.getBoundingClientRect().right,
        );
        await screen.unmount();
      }
    }

    // Keyboard Tab order: pin -> remove -> switch.
    await applyLanguage("en");
    document.documentElement.dataset.theme = "dark";
    const onuse = vi.fn();
    const onpin = vi.fn();
    const screen = await render(PasswordManagerCard, {
      props: {
        view: makeView(),
        name: "Bitwarden",
        canPin: true,
        pinReason: "",
        onuse,
        onpin,
        onremove: vi.fn(),
      },
    });
    const pinBtn = screen.getByRole("button", {
      name: m.settings_passwords_pin_label({ name: "Bitwarden" }),
    });
    const removeBtn = screen.getByRole("button", { name: m.action_remove() });
    const useSwitch = screen.getByRole("switch", {
      name: m.settings_passwords_use({ name: "Bitwarden" }),
    });

    await userEvent.tab();
    await expect.element(pinBtn).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(onpin).toHaveBeenCalledWith(true);

    await userEvent.tab();
    await expect.element(removeBtn).toHaveFocus();

    await userEvent.tab();
    await expect.element(useSwitch).toHaveFocus();
    await userEvent.keyboard(" ");
    expect(onuse).toHaveBeenCalledWith(false);
  });
});
