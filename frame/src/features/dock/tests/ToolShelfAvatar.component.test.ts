import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { profiles } from "$domain/profiles";
import { emitNativeEvent } from "$shared/testing/native-events";
import type { ProfilesView } from "$shared/ipc/bindings";
import ToolShelf from "../components/ToolShelf.svelte";

const native = vi.hoisted(() => ({
  profiles: vi.fn(async () => ({ status: "ok" as const, data: null as ProfilesView | null })),
}));

// A profile whose picture was never saved: revision 0, drawn as its initials.
const ROSTER: ProfilesView = {
  current: "p1",
  private: false,
  profiles: [
    {
      id: "p1",
      name: "Reynan",
      kind: "default",
      avatar: { style: "initials", color: 3, symbol: 0, revision: 0, tint: null },
    },
  ],
};

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: vi.fn(async () => ({ accepted: true, operation_id: null })),
    toolsMenuPopup: vi.fn(async () => true),
    profilesGet: native.profiles,
    profilesSwitch: vi.fn(async () => ({ accepted: true, operation_id: null })),
    settingGet: async () => null,
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: vi.fn(async () => undefined),
  });
});

test("the sidebar profile shows the profile's picture even when it was never edited", async () => {
  native.profiles.mockResolvedValueOnce({ status: "ok" as const, data: ROSTER });
  const screen = await render(ToolShelf);
  const caseFace = () => screen.container.querySelector<HTMLElement>(".case .profile-avatar");

  await expect.poll(() => caseFace()?.dataset.color).toBe("3");
  expect(caseFace()!.querySelector(".letters")?.textContent).toBe("R");

  // The menu header draws the same picture as the case.
  await screen.getByRole("button", { name: /^Tools/ }).click();
  const menuFace = screen.container.querySelector<HTMLElement>(".shelf-me .profile-avatar");
  expect(menuFace?.dataset.color).toBe("3");
  expect(menuFace?.querySelector(".letters")?.textContent).toBe("R");
});

test("editing the picture or colour updates the sidebar profile at once", async () => {
  native.profiles.mockResolvedValueOnce({ status: "ok" as const, data: ROSTER });
  const screen = await render(ToolShelf);
  const caseFace = () => screen.container.querySelector<HTMLElement>(".case .profile-avatar");
  await expect.poll(() => caseFace()?.dataset.color).toBe("3");

  emitNativeEvent("profilesChanged", {
    ...ROSTER,
    profiles: [
      {
        ...ROSTER.profiles[0]!,
        avatar: { style: "symbol", color: 5, symbol: 17, revision: 1, tint: null },
      },
    ],
  });
  await expect.poll(() => caseFace()?.dataset.color).toBe("5");
  expect(caseFace()!.querySelector("svg")).not.toBeNull();
  expect(caseFace()!.querySelector(".letters")).toBeNull();

  // An old number, from before the 12 new icons, still shows its letters.
  emitNativeEvent("profilesChanged", {
    ...ROSTER,
    profiles: [
      {
        ...ROSTER.profiles[0]!,
        avatar: { style: "symbol", color: 5, symbol: 1, revision: 2, tint: null },
      },
    ],
  });
  await expect.poll(() => caseFace()?.querySelector(".letters")?.textContent).toBe("R");
});

test("a private window shows the person glyph, not the profile's picture", async () => {
  native.profiles.mockResolvedValueOnce({
    status: "ok" as const,
    data: { ...ROSTER, private: true },
  });
  const screen = await render(ToolShelf);
  // Wait for the private roster to be read, not for the stale one from the test before.
  await expect.poll(() => profiles.inPrivate()).toBe(true);
  expect(screen.container.querySelector(".case .profile-avatar")).toBeNull();
  expect(screen.container.querySelector(".case svg")).not.toBeNull();
});
