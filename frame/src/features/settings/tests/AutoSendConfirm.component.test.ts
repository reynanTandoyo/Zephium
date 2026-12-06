import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import AutoSendConfirm from "../components/AutoSendConfirm.svelte";

const savedTheme = document.documentElement.dataset.theme;
const placed: Element[] = [];

afterEach(async () => {
  for (const element of placed.splice(0)) element.remove();
  await applyLanguage("en");
  if (savedTheme === undefined) delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = savedTheme;
});

const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

const button = (name: string) => page.getByRole("button", { name, exact: true });

/** The box, its two steps (each with its own buttons), the checkbox and Turn on. */
function parts(container: HTMLElement) {
  const box = container.querySelector("section") as HTMLElement;
  const steps = [...box.querySelectorAll<HTMLElement>(".step")];
  const checkbox = box.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  const [cancelFirst, continueButton] = [
    ...steps[0]!.querySelectorAll<HTMLButtonElement>("button"),
  ] as [HTMLButtonElement, HTMLButtonElement];
  const [cancelSecond, turnOn] = [...steps[1]!.querySelectorAll<HTMLButtonElement>("button")] as [
    HTMLButtonElement,
    HTMLButtonElement,
  ];
  return { box, steps, checkbox, cancelFirst, continueButton, cancelSecond, turnOn };
}

/** Whether the element is drawn; the inactive step is hidden but keeps its space. */
const shown = (element: Element) => getComputedStyle(element).visibility !== "hidden";

/** Two fixed neighbours, above and below the box, in the same column. */
function beside(container: HTMLElement) {
  const above = document.createElement("div");
  const below = document.createElement("div");
  for (const [element, text] of [
    [above, "above"],
    [below, "below"],
  ] as const) {
    element.textContent = text;
    element.style.cssText = "block-size: 40px; inline-size: 360px;";
    placed.push(element);
  }
  container.style.inlineSize = "360px";
  container.before(above);
  container.after(below);
  return { above, below };
}

/** Text that fits its box, or ends in an ellipsis inside it. */
function fitsOrEllipsis(element: HTMLElement) {
  const fits = element.scrollWidth <= element.clientWidth + 1;
  const ellipsis = getComputedStyle(element).textOverflow === "ellipsis";
  expect(fits || ellipsis, element.textContent ?? "").toBe(true);
}

describe("AutoSendConfirm", () => {
  it("step one shows the warning, Cancel and Continue, and no checkbox or Turn on", async () => {
    const screen = await render(AutoSendConfirm, {
      props: { onconfirm: vi.fn(), oncancel: vi.fn() },
    });
    const { steps, checkbox, turnOn } = parts(screen.container);
    await expect
      .element(
        page.getByText("Ask Zephium would send messages from your accounts", { exact: false }),
      )
      .toBeVisible();
    await expect.element(button("Continue")).toBeVisible();
    await expect.element(button("Cancel")).toBeVisible();
    expect(shown(steps[0]!)).toBe(true);
    expect(shown(steps[1]!)).toBe(false);
    expect(shown(checkbox)).toBe(false);
    expect(shown(turnOn)).toBe(false);
  });

  it("Continue opens step two in the same box, and Turn on waits for the ticked box", async () => {
    const onconfirm = vi.fn();
    const screen = await render(AutoSendConfirm, {
      props: { onconfirm, oncancel: vi.fn() },
    });
    const { checkbox, turnOn } = parts(screen.container);
    await button("Continue").click();
    await expect.element(page.getByRole("checkbox")).toBeVisible();
    expect(shown(checkbox)).toBe(true);
    expect(turnOn.disabled).toBe(true);
    expect(shown(turnOn)).toBe(true);
    // The step change itself confirms nothing.
    expect(onconfirm).not.toHaveBeenCalled();

    await page.getByText("I understand that email may be sent without my approval.").click();
    expect(checkbox.checked).toBe(true);
    await expect.element(button("Turn on")).toBeEnabled();
    await button("Turn on").click();
    expect(onconfirm).toHaveBeenCalledTimes(1);
  });

  it("Continue and Enter on Cancel never confirm", async () => {
    const onconfirm = vi.fn();
    const oncancel = vi.fn();
    const screen = await render(AutoSendConfirm, { props: { onconfirm, oncancel } });
    await button("Continue").click();
    expect(onconfirm).not.toHaveBeenCalled();
    expect(oncancel).not.toHaveBeenCalled();

    // A fresh card focuses its Cancel first; Enter on it cancels and confirms nothing.
    const fresh = vi.fn();
    const freshConfirm = vi.fn();
    const second = await render(AutoSendConfirm, {
      props: { onconfirm: freshConfirm, oncancel: fresh },
    });
    const { cancelFirst } = parts(second.container);
    expect(document.activeElement).toBe(cancelFirst);
    await userEvent.keyboard("{Enter}");
    expect(fresh).toHaveBeenCalledTimes(1);
    expect(freshConfirm).not.toHaveBeenCalled();
    expect(screen.container.isConnected).toBe(true);
  });

  it("Cancel and Escape cancel at both steps, and neither confirms", async () => {
    const onconfirm = vi.fn();
    const oncancel = vi.fn();
    const screen = await render(AutoSendConfirm, { props: { onconfirm, oncancel } });
    const { cancelSecond, checkbox } = parts(screen.container);
    // Step one: Escape from the focused Cancel.
    await userEvent.keyboard("{Escape}");
    expect(oncancel).toHaveBeenCalledTimes(1);

    // Step two: its Cancel, then Escape from the checkbox.
    await button("Continue").click();
    cancelSecond.click();
    expect(oncancel).toHaveBeenCalledTimes(2);
    checkbox.focus();
    expect(document.activeElement, "checkbox takes focus at step two").toBe(checkbox);
    await userEvent.keyboard("{Escape}");
    expect(oncancel).toHaveBeenCalledTimes(3);
    expect(onconfirm).not.toHaveBeenCalled();
  });

  it("the box keeps its size and its neighbours do not move", async () => {
    const screen = await render(AutoSendConfirm, {
      props: { onconfirm: vi.fn(), oncancel: vi.fn() },
    });
    const { above, below } = beside(screen.container);
    const { box, steps } = parts(screen.container);
    const measure = () => ({ above: rect(above), box: rect(box), below: rect(below) });
    const before = measure();

    await button("Continue").click();
    await frame();
    expect(measure()).toEqual(before);

    await page.getByText("I understand that email may be sent without my approval.").click();
    await frame();
    expect(measure()).toEqual(before);

    // The reserved taller step keeps the box whichever step is shown.
    expect(rect(steps[0]!).height).toBeLessThanOrEqual(rect(box).height);
    expect(rect(steps[1]!).height).toBeLessThanOrEqual(rect(box).height);
  });

  for (const locale of ["de", "ru"] as const) {
    it(`${locale}: both steps fit the box and the box stays in its container`, async () => {
      await applyLanguage(locale);
      const screen = await render(AutoSendConfirm, {
        props: { onconfirm: vi.fn(), oncancel: vi.fn() },
      });
      screen.container.style.inlineSize = "300px";
      const first = parts(screen.container);
      const container = rect(screen.container);
      expect(rect(first.box).width).toBeLessThanOrEqual(300);
      expect(rect(first.box).x + rect(first.box).width).toBeLessThanOrEqual(container.x + 301);
      for (const element of first.box.querySelectorAll<HTMLElement>("h4, button")) {
        fitsOrEllipsis(element);
      }

      first.continueButton.click();
      await frame();
      const second = parts(screen.container);
      expect(rect(second.box).width).toBeLessThanOrEqual(300);
      for (const element of second.box.querySelectorAll<HTMLElement>(
        "h4, button, .understand span",
      )) {
        fitsOrEllipsis(element);
      }
    });
  }

  it("the box paints in the dark theme and in the light theme", async () => {
    document.documentElement.dataset.theme = "dark";
    const screen = await render(AutoSendConfirm, {
      props: { onconfirm: vi.fn(), oncancel: vi.fn() },
    });
    const { box } = parts(screen.container);
    await frame();
    const dark = {
      text: getComputedStyle(box).color,
      surface: getComputedStyle(box).backgroundColor,
    };
    document.documentElement.dataset.theme = "light";
    await frame();
    const light = {
      text: getComputedStyle(box).color,
      surface: getComputedStyle(box).backgroundColor,
    };
    expect(dark.text).not.toBe("rgba(0, 0, 0, 0)");
    expect(light.text).not.toBe(dark.text);
    expect(light.surface).not.toBe(dark.surface);
  });

  it("the keyboard works the steps: Tab order, Space, arrows, Escape, and focus stays inside", async () => {
    const onconfirm = vi.fn();
    const oncancel = vi.fn();
    const screen = await render(AutoSendConfirm, { props: { onconfirm, oncancel } });
    const { box, cancelFirst, continueButton } = parts(screen.container);

    // The first focus is Cancel and it shows its focus ring; Tab reaches Continue.
    expect(document.activeElement).toBe(cancelFirst);
    await userEvent.tab();
    expect(document.activeElement).toBe(continueButton);
    // Keyboard focus shows its ring.
    expect(continueButton.matches(":focus-visible")).toBe(true);
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(cancelFirst);

    // Arrows do nothing here.
    await userEvent.keyboard("{ArrowRight}{ArrowDown}");
    expect(oncancel).not.toHaveBeenCalled();
    expect(onconfirm).not.toHaveBeenCalled();

    // Space on Continue opens step two and focuses its Cancel, never Turn on.
    await userEvent.tab();
    await userEvent.keyboard(" ");
    await frame();
    const { cancelSecond, checkbox, turnOn } = parts(screen.container);
    expect(document.activeElement).toBe(cancelSecond);
    expect(box.contains(document.activeElement)).toBe(true);
    expect(onconfirm).not.toHaveBeenCalled();

    // Shift+Tab reaches the checkbox; Space ticks it.
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(checkbox);
    await userEvent.keyboard(" ");
    expect(checkbox.checked).toBe(true);

    // Tab goes Cancel, then the now enabled Turn on; Enter confirms once.
    await userEvent.tab();
    await userEvent.tab();
    expect(document.activeElement).toBe(turnOn);
    expect(box.contains(document.activeElement)).toBe(true);
    await userEvent.keyboard("{Enter}");
    expect(onconfirm).toHaveBeenCalledTimes(1);
    expect(oncancel).not.toHaveBeenCalled();
  });
});
