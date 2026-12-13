import { expect, test } from "vitest";
import type { ResourceGroupView } from "$shared/ipc/bindings";
import { formatBytes, formatPercent, ordered } from "../lib/format";

test("sizes read as KB and MB whole, and GB with one decimal", () => {
  expect(formatBytes(0, "en")).toBe("0 B");
  expect(formatBytes(512, "en")).toBe("512 B");
  expect(formatBytes(2048, "en")).toBe("2 KB");
  expect(formatBytes(150 * 1024 * 1024, "en")).toBe("150 MB");
  expect(formatBytes(1.5 * 1024 ** 3, "en")).toBe("1.5 GB");
  expect(formatBytes(null, "en")).toBe("—");
  expect(formatBytes(-1, "en")).toBe("—");
  expect(formatBytes(Number.NaN, "en")).toBe("—");
});

test("percent keeps a decimal under ten and none above, and a dash when unread", () => {
  expect(formatPercent(null, "en")).toBe("—");
  expect(formatPercent(0, "en")).toBe("0.0 %");
  expect(formatPercent(3.456, "en")).toBe("3.5 %");
  expect(formatPercent(42.4, "en")).toBe("42 %");
  expect(formatPercent(100, "en")).toBe("100 %");
  expect(formatPercent(Number.POSITIVE_INFINITY, "en")).toBe("—");
});

const group = (
  kind: ResourceGroupView["kind"],
  tab_id: string | null = null,
  title: string | null = null,
  memory = 0,
): ResourceGroupView => ({
  kind,
  tab_id,
  title,
  processes: 1,
  usage: { cpu_percent: null, memory_bytes: memory, gpu_percent: null, gpu_memory_bytes: null },
});

test("rows come in a fixed order: the fixed groups, tabs in tab order, then unknown tabs", () => {
  const groups = [
    group("tab", "c", "Zed"),
    group("background"),
    group("tab", "b", "Beta"),
    group("app"),
    group("tab", "x", "Unknown B"),
    group("gpu"),
    group("tab", "a", "Alpha"),
    group("tab", "y", "Unknown A"),
    group("interface"),
  ];
  const names = (rows: ResourceGroupView[]) => rows.map((row) => row.tab_id ?? row.kind);
  expect(names(ordered(groups, ["a", "b", "c"]))).toEqual([
    "app",
    "interface",
    "gpu",
    "background",
    "a",
    "b",
    "c",
    "y",
    "x",
  ]);
});

test("the order never depends on the values", () => {
  const before = [
    group("tab", "a", "A", 1),
    group("tab", "b", "B", 9),
    group("app", null, null, 5),
  ];
  const after = [
    group("tab", "a", "A", 99),
    group("tab", "b", "B", 2),
    group("app", null, null, 1),
  ];
  const order = ["a", "b"];
  expect(ordered(before, order).map((row) => row.tab_id ?? row.kind)).toEqual(
    ordered(after, order).map((row) => row.tab_id ?? row.kind),
  );
});
