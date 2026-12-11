import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import DateField from "../DateField.svelte";
import TimeField from "$shared/ui/TimeField";

// A day.month.year field, as the date format setting gives it (T-738).
const format = (key: string) => {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/u.exec(key);
  return match ? `${match[3]}.${match[2]}.${match[1]}` : "";
};
const parse = (text: string) => {
  const match = /^(\d{1,2})\.(\d{1,2})\.(\d{4})$/u.exec(text.trim());
  if (!match) return null;
  return `${match[3]}-${match[2]!.padStart(2, "0")}-${match[1]!.padStart(2, "0")}`;
};

test("a date field writes its day in the given format and reads a typed one", async () => {
  const onchange = vi.fn();
  const screen = await render(DateField, {
    label: "Day",
    value: "2026-12-09",
    format,
    parse,
    placeholder: "DD.MM.YYYY",
    onchange,
  });
  const input = screen.getByLabelText("Day", { exact: true });
  await expect.element(input).toHaveValue("09.12.2026");
  await expect.element(input).toHaveAttribute("type", "text");
  await input.fill("24.12.2026");
  expect(onchange).toHaveBeenLastCalledWith("2026-12-24");
});

test("an unreadable date is marked and goes back to the last good one when left", async () => {
  const onchange = vi.fn();
  const screen = await render(DateField, {
    label: "Day",
    value: "2026-12-09",
    format,
    parse,
    placeholder: "DD.MM.YYYY",
    onchange,
  });
  const input = screen.getByLabelText("Day", { exact: true });
  await input.fill("31.02");
  await expect.element(input).toHaveAttribute("aria-invalid", "true");
  await userEvent.tab();
  await expect.element(input).toHaveValue("09.12.2026");
  expect(onchange).not.toHaveBeenCalled();
});

test("the month picks a day, starts the week on the given day and closes on Escape", async () => {
  const onchange = vi.fn();
  const screen = await render(DateField, {
    label: "Day",
    value: "2026-12-09",
    format,
    parse,
    placeholder: "DD.MM.YYYY",
    firstDay: 1,
    locale: "en-GB",
    onchange,
  });
  await screen.getByRole("button", { name: "Choose a date" }).click();
  const month = page.getByRole("dialog", { name: "Choose a date" });
  await expect.element(month).toBeVisible();
  const weekdays = [...month.element().querySelectorAll(".weekday")].map((cell) =>
    cell.textContent?.trim(),
  );
  expect(weekdays[0]).toBe("Mo");
  await month.getByRole("button", { name: /^Thursday,? 24 December 2026$/u }).click();
  expect(onchange).toHaveBeenLastCalledWith("2026-12-24");
  await expect.element(month).not.toBeInTheDocument();
  await expect.element(screen.getByLabelText("Day", { exact: true })).toHaveValue("24.12.2026");

  await screen.getByRole("button", { name: "Choose a date" }).click();
  await expect.element(page.getByRole("dialog", { name: "Choose a date" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("dialog", { name: "Choose a date" })).not.toBeInTheDocument();
});

test("opening the month moves nothing around the field (DEC-022)", async () => {
  const screen = await render(DateField, {
    label: "Day",
    value: "2026-12-09",
    format,
    parse,
    placeholder: "DD.MM.YYYY",
  });
  const field = screen.container.querySelector(".date-field") as HTMLElement;
  const before = field.getBoundingClientRect();
  await screen.getByRole("button", { name: "Choose a date" }).click();
  await expect.element(page.getByRole("dialog", { name: "Choose a date" })).toBeVisible();
  const after = field.getBoundingClientRect();
  expect(after.height).toBeCloseTo(before.height, 1);
  expect(after.width).toBeCloseTo(before.width, 1);
});

test("a time field writes 24-hour, reads a typed time and steps by 15 minutes", async () => {
  const onchange = vi.fn();
  const screen = await render(TimeField, {
    label: "Start",
    value: "21:30",
    format: (value: string) => value,
    parse: (text: string) => (/^\d{2}:\d{2}$/u.test(text.trim()) ? text.trim() : null),
    placeholder: "HH:MM",
    onchange,
  });
  const input = screen.getByLabelText("Start", { exact: true });
  await expect.element(input).toHaveValue("21:30");
  await input.fill("08:15");
  expect(onchange).toHaveBeenLastCalledWith("08:15");
  await userEvent.keyboard("{ArrowUp}");
  expect(onchange).toHaveBeenLastCalledWith("08:30");
  await screen.getByRole("button", { name: "Choose a time" }).click();
  await page.getByRole("option", { name: "09:00" }).click();
  expect(onchange).toHaveBeenLastCalledWith("09:00");
  await expect.element(input).toHaveValue("09:00");
});
