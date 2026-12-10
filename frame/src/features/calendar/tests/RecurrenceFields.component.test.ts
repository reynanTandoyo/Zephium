import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { formForSlot } from "$domain/calendar";
import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
import EventEditor from "../components/EventEditor.svelte";

async function setup() {
  const onsave = vi.fn();
  const oncancel = vi.fn();
  const initial = formForSlot("work", new Date(2026, 9, 7, 10), new Date(2026, 9, 7, 11));
  const screen = await render(EventEditor, {
    props: {
      initial,
      editing: false,
      scope: null,
      calendars: [{ id: "work", name: "Work" }],
      pending: false,
      fault: null,
      onsave,
      oncancel,
    },
  });
  return { screen, onsave };
}

test("edits monthly repeat by day of month and by last weekday", async () => {
  const { screen, onsave } = await setup();

  await screen.getByRole("button", { name: "Repeat", exact: true }).click();
  await screen.getByRole("option", { name: "Monthly" }).click();

  const dayInput = screen.getByLabelText("Day", { exact: true });
  await dayInput.fill("15");
  await screen.getByRole("button", { name: "Save" }).click();

  expect(onsave).toHaveBeenCalledTimes(1);
  const [, firstDraft] = onsave.mock.calls[0] as [string, CalendarEventDraftV1];
  expect(firstDraft.recurrence).toEqual({
    freq: "monthly",
    interval: 1,
    by_month_day: [15],
  });

  await screen.getByRole("radio", { name: "On weekday" }).click();
  await screen.getByRole("button", { name: "Week", exact: true }).click();
  await screen.getByRole("option", { name: "Last" }).click();
  await screen.getByRole("button", { name: "Weekday", exact: true }).click();
  await screen.getByRole("option", { name: "Friday" }).click();
  await screen.getByRole("button", { name: "Save" }).click();

  expect(onsave).toHaveBeenCalledTimes(2);
  const [, secondDraft] = onsave.mock.calls[1] as [string, CalendarEventDraftV1];
  expect(secondDraft.recurrence).toEqual({
    freq: "monthly",
    interval: 1,
    by_day: ["-1FR"],
  });
});

test("edits yearly repeat by month and day and refuses invalid combinations", async () => {
  const { screen, onsave } = await setup();

  await screen.getByRole("button", { name: "Repeat", exact: true }).click();
  await screen.getByRole("option", { name: "Yearly" }).click();

  await screen.getByRole("button", { name: "Month", exact: true }).click();
  await screen.getByRole("option", { name: "February" }).click();
  await screen.getByLabelText("Day", { exact: true }).fill("30");
  await screen.getByRole("button", { name: "Save" }).click();

  expect(onsave).not.toHaveBeenCalled();
  await expect.element(screen.getByRole("alert")).toBeVisible();

  await screen.getByLabelText("Day", { exact: true }).fill("29");
  await screen.getByRole("button", { name: "Save" }).click();

  expect(onsave).toHaveBeenCalledTimes(1);
  const [, draft] = onsave.mock.calls[0] as [string, CalendarEventDraftV1];
  expect(draft.recurrence).toEqual({
    freq: "yearly",
    interval: 1,
    by_month: [2],
    by_month_day: [29],
  });
});

test("Weekly starts with Monday to Friday ticked and there is no separate weekday preset (DEC-064)", async () => {
  const { screen, onsave } = await setup();

  await screen.getByRole("button", { name: "Repeat", exact: true }).click();
  await expect.element(screen.getByRole("option", { name: "Weekly" })).toBeVisible();
  expect(document.body.textContent).not.toMatch(/Every weekday/u);
  await screen.getByRole("option", { name: "Weekly" }).click();

  const boxes = [...document.querySelectorAll<HTMLInputElement>("input[type=checkbox]")];
  expect(boxes.map((box) => box.checked)).toEqual([true, true, true, true, true, false, false]);
  await screen.getByRole("button", { name: "Save" }).click();

  const [, draft] = onsave.mock.calls[0] as [string, CalendarEventDraftV1];
  expect(draft.recurrence).toEqual({
    freq: "weekly",
    interval: 1,
    by_day: ["MO", "TU", "WE", "TH", "FR"],
  });
});
