import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import PasswordManagerGroup from "../components/PasswordManagerGroup.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";

const native = vi.hoisted(() => ({
  pinned: false,
  setPinned: vi.fn(),
  list: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionSetPinned: native.setPinned,
  });
});
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "profile" }), activeId: () => "tab" },
}));
vi.mock("$domain/extensions", async () => {
  return {
    PASSWORD_MANAGERS: [{ id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden" }],
    isPasswordManager: (id: string) => id === "nngceckbapebfimnlniiiahkandclblb",
    passwordManagerListing: (id: string) => `https://chromewebstore.google.com/detail/${id}`,
    extensions: {
      activeActions: () => [
        {
          runtime: { install_id: "install-1", generation: "g" },
          revision: "r",
          label: "Bitwarden",
          badge: "",
          unread_badge: false,
          enabled: true,
          presents_popup: true,
          icon_rgba_base64: null,
        },
      ],
      isInvoking: () => false,
      invoke: vi.fn(),
      menu: vi.fn(),
    },
  };
});

test("the Settings pin switch flips the pinned flag that decides the sidebar button", async () => {
  native.setPinned.mockImplementation(async (_id: string, pinned: boolean) => {
    native.pinned = pinned;
    return { status: "ok", data: null };
  });
  native.list.mockImplementation(async () => ({
    status: "ok",
    data: [
      {
        id: BITWARDEN,
        install_id: "install-1",
        profile_id: "profile",
        name: "Bitwarden",
        enabled: true,
        has_options: true,
        pinned: native.pinned,
        state: "running",
      },
    ],
  }));
  // The one-time pin of installed managers has run already for this person.
  localStorage.setItem("zephium.webext.password-managers-pinned", "1");
  const { webext } = await import("$domain/webext");
  await webext.refresh();
  const screen = await render(PasswordManagerGroup);
  // The sidebar button is drawn for exactly the extensions this predicate keeps
  // (PinnedExtensions, covered in app/browser DockPins).
  const pins = () => (webext.byInstall("install-1")?.pinned ? [1] : []);
  expect(pins()).toHaveLength(0);

  const pin = screen.getByRole("switch", { name: "Show the Bitwarden button in the sidebar" });
  await pin.click();
  await vi.waitFor(() => expect(pins()).toHaveLength(1));
  expect(native.setPinned).toHaveBeenLastCalledWith(BITWARDEN, true);

  await pin.click();
  await vi.waitFor(() => expect(pins()).toHaveLength(0));
  expect(native.setPinned).toHaveBeenLastCalledWith(BITWARDEN, false);
});
