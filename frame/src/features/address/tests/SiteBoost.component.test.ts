import { describe, expect, it, vi, beforeEach } from "vitest";
import { render } from "vitest-browser-svelte";
import SiteBoost from "../components/SiteBoost.svelte";

const mocks = vi.hoisted(() => ({
  siteBoostGet: vi.fn(),
  siteBoostSet: vi.fn(),
  runCommand: vi.fn(),
  activeId: vi.fn(() => "tab-1"),
}));

vi.mock("$shared/ipc/bindings", () => ({
  commands: {
    siteBoostGet: mocks.siteBoostGet,
    siteBoostSet: mocks.siteBoostSet,
    runCommand: mocks.runCommand,
  },
}));

vi.mock("$domain/tabs", () => ({
  tabs: {
    activeId: mocks.activeId,
  },
}));

describe("SiteBoost", () => {
  beforeEach(() => {
    mocks.siteBoostGet.mockReset();
    mocks.siteBoostSet.mockReset();
    mocks.runCommand.mockReset();
    mocks.siteBoostGet.mockResolvedValue({
      site: "example.com",
      force_dark: false,
      font: "default",
    });
    mocks.siteBoostSet.mockImplementation(async (_tab, force_dark, font) => ({
      site: "example.com",
      force_dark,
      font,
    }));
  });

  it("toggles force dark, selects a font, and resets", async () => {
    const screen = await render(SiteBoost, {
      props: { open: true, zoom: 100, standardZoom: 100 },
    });

    await screen.getByRole("button", { name: /Boost/i }).click();

    const darkSwitch = screen.getByRole("switch", { name: /Force dark/i });
    await expect.element(darkSwitch).toHaveAttribute("aria-checked", "false");
    await darkSwitch.click();
    expect(mocks.siteBoostSet).toHaveBeenCalledWith("tab-1", true, "default");

    await screen.getByRole("radio", { name: /Serif/i }).click();
    expect(mocks.siteBoostSet).toHaveBeenCalledWith("tab-1", true, "serif");

    await screen.getByRole("button", { name: /Reset/i }).click();
    expect(mocks.siteBoostSet).toHaveBeenLastCalledWith("tab-1", false, "default");
  });
});
