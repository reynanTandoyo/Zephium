import { beforeEach, describe, expect, it, vi } from "vitest";
import { commands } from "$shared/ipc/bindings";
import {
  EMPTY_PROTECTION_SUMMARY,
  hasFailed,
  refresh,
  reset,
  snapshot,
} from "../protection.svelte";

describe("domain/blocker/protection", () => {
  beforeEach(() => {
    reset();
    vi.restoreAllMocks();
  });

  it("loads per-page and session counts from Rust IPC", async () => {
    vi.spyOn(commands, "blockerProtectionSummary").mockResolvedValue({
      site: "example.com",
      page_counts: { total: 3, ads: 2, trackers: 1, scripts: 0, elements: 0 },
      total_counts: { total: 10, ads: 6, trackers: 3, scripts: 1, elements: 0 },
      page_items: [
        {
          domain: "ads.example.net",
          kind: "ad",
          source_list: "easylist",
          rule: "||ads.example.net^",
          count: 2,
        },
      ],
      recent_items: [],
      paused: false,
    });

    await refresh("example.com");
    expect(hasFailed()).toBe(false);
    expect(snapshot().site).toBe("example.com");
    expect(snapshot().page_counts.total).toBe(3);
    expect(snapshot().total_counts.total).toBe(10);
    expect(snapshot().page_items[0]?.domain).toBe("ads.example.net");
  });

  it("marks failed without mutating snapshot on IPC error", async () => {
    vi.spyOn(commands, "blockerProtectionSummary").mockRejectedValue(new Error("denied"));
    await refresh("example.com");
    expect(hasFailed()).toBe(true);
    expect(snapshot()).toEqual(EMPTY_PROTECTION_SUMMARY);
  });
});
