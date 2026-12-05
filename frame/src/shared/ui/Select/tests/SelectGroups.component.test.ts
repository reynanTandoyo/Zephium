import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import Select from "../Select.svelte";

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

function rect(el: Element): Box {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

function expectSameRect(a: Box, b: Box): void {
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.width - b.width)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(0.5);
}

const groupedOptions = [
  { value: "w-1", label: "Default", group: "alice@work.example" },
  { value: "w-2", label: "Team", group: "alice@work.example" },
  { value: "p-1", label: "Default", group: "alice@home.example" },
];

const flatOptions = [
  { value: "a", label: "Alpha" },
  { value: "b", label: "Beta" },
];

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Select group headings", () => {
  it("renders one heading per group, ignores heading clicks, skips headings with arrows, and leaves ungrouped DOM unchanged", async () => {
    const onchange = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    const { unmount } = await render(Select, {
      target: host,
      props: {
        label: "Calendar",
        value: "w-1",
        options: groupedOptions,
        onchange,
      },
    });

    const trigger = host.querySelector<HTMLButtonElement>("button.ui-select")!;
    expect(trigger.textContent?.trim()).toBe("Default");

    await userEvent.click(trigger);

    const headings = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-heading"));
    expect(headings.map((h) => h.textContent?.trim())).toEqual([
      "alice@work.example",
      "alice@home.example",
    ]);
    expect(headings.every((h) => h.getAttribute("role") === "presentation")).toBe(true);

    // Clicking a heading does nothing and keeps the menu open.
    await userEvent.click(headings[1]!);
    expect(onchange).not.toHaveBeenCalled();
    expect(document.querySelector(".ui-select-menu")).not.toBeNull();

    // Close with Escape.
    await userEvent.keyboard("{Escape}");
    await expect.poll(() => trigger.getAttribute("aria-expanded")).toBe("false");

    await unmount();
    host.remove();

    // Without groups, no headings are rendered.
    const flatHost = document.createElement("div");
    document.body.append(flatHost);
    const flat = await render(Select, {
      target: flatHost,
      props: {
        label: "Plain",
        value: "a",
        options: flatOptions,
      },
    });
    const flatTrigger = flatHost.querySelector<HTMLButtonElement>("button.ui-select")!;
    await userEvent.click(flatTrigger);
    expect(document.querySelectorAll(".ui-menu-heading").length).toBe(0);
    await userEvent.keyboard("{Escape}");
    await flat.unmount();
    flatHost.remove();
  });

  it("keeps stable frame, keyboard navigation, dark/light themes, and long German/Russian labels", async () => {
    const longOptions = [
      {
        value: "de-1",
        label: "Geschäftlicher Hauptkalender für Projektplanung und Besprechungen",
        group: "geschaeftlich.lang@unternehmen.example",
      },
      {
        value: "ru-1",
        label: "Основной рабочий календарь для планирования встреч и задач",
        group: "rabochiy.kalendar@organizatsiya.example",
      },
    ];

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);

        const host = document.createElement("div");
        host.style.position = "fixed";
        host.style.top = "40px";
        host.style.left = "40px";
        host.style.width = "240px";
        const sibling = document.createElement("div");
        sibling.style.position = "fixed";
        sibling.style.top = "120px";
        sibling.style.left = "40px";
        sibling.textContent = "Neighbour";
        sibling.style.height = "24px";
        document.body.append(host, sibling);

        const onchange = vi.fn();
        const { unmount } = await render(Select, {
          target: host,
          props: {
            label: locale === "de" ? "Kalender" : "Календарь",
            value: "de-1",
            options: longOptions,
            onchange,
          },
        });

        const trigger = host.querySelector<HTMLButtonElement>("button.ui-select")!;
        const valueEl = trigger.querySelector<HTMLElement>(".value")!;

        const hostBefore = rect(host);
        const siblingBefore = rect(sibling);

        // Trigger text clips cleanly inside its box without overflowing the container.
        expect(rect(trigger).width).toBeLessThanOrEqual(rect(host).width + 0.5);
        expect(getComputedStyle(valueEl).textOverflow).toBe("ellipsis");

        // Keyboard-only open, close with Escape (focus returns), reopen, navigate past heading, select.
        trigger.focus();
        expect(document.activeElement).toBe(trigger);
        await userEvent.keyboard("{Enter}");

        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await userEvent.keyboard("{Escape}");
        await expect.poll(() => document.activeElement).toBe(trigger);

        await userEvent.keyboard("{Enter}");
        await userEvent.keyboard("{ArrowDown}{Enter}");
        expect(onchange).toHaveBeenCalledWith("ru-1");
        await expect.poll(() => document.activeElement).toBe(trigger);

        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await unmount();
        host.remove();
        sibling.remove();
      }
    }
  });
});
