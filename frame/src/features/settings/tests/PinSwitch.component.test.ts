import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import PasswordManagerGroup from "../components/PasswordManagerGroup.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";

const native = vi.hoisted(() => ({
  enabled: false,
  setEnabled: vi.fn(),
  list: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    webExtensionList: native.list,
    webExtensionSetEnabled: native.setEnabled,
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
    VPN_EXTENSIONS: [],
    isVpnExtension: () => false,
    vpnExtensionListing: (id: string) => `https://chromewebstore.google.com/detail/${id}`,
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

// DEC-044: there is no separate pin switch. The "Use" switch on a manager's
// card is what puts its button in the sidebar (PinnedExtensions keeps exactly
// the enabled extensions; covered in app/browser DockPins).
test("the Settings use switch decides the sidebar button", async () => {
  native.setEnabled.mockImplementation(async (_id: string, enabled: boolean) => {
    native.enabled = enabled;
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
        enabled: native.enabled,
        has_options: true,
        pinned: false,
        state: "running",
      },
    ],
  }));
  // The one-time pin of installed managers has run already for this person.
  localStorage.setItem("zephium.webext.password-managers-pinned", "1");
  const { webext } = await import("$domain/webext");
  await webext.refresh();
  const screen = await render(PasswordManagerGroup);
  const shown = () => webext.list().filter((extension) => extension.enabled);
  expect(shown()).toHaveLength(0);
  expect(screen.getByRole("button", { name: /Show the Bitwarden button/ }).query()).toBeNull();

  const use = screen.getByRole("switch", { name: "Use Bitwarden" });
  await use.click();
  await vi.waitFor(() => expect(shown()).toHaveLength(1));
  expect(native.setEnabled).toHaveBeenLastCalledWith(BITWARDEN, true);

  await use.click();
  await vi.waitFor(() => expect(shown()).toHaveLength(0));
  expect(native.setEnabled).toHaveBeenLastCalledWith(BITWARDEN, false);
});
