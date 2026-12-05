import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { ProtectionSummaryView } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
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

const emptySummary = (n = 0): ProtectionSummaryView => ({
  site: null,
  page_counts: { total: n, ads: n, trackers: n, scripts: n, elements: n },
  total_counts: { total: n, ads: n, trackers: n, scripts: n, elements: n },
  page_items: [],
  recent_items: [],
  paused: false,
});

afterEach(async () => {
  document.documentElement.removeAttribute("data-theme");
  await applyLanguage("en");
  native.summary.mockReset();
});

describe("ProtectionView", () => {
  it("renders blocked counts, items, source list, and allow-on-this-site action", async () => {
    await page.viewport(1200, 800);
    const onAllowSite = vi.fn();
    const screen = await render(ProtectionView, {
      props: {
        summary: {
          site: "news.example",
          page_counts: { total: 4, ads: 2, trackers: 1, scripts: 1, elements: 0 },
          total_counts: { total: 12, ads: 7, trackers: 3, scripts: 2, elements: 0 },
          page_items: [
            {
              domain: "ads.network.example",
              kind: "ad",
              source_list: "easylist",
              rule: "||ads.network.example^",
              count: 2,
            },
            {
              domain: "track.metrics.example",
              kind: "tracker",
              source_list: "easyprivacy",
              rule: null,
              count: 1,
            },
          ],
          recent_items: [],
          paused: false,
        },
        onAllowSite,
      },
    });

    await expect.element(screen.getByText("ads.network.example", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("track.metrics.example")).toBeVisible();
    await expect.element(screen.getByText(/easylist/)).toBeVisible();

    await screen.getByRole("button", { name: "Allow on this site" }).click();
    expect(onAllowSite).toHaveBeenCalledWith("news.example");
  });

  it("lays out five equal columns in wide view, two rows at 400px, and keeps rects stable across 0 vs 99999, locales and themes", async () => {
    await page.viewport(1200, 800);

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["en", "de", "ru"] as const) {
        await applyLanguage(locale);
        const screen = await render(ProtectionView, {
          props: { summary: emptySummary(0) },
        });
        const stats = [...screen.container.querySelectorAll<HTMLElement>(".pv-stat")];
        expect(stats.length).toBe(5);
        const firstBox = stats[0]!.getBoundingClientRect();
        for (const stat of stats) {
          const box = stat.getBoundingClientRect();
          expect(
            Math.abs(box.width - firstBox.width),
            `${theme}/${locale} width`,
          ).toBeLessThanOrEqual(1);
          expect(Math.abs(box.y - firstBox.y), `${theme}/${locale} row y`).toBeLessThanOrEqual(1);
          const label = stat.querySelector<HTMLElement>(".pv-label")!;
          expect(
            label.getBoundingClientRect().right,
            `${theme}/${locale} label "${label.textContent}"`,
          ).toBeLessThanOrEqual(box.right + 1);
        }

        const headerBefore = rect(screen.container.querySelector<HTMLElement>(".pv-header")!);
        const numBefore = rect(screen.container.querySelector<HTMLElement>(".pv-num")!);
        await expect.element(screen.getByText(m.protection_view_empty())).toBeVisible();

        await screen.rerender({ summary: emptySummary(99999) });
        const headerAfter = rect(screen.container.querySelector<HTMLElement>(".pv-header")!);
        const numAfter = rect(screen.container.querySelector<HTMLElement>(".pv-num")!);
        expect(headerAfter, `${theme}/${locale} header stable`).toEqual(headerBefore);
        expect(numAfter, `${theme}/${locale} num rect stable`).toEqual(numBefore);
        await screen.unmount();
      }
    }

    // Narrow 400px container: falls back to 3 columns (two rows) with equal cell widths.
    await applyLanguage("en");
    document.documentElement.dataset.theme = "dark";
    const host = document.createElement("div");
    host.style.width = "400px";
    document.body.append(host);
    try {
      const narrow = await render(ProtectionView, {
        target: host,
        props: { summary: emptySummary(0) },
      });
      const stats = [...narrow.container.querySelectorAll<HTMLElement>(".pv-stat")];
      expect(stats.length).toBe(5);
      const w0 = stats[0]!.getBoundingClientRect().width;
      const y0 = stats[0]!.getBoundingClientRect().y;
      const y3 = stats[3]!.getBoundingClientRect().y;
      expect(y3).toBeGreaterThan(y0 + 10);
      for (let i = 0; i < 5; i++) {
        const box = stats[i]!.getBoundingClientRect();
        expect(Math.abs(box.width - w0)).toBeLessThanOrEqual(1);
        if (i < 3) expect(Math.abs(box.y - y0)).toBeLessThanOrEqual(1);
        else expect(Math.abs(box.y - y3)).toBeLessThanOrEqual(1);
      }
      await narrow.unmount();
    } finally {
      host.remove();
    }
  });

  it("reaches Refresh with Tab, calls blockerProtectionSummary on Enter and updates counts", async () => {
    await page.viewport(1200, 800);
    native.summary.mockResolvedValueOnce(emptySummary(0)).mockResolvedValueOnce({
      site: null,
      page_counts: { total: 0, ads: 0, trackers: 0, scripts: 0, elements: 0 },
      total_counts: { total: 42, ads: 20, trackers: 12, scripts: 7, elements: 3 },
      page_items: [],
      recent_items: [
        {
          domain: "ads.example",
          kind: "ad",
          source_list: "easylist",
          rule: "||ads.example^",
          count: 20,
        },
      ],
      paused: false,
    });

    const screen = await render(ProtectionView);
    const headerBefore = rect(screen.container.querySelector<HTMLElement>(".pv-header")!);
    await expect.element(screen.getByText(m.protection_view_empty())).toBeVisible();
    expect(native.summary).toHaveBeenCalledTimes(1);

    await userEvent.tab();
    const refreshBtn = screen.getByRole("button", { name: m.protection_view_refresh() });
    await expect.element(refreshBtn).toHaveFocus();

    await userEvent.keyboard("{Enter}");
    await expect.element(screen.getByText("42", { exact: true })).toBeVisible();
    await expect.element(screen.getByText("ads.example", { exact: true })).toBeVisible();
    expect(native.summary).toHaveBeenCalledTimes(2);
    expect(rect(screen.container.querySelector<HTMLElement>(".pv-header")!)).toEqual(headerBefore);
  });
});
