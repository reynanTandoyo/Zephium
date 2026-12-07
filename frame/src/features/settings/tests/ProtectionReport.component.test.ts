import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { ProtectionSummaryView } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import ProtectionView from "../components/ProtectionView.svelte";

const native = vi.hoisted(() => ({ summary: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    blockerProtectionSummary: native.summary,
  });
});

const rect = (el: Element) => {
  const r = el.getBoundingClientRect();
  return {
    x: Math.round(r.x),
    y: Math.round(r.y),
    width: Math.round(r.width),
    height: Math.round(r.height),
  };
};

const sampleSummary = (
  total: number,
  ads: number,
  trackers: number,
  scripts: number,
  elements: number,
  domain: string,
): ProtectionSummaryView => ({
  site: "news.example",
  page_counts: { total, ads, trackers, scripts, elements },
  total_counts: { total, ads, trackers, scripts, elements },
  page_items: [
    {
      domain,
      kind: "tracker",
      source_list: "EasyPrivacy",
      rule: `||${domain}^`,
      count: trackers,
    },
  ],
  recent_items: [
    {
      domain,
      kind: "tracker",
      source_list: "EasyPrivacy",
      rule: `||${domain}^`,
      count: trackers,
    },
  ],
  paused: false,
});

afterEach(() => {
  native.summary.mockReset();
});

describe("ProtectionReport", () => {
  it("renders non-zero five counters and domain rows, and updates on Refresh without layout shift", async () => {
    await page.viewport(1200, 800);
    native.summary
      .mockResolvedValueOnce(sampleSummary(15, 6, 4, 3, 2, "tracker-one.example"))
      .mockResolvedValueOnce(sampleSummary(29, 11, 9, 5, 4, "tracker-two.example"));

    const screen = await render(ProtectionView);

    const stats = screen.getByRole("group", { name: m.protection_view_total() });
    await expect.element(stats.getByText("15", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("6", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("4", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("3", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("2", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("tracker-one.example", { exact: true })).toBeVisible();
    expect(native.summary).toHaveBeenCalledTimes(1);

    const headerBefore = rect(screen.container.querySelector<HTMLElement>(".pv-header")!);
    const statsBefore = rect(screen.container.querySelector<HTMLElement>(".pv-stats")!);

    await userEvent.click(screen.getByRole("button", { name: m.protection_view_refresh() }));

    await expect.element(stats.getByText("29", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("11", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("9", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("5", { exact: true })).toBeVisible();
    await expect.element(stats.getByText("4", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("tracker-two.example", { exact: true })).toBeVisible();
    expect(native.summary).toHaveBeenCalledTimes(2);

    expect(rect(screen.container.querySelector<HTMLElement>(".pv-header")!)).toEqual(headerBefore);
    expect(rect(screen.container.querySelector<HTMLElement>(".pv-stats")!)).toEqual(statsBefore);
  });
});
