import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { preferences } from "$domain/preferences";
import PerformancePage from "../components/sections/PerformancePage.svelte";

vi.mock("$domain/preferences", () => ({
  preferences: {
    value: (key: string) =>
      ({
        "performance.sleep": "true",
        "performance.after": "15",
        "performance.memory": "balanced",
        "performance.exceptions": "kept.example",
      })[key],
    saving: () => false,
    saveFailed: () => false,
    set: vi.fn().mockResolvedValue(undefined),
  },
}));

test("performance controls dispatch durable settings and normalize awake sites", async () => {
  const screen = await render(PerformancePage);
  await screen.getByRole("switch", { name: "Put inactive tabs to sleep" }).click();
  expect(preferences.set).toHaveBeenCalledWith("performance.sleep", "false");
  await screen.getByLabelText("URL").fill("https://www.Example.com/a");
  await screen.getByRole("button", { name: "Add", exact: true }).click();
  expect(preferences.set).toHaveBeenCalledWith(
    "performance.exceptions",
    "kept.example\nexample.com",
  );
  await screen.getByRole("button", { name: "Remove kept.example" }).click();
  expect(preferences.set).toHaveBeenCalledWith("performance.exceptions", "");
  expect(screen.container.textContent).not.toContain("Preview");
});

const box = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};
const center = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x: x + width / 2, y: y + height / 2 };
};
const near = (a: number, b: number) => Math.abs(a - b) < 1;

test.each(["Sleep inactive tabs after", "Resource preference"])(
  "the %s menu opens under its button and never covers it",
  async (name) => {
    const screen = await render(PerformancePage);
    const button = screen.getByRole("button", { name });
    const trigger = button.element() as HTMLElement;
    const triggerBox = box(trigger);
    const triggerCenter = center(trigger);
    const url = box(screen.getByLabelText("URL").element());
    await button.click();
    // The list is positioned after it mounts, so wait for it to settle below the trigger.
    const menu = () => document.querySelector<HTMLElement>(".ui-select-menu");
    await expect
      .poll(() => (menu() ? box(menu()!).y : -Infinity))
      .toBeGreaterThanOrEqual(triggerBox.y + triggerBox.height);
    const list = box(menu()!);
    expect(list.y).toBeLessThanOrEqual(triggerBox.y + triggerBox.height + 12);
    const overlaps =
      list.x < triggerBox.x + triggerBox.width &&
      list.x + list.width > triggerBox.x &&
      list.y < triggerBox.y + triggerBox.height &&
      list.y + list.height > triggerBox.y;
    expect(overlaps).toBe(false);
    // Opening the list moves nothing else on the page (DEC-022).
    const moved = center(trigger);
    expect(near(moved.x, triggerCenter.x) && near(moved.y, triggerCenter.y)).toBe(true);
    const urlNow = box(screen.getByLabelText("URL").element());
    expect(near(urlNow.x, url.x) && near(urlNow.y, url.y)).toBe(true);
    expect(near(urlNow.width, url.width) && near(urlNow.height, url.height)).toBe(true);
  },
);

test("the website field takes the row's width and the Add button keeps the end", async () => {
  const screen = await render(PerformancePage);
  const input = screen.getByLabelText("URL").element() as HTMLElement;
  const form = input.closest("form") as HTMLElement;
  const add = box(screen.getByRole("button", { name: "Add", exact: true }).element());
  const formBox = box(form);
  const inputBox = box(input);
  expect(near(inputBox.x, formBox.x)).toBe(true);
  expect(near(add.x + add.width, formBox.x + formBox.width)).toBe(true);
  expect(near(inputBox.x + inputBox.width + 8, add.x)).toBe(true);
});
