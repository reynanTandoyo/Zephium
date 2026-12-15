import { describe, expect, it } from "vitest";
import { tabFixture } from "$shared/testing/fixtures";
import { canPutToSleep, shownTabIds } from "../lib/tab-sleep";

const hidden = tabFixture({ id: "hidden" });
const scope = { activeId: "front", shownIds: ["front"], keepAlive: false };

describe("canPutToSleep (T-983)", () => {
  it("offers a hidden, loaded web tab", () => {
    expect(canPutToSleep(hidden, scope)).toBe(true);
  });

  it("never offers the tab in front or a shown split member", () => {
    expect(canPutToSleep(tabFixture({ id: "front" }), scope)).toBe(false);
    expect(
      canPutToSleep(tabFixture({ id: "right" }), {
        activeId: "front",
        shownIds: ["front", "right"],
        keepAlive: false,
      }),
    ).toBe(false);
  });

  it("refuses a tab that is already asleep or frozen", () => {
    const frozen = tabFixture({ id: "hidden", availability: { state: "frozen" } });
    const sleeping = tabFixture({ id: "hidden", availability: { state: "sleeping" } });
    expect(canPutToSleep(frozen, scope)).toBe(false);
    expect(canPutToSleep(sleeping, scope)).toBe(false);
  });

  it("refuses a tab that is loading, has no URL or is not a web page", () => {
    expect(canPutToSleep(tabFixture({ id: "hidden", loading: true }), scope)).toBe(false);
    expect(canPutToSleep(tabFixture({ id: "hidden", url: null }), scope)).toBe(false);
    expect(canPutToSleep(tabFixture({ id: "hidden", content: "settings" }), scope)).toBe(false);
  });

  it("refuses a tab with sound, a camera or microphone in use", () => {
    expect(
      canPutToSleep(tabFixture({ id: "hidden", audio: { muted: false, can_mute: true } }), scope),
    ).toBe(false);
    expect(
      canPutToSleep(
        tabFixture({
          id: "hidden",
          capture: {
            navigation_id: "nav-1",
            camera: "active",
            microphone: "none",
          },
        }),
        scope,
      ),
    ).toBe(false);
  });

  it("refuses every tab while the site is kept awake, and a missing tab", () => {
    expect(canPutToSleep(hidden, { ...scope, keepAlive: true })).toBe(false);
    expect(canPutToSleep(undefined, scope)).toBe(false);
  });
});

describe("shownTabIds (T-983)", () => {
  it("shows nothing without a tab in front", () => {
    expect(shownTabIds(null, null)).toEqual([]);
    expect(shownTabIds(null, { members: ["a", "b"] })).toEqual([]);
  });

  it("shows only the tab in front when it is not in a shown split", () => {
    expect(shownTabIds("a", null)).toEqual(["a"]);
    expect(shownTabIds("a", { members: ["b", "c"] })).toEqual(["a"]);
  });

  it("shows every member of the split pane in front", () => {
    const split = { members: ["a", "b"] };
    const shown = shownTabIds("a", split);
    expect(shown).toEqual(["a", "b"]);
    expect(shown).not.toBe(split.members);
  });
});
