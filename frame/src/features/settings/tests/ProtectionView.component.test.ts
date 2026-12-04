import { describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import ProtectionView from "../components/ProtectionView.svelte";

describe("ProtectionView", () => {
  it("renders blocked counts, items, source list, and allow-on-this-site action", async () => {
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
});
