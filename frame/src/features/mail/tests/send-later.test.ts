import { expect, test } from "vitest";
import { laterChoices, localInputValue } from "../lib/send-later";

const ids = (now: Date) => laterChoices(now).map((choice) => choice.id);

test("the usual times are an hour ahead, tomorrow 8:00 and next Monday 8:00", () => {
  // Wednesday 10 June 2026, 14:20 local time.
  const now = new Date(2026, 5, 10, 14, 20);
  const choices = laterChoices(now);
  expect(choices.map((choice) => choice.id)).toEqual(["hour", "tomorrow", "monday"]);
  expect(choices[0]!.at).toEqual(new Date(2026, 5, 10, 15, 20));
  expect(choices[1]!.at).toEqual(new Date(2026, 5, 11, 8, 0));
  expect(choices[2]!.at).toEqual(new Date(2026, 5, 15, 8, 0));
});

test("on a Sunday tomorrow is Monday, so Monday is offered once; on a Monday it is a week ahead", () => {
  expect(ids(new Date(2026, 5, 14, 12, 0))).toEqual(["hour", "tomorrow"]);
  const monday = laterChoices(new Date(2026, 5, 15, 12, 0));
  expect(monday.find((choice) => choice.id === "monday")!.at).toEqual(new Date(2026, 5, 22, 8, 0));
});

test("a time field value is local and minute precise", () => {
  expect(localInputValue(new Date(2026, 0, 2, 3, 4, 59))).toBe("2026-01-02T03:04");
});

test("Snooze offers later today three hours ahead, but not once that is tomorrow", () => {
  const afternoon = laterChoices(new Date(2026, 5, 10, 14, 20), "today");
  expect(afternoon[0]).toMatchObject({ id: "hour", label: "Later today" });
  expect(afternoon[0]!.at).toEqual(new Date(2026, 5, 10, 17, 20));
  const late = laterChoices(new Date(2026, 5, 10, 22, 0), "today");
  expect(late.map((choice) => choice.id)).toEqual(["tomorrow", "monday"]);
});
