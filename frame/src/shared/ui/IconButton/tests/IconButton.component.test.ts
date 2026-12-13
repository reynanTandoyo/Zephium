import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { ArrowLeft02Icon } from "@hugeicons/core-free-icons";
import { hideTooltip } from "../../Tooltip";
import IconButton from "../IconButton.svelte";

afterEach(() => {
  vi.useRealTimers();
  hideTooltip();
});

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

const props = (extra: object) => ({ icon: ArrowLeft02Icon, label: "Back", ...extra });

test("a right click opens the menu from the button and does not click it", async () => {
  const onclick = vi.fn();
  const onmenu = vi.fn();
  const screen = await render(IconButton, props({ onclick, onmenu }));

  await screen.getByRole("button", { name: "Back" }).click({ button: "right" });

  expect(onmenu).toHaveBeenCalledTimes(1);
  expect(onmenu.mock.calls[0]![0]).toBeInstanceOf(DOMRect);
  expect(onclick).not.toHaveBeenCalled();
});

test("a press held in place opens the menu and the release is not a click", async () => {
  const onclick = vi.fn();
  const onmenu = vi.fn();
  const screen = await render(IconButton, props({ onclick, onmenu }));
  const button = screen.getByRole("button", { name: "Back" }).element() as HTMLButtonElement;
  const box = button.getBoundingClientRect();
  const at = { clientX: box.left + 4, clientY: box.top + 4, bubbles: true, button: 0 };

  button.dispatchEvent(new PointerEvent("pointerdown", at));
  await vi.waitFor(() => expect(onmenu).toHaveBeenCalledTimes(1));
  button.dispatchEvent(new PointerEvent("pointerup", at));
  button.click();
  expect(onclick).not.toHaveBeenCalled();

  // The next press says the last is over: a plain click clicks again.
  button.dispatchEvent(new PointerEvent("pointerdown", at));
  button.dispatchEvent(new PointerEvent("pointerup", at));
  button.click();
  expect(onclick).toHaveBeenCalledTimes(1);
  expect(onmenu).toHaveBeenCalledTimes(1);
});

test("a quick click clicks, and a press that drifts away opens nothing", async () => {
  const onclick = vi.fn();
  const onmenu = vi.fn();
  const screen = await render(IconButton, props({ onclick, onmenu }));
  const target = screen.getByRole("button", { name: "Back" });

  await target.click();
  expect(onclick).toHaveBeenCalledTimes(1);

  const button = target.element() as HTMLButtonElement;
  const box = button.getBoundingClientRect();
  button.dispatchEvent(
    new PointerEvent("pointerdown", {
      clientX: box.left,
      clientY: box.top,
      bubbles: true,
      button: 0,
    }),
  );
  button.dispatchEvent(
    new PointerEvent("pointermove", { clientX: box.left + 30, clientY: box.top, bubbles: true }),
  );
  await new Promise((done) => setTimeout(done, 700));
  expect(onmenu).not.toHaveBeenCalled();
});

test("without a menu the button is only a button", async () => {
  const onclick = vi.fn();
  const screen = await render(IconButton, props({ onclick }));
  const target = screen.getByRole("button", { name: "Back" });

  await target.click({ button: "right" });
  await userEvent.keyboard("{Escape}");
  await target.click();

  expect(onclick).toHaveBeenCalledTimes(1);
});

test("uses the shared tooltip on hover and keyboard focus, with no native title attribute", async () => {
  const screen = await render(IconButton, props({ keys: "Alt+Left" }));
  const target = screen.getByRole("button", { name: "Back" });
  const button = target.element() as HTMLButtonElement;
  expect(button.getAttribute("title")).toBeNull();
  expect(button.getAttribute("aria-label")).toBe("Back");

  // Hover shows tooltip after 400ms.
  vi.useFakeTimers();
  button.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  vi.advanceTimersByTime(450);
  const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
  expect(tip.hidden).toBe(false);
  expect(tip.textContent).toContain("Back");
  expect(tip.querySelector("kbd")?.textContent).toBe("Alt+Left");
  button.dispatchEvent(new PointerEvent("pointerleave", { pointerType: "mouse" }));
  expect(tip.hidden).toBe(true);
  vi.useRealTimers();

  // Keyboard focus-visible shows tooltip.
  await userEvent.tab();
  expect(document.activeElement).toBe(button);
  await vi.waitFor(
    () => {
      const visibleTip = document.querySelector('[role="tooltip"]') as HTMLElement | null;
      expect(visibleTip?.hidden).toBe(false);
      expect(visibleTip?.textContent).toContain("Back");
    },
    { timeout: 1000 },
  );
  await userEvent.keyboard("{Escape}");
  expect((document.querySelector('[role="tooltip"]') as HTMLElement).hidden).toBe(true);
});

test("shows the tooltip on a disabled button without changing the button rect", async () => {
  const enabledScreen = await render(IconButton, props({ disabled: false }));
  const enabledBtn = enabledScreen.getByRole("button", { name: "Back" }).element();
  const enabledRect = rect(enabledBtn);
  enabledScreen.unmount();

  const disabledScreen = await render(IconButton, props({ disabled: true, keys: "B" }));
  const disabledBtn = disabledScreen.getByRole("button", { name: "Back" }).element();
  const disabledRect = rect(disabledBtn);
  expect(disabledRect.width).toBe(enabledRect.width);
  expect(disabledRect.height).toBe(enabledRect.height);

  const wrapper = disabledBtn.parentElement!;
  expect(rect(wrapper).width).toBe(disabledRect.width);
  expect(rect(wrapper).height).toBe(disabledRect.height);

  vi.useFakeTimers();
  wrapper.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  vi.advanceTimersByTime(450);
  const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
  expect(tip.hidden).toBe(false);
  expect(tip.textContent).toContain("Back");
  expect(tip.querySelector("kbd")?.textContent).toBe("B");
});

test("tip={false} keeps the accessible name but never shows a tooltip", async () => {
  const screen = await render(IconButton, props({ keys: "Alt+Left", tip: false }));
  const button = screen.getByRole("button", { name: "Back" }).element() as HTMLButtonElement;
  expect(button.getAttribute("aria-label")).toBe("Back");
  expect(button.getAttribute("title")).toBeNull();

  // Hover: no tooltip after the 400ms delay has passed.
  vi.useFakeTimers();
  button.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  vi.advanceTimersByTime(450);
  const hovered = document.querySelector('[role="tooltip"]') as HTMLElement | null;
  expect(hovered?.hidden).not.toBe(false);
  vi.useRealTimers();

  // Keyboard focus: still no tooltip.
  await userEvent.tab();
  expect(document.activeElement).toBe(button);
  await new Promise((done) => setTimeout(done, 600));
  const focused = document.querySelector('[role="tooltip"]') as HTMLElement | null;
  expect(focused?.hidden).not.toBe(false);
});

test("tip={false} on a disabled button drops the tooltip wrapper and keeps the name", async () => {
  const screen = await render(IconButton, props({ disabled: true, keys: "B", tip: false }));
  const button = screen.getByRole("button", { name: "Back" }).element() as HTMLButtonElement;
  expect(button.disabled).toBe(true);
  expect(button.closest(".icon-button-tip")).toBeNull();
});
