import { expect, test } from "vitest";
import { blockMinutes, readDraggedTask } from "../task";

test("a block lasts the task's own length, within bounds, else an hour (T-724)", () => {
  expect(blockMinutes(null)).toBe(60);
  expect(blockMinutes(undefined)).toBe(60);
  expect(blockMinutes(0)).toBe(60);
  expect(blockMinutes(90)).toBe(90);
  expect(blockMinutes(5)).toBe(15);
  expect(blockMinutes(10_000)).toBe(480);
  expect(blockMinutes(Number.NaN)).toBe(60);
});

test("only a well-formed task survives the drag (T-724)", () => {
  expect(readDraggedTask(JSON.stringify({ id: "t1", title: " Plan ", duration: 30 }))).toEqual({
    id: "t1",
    title: "Plan",
    duration: 30,
  });
  expect(readDraggedTask(JSON.stringify({ id: "t1", title: "Plan" }))?.duration).toBeNull();
  expect(readDraggedTask("")).toBeNull();
  expect(readDraggedTask("not json")).toBeNull();
  expect(readDraggedTask("null")).toBeNull();
  expect(readDraggedTask(JSON.stringify({ id: "", title: "Plan" }))).toBeNull();
  expect(readDraggedTask(JSON.stringify({ id: "t1", title: "  " }))).toBeNull();
  expect(readDraggedTask(JSON.stringify({ id: 4, title: "Plan" }))).toBeNull();
  expect(readDraggedTask("x".repeat(3000))).toBeNull();
});
