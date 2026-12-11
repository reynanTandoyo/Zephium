import { describe, expect, it } from "vitest";
import { tabFixture } from "$shared/testing/fixtures";
import { tabAsleep } from "../lib/tab-asleep";

describe("tabAsleep", () => {
  it("draws an unloaded and a frozen tab asleep (DEC-080)", () => {
    expect(tabAsleep(tabFixture({ availability: { state: "sleeping" } }), false)).toBe(true);
    expect(tabAsleep(tabFixture({ availability: { state: "frozen" } }), false)).toBe(true);
  });

  it("never draws the tab in front asleep", () => {
    expect(tabAsleep(tabFixture({ availability: { state: "sleeping" } }), true)).toBe(false);
    expect(tabAsleep(tabFixture({ availability: { state: "frozen" } }), true)).toBe(false);
  });

  it("leaves awake and waiting tabs as they are", () => {
    expect(tabAsleep(tabFixture(), false)).toBe(false);
    expect(
      tabAsleep(
        tabFixture({
          availability: { state: "waiting_for_capacity", url: "https://wait.example/" },
        }),
        false,
      ),
    ).toBe(false);
    expect(
      tabAsleep(
        tabFixture({
          availability: { state: "blocked_by_capacity", url: "https://wait.example/" },
        }),
        false,
      ),
    ).toBe(false);
  });
});
