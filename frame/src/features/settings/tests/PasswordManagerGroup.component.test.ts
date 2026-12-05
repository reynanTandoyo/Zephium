import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import PasswordManagerGroup from "../components/PasswordManagerGroup.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const KEEPASSXC = "oboonakemofpalcgghocfoadofidjkkk";
const ONE_PASSWORD = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";
const NORDPASS = "fooolghllnmhmmndgjiamiiodkpenpbb";
const PROTON_PASS = "ghmbeldphafepmbegfdlkpapadhbakde";
const DASHLANE = "fdjamakpfbbddfjaooikfcpapjohcfmg";

const MANAGERS = [
  { id: BITWARDEN, name: "Bitwarden" },
  { id: KEEPASSXC, name: "KeePassXC-Browser" },
  { id: ONE_PASSWORD, name: "1Password" },
  { id: NORDPASS, name: "NordPass" },
  { id: PROTON_PASS, name: "Proton Pass" },
  { id: DASHLANE, name: "Dashlane" },
];

const host = vi.hoisted(() => ({
  installed: [] as Array<Record<string, unknown>>,
  setEnabled: vi.fn().mockResolvedValue(undefined),
  uninstall: vi.fn().mockResolvedValue(undefined),
  openOptions: vi.fn().mockResolvedValue(undefined),
  openUrl: vi.fn().mockResolvedValue({}),
  close: vi.fn().mockResolvedValue(undefined),
  setPinned: vi.fn().mockResolvedValue(undefined),
  invoke: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("$domain/webext", () => ({
  webext: {
    list: () => host.installed,
    setEnabled: host.setEnabled,
    uninstall: host.uninstall,
    openOptions: host.openOptions,
    setPinned: host.setPinned,
    byInstall: (install: string) => host.installed.find((entry) => entry.install_id === install),
    pinnedCount: () => host.installed.filter((entry) => entry.pinned && entry.enabled).length,
    MAX_PINNED: 3,
  },
}));
vi.mock("$domain/extensions", () => ({
  PASSWORD_MANAGERS: [
    { id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden" },
    { id: "oboonakemofpalcgghocfoadofidjkkk", name: "KeePassXC-Browser" },
    { id: "aeblfdkhhhdcdjpifhhbdiojplfjncoa", name: "1Password" },
    { id: "fooolghllnmhmmndgjiamiiodkpenpbb", name: "NordPass" },
    { id: "ghmbeldphafepmbegfdlkpapadhbakde", name: "Proton Pass" },
    { id: "fdjamakpfbbddfjaooikfcpapjohcfmg", name: "Dashlane" },
  ],
  isPasswordManager: (id: string) =>
    [
      "nngceckbapebfimnlniiiahkandclblb",
      "oboonakemofpalcgghocfoadofidjkkk",
      "aeblfdkhhhdcdjpifhhbdiojplfjncoa",
      "fooolghllnmhmmndgjiamiiodkpenpbb",
      "ghmbeldphafepmbegfdlkpapadhbakde",
      "fdjamakpfbbddfjaooikfcpapjohcfmg",
    ].includes(id),
  passwordManagerListing: (id: string) => `https://chromewebstore.google.com/detail/${id}`,
  extensions: { invoke: host.invoke },
}));
vi.mock("$domain/surface", () => ({ surface: { close: host.close } }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ browserOpenUrl: host.openUrl });
});

const view = (id: string, name: string, extra: Record<string, unknown> = {}) => ({
  id,
  name,
  enabled: true,
  has_options: true,
  pinned: false,
  install_id: `install-${id}`,
  ...extra,
});

function rect(el: Element) {
  const box = el.getBoundingClientRect();
  return { x: box.x, y: box.y, width: box.width, height: box.height };
}

beforeEach(async () => {
  host.installed = [];
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});
afterEach(async () => {
  vi.clearAllMocks();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

test("an installed manager can be switched off and removed after a second click", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);

  await expect.element(screen.getByText("Bitwarden", { exact: true })).toBeVisible();
  await screen.getByRole("switch", { name: "Use Bitwarden", exact: true }).click();
  expect(host.setEnabled).toHaveBeenCalledWith(BITWARDEN, false);

  await screen.getByRole("button", { name: "Remove", exact: true }).click();
  expect(host.uninstall).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: /Click again to remove Bitwarden/u }).click();
  expect(host.uninstall).toHaveBeenCalledWith(BITWARDEN);
});

test("Add card opens the picker, chooses a manager's store page and leaves Settings", async () => {
  const screen = await render(PasswordManagerGroup);
  await expect.element(screen.getByText(/No password manager added yet/u)).toBeVisible();

  await screen.getByRole("button", { name: "Add a password manager" }).click();
  await screen.getByRole("menuitem", { name: "Bitwarden" }).click();
  expect(host.openUrl).toHaveBeenCalledWith(
    `https://chromewebstore.google.com/detail/${BITWARDEN}`,
    true,
  );
  expect(host.close).toHaveBeenCalled();
});

test("an installed manager is not offered again and KeePassXC explains its limit", async () => {
  host.installed = [view(KEEPASSXC, "KeePassXC-Browser")];
  const screen = await render(PasswordManagerGroup);
  await expect
    .element(screen.getByText("KeePassXC cannot connect to its app on Windows yet."))
    .toBeVisible();

  await screen.getByRole("button", { name: "Add a password manager" }).click();
  expect(screen.getByRole("menuitem", { name: "KeePassXC-Browser" }).elements()).toHaveLength(0);
  await screen.getByRole("menuitem", { name: "Bitwarden" }).click();
  expect(host.openUrl).toHaveBeenCalledWith(
    `https://chromewebstore.google.com/detail/${BITWARDEN}`,
    true,
  );
});

test("there is no Open button: the pinned button in the sidebar is the way in", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden", { pinned: true })];
  const screen = await render(PasswordManagerGroup);
  expect(screen.getByRole("button", { name: "Open", exact: true }).elements()).toHaveLength(0);
  expect(host.invoke).not.toHaveBeenCalled();
  expect(host.close).not.toHaveBeenCalled();
});

test("the pin button pins and unpins, and a full row blocks a new pin", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  await screen.getByRole("button", { name: "Show the Bitwarden button in the sidebar" }).click();
  expect(host.setPinned).toHaveBeenCalledWith(BITWARDEN, true);
  await screen.unmount();

  host.installed = [view(BITWARDEN, "Bitwarden", { pinned: true })];
  const pinned = await render(PasswordManagerGroup);
  await pinned.getByRole("button", { name: "Show the Bitwarden button in the sidebar" }).click();
  expect(host.setPinned).toHaveBeenLastCalledWith(BITWARDEN, false);
  await pinned.unmount();

  host.installed = [
    view(BITWARDEN, "Bitwarden"),
    ...["a", "b", "c"].map((x) => view(`other-${x}`, x, { pinned: true })),
  ];
  const full = await render(PasswordManagerGroup);
  await expect
    .element(full.getByRole("button", { name: "Show the Bitwarden button in the sidebar" }))
    .toBeDisabled();
  await expect.element(full.getByText(/Up to 3 buttons/u)).toBeVisible();
});

test("master switch turns all installed managers off and on together", async () => {
  host.installed = [
    view(BITWARDEN, "Bitwarden", { enabled: true }),
    view(ONE_PASSWORD, "1Password", { enabled: true }),
  ];
  const screen = await render(PasswordManagerGroup);
  const master = screen.getByRole("switch", { name: "Use password managers", exact: true });
  await expect.element(master).toBeChecked();

  await master.click();
  expect(host.setEnabled).toHaveBeenCalledWith(BITWARDEN, false);
  expect(host.setEnabled).toHaveBeenCalledWith(ONE_PASSWORD, false);
  await screen.unmount();

  vi.clearAllMocks();
  host.installed = [
    view(BITWARDEN, "Bitwarden", { enabled: false }),
    view(ONE_PASSWORD, "1Password", { enabled: false }),
  ];
  const off = await render(PasswordManagerGroup);
  const masterOff = off.getByRole("switch", { name: "Use password managers", exact: true });
  await expect.element(masterOff).not.toBeChecked();

  await masterOff.click();
  expect(host.setEnabled).toHaveBeenCalledWith(BITWARDEN, true);
  expect(host.setEnabled).toHaveBeenCalledWith(ONE_PASSWORD, true);
});

test("cards have equal size for 1 to 6 managers, Add is last, and grid wraps at 520px", async () => {
  const wrapper = document.createElement("div");
  wrapper.style.width = "520px";
  document.body.appendChild(wrapper);
  try {
    for (const count of [1, 2, 3, 4, 5, 6]) {
      host.installed = MANAGERS.slice(0, count).map((manager) => view(manager.id, manager.name));
      const screen = await render(PasswordManagerGroup, { target: wrapper });
      const cards = Array.from(wrapper.querySelectorAll(".pm-card, .pm-add-card"));
      expect(cards).toHaveLength(count + 1);
      expect(cards[cards.length - 1]?.classList.contains("pm-add-card")).toBe(true);

      const first = rect(cards[0]!);
      expect(first.width).toBe(168);
      expect(first.height).toBe(184);
      for (const card of cards) {
        const box = rect(card);
        expect(box.width).toBe(first.width);
        expect(box.height).toBe(first.height);
      }
      if (count >= 3) {
        const rows = new Set(cards.map((card) => Math.round(rect(card).y)));
        expect(rows.size).toBeGreaterThanOrEqual(2);
      }
      await screen.unmount();
    }
  } finally {
    wrapper.remove();
  }
});

test("stable frame: adding or removing a manager does not move the master row or staying cards", async () => {
  const wrapper = document.createElement("div");
  wrapper.style.width = "760px";
  document.body.appendChild(wrapper);
  try {
    host.installed = [view(BITWARDEN, "Bitwarden"), view(ONE_PASSWORD, "1Password")];
    const first = await render(PasswordManagerGroup, { target: wrapper });
    const masterBefore = rect(
      first
        .getByRole("switch", { name: "Use password managers" })
        .element()
        .closest(".ui-settings-row")!,
    );
    const cardBefore = rect(wrapper.querySelector(".pm-card")!);
    await first.unmount();

    host.installed = [
      view(BITWARDEN, "Bitwarden"),
      view(ONE_PASSWORD, "1Password"),
      view(NORDPASS, "NordPass"),
    ];
    const added = await render(PasswordManagerGroup, { target: wrapper });
    expect(
      rect(
        added
          .getByRole("switch", { name: "Use password managers" })
          .element()
          .closest(".ui-settings-row")!,
      ),
    ).toEqual(masterBefore);
    expect(rect(wrapper.querySelector(".pm-card")!)).toEqual(cardBefore);
    await added.unmount();

    host.installed = [view(BITWARDEN, "Bitwarden")];
    const removed = await render(PasswordManagerGroup, { target: wrapper });
    expect(
      rect(
        removed
          .getByRole("switch", { name: "Use password managers" })
          .element()
          .closest(".ui-settings-row")!,
      ),
    ).toEqual(masterBefore);
    expect(rect(wrapper.querySelector(".pm-card")!)).toEqual(cardBefore);
    await removed.unmount();
  } finally {
    wrapper.remove();
  }
});

test("long German and Russian labels stay inside cards in dark and light themes", async () => {
  const wrapper = document.createElement("div");
  wrapper.style.width = "560px";
  document.body.appendChild(wrapper);
  try {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);
        host.installed = [
          view(
            BITWARDEN,
            locale === "de"
              ? "Passwortmanager mit sehr langem Namen"
              : "Менеджер паролей с очень длинным названием",
          ),
        ];
        const screen = await render(PasswordManagerGroup, { target: wrapper });
        const card = wrapper.querySelector(".pm-card")!;
        const cardBox = rect(card);
        expect(cardBox.width).toBe(168);
        expect(cardBox.height).toBe(184);

        const nameEl = card.querySelector(".pm-name") as HTMLElement;
        expect(rect(nameEl).width).toBeLessThanOrEqual(cardBox.width);
        expect(getComputedStyle(nameEl).textOverflow).toBe("ellipsis");

        const addCard = wrapper.querySelector(".pm-add-card")!;
        const addBox = rect(addCard);
        expect(addBox.width).toBe(168);
        expect(addBox.height).toBe(184);
        const addLabel = addCard.querySelector(".pm-add-label") as HTMLElement;
        expect(rect(addLabel).width).toBeLessThanOrEqual(addBox.width);
        expect(
          addLabel.scrollWidth <= addLabel.clientWidth ||
            getComputedStyle(addLabel).textOverflow === "ellipsis",
        ).toBe(true);

        // The wide row wraps its long title instead of growing past the page.
        const wrapperBox = rect(wrapper);
        const row = rect(wrapper.querySelector(".ui-settings-row")!);
        expect(row.x).toBeGreaterThanOrEqual(wrapperBox.x);
        expect(row.x + row.width).toBeLessThanOrEqual(wrapperBox.x + wrapperBox.width + 0.5);
        const grid = rect(wrapper.querySelector(".pm-grid")!);
        expect(grid.x + grid.width).toBeLessThanOrEqual(wrapperBox.x + wrapperBox.width + 0.5);
        await screen.unmount();
      }
    }
  } finally {
    wrapper.remove();
  }
});

test("keyboard only: Tab walks master, card and Add, Space switches, Escape returns to Add", async () => {
  host.installed = [view(BITWARDEN, "Bitwarden")];
  const screen = await render(PasswordManagerGroup);
  const root = screen.container;

  const master = screen.getByRole("switch", { name: "Use password managers", exact: true });
  const pin = screen.getByRole("button", { name: "Show the Bitwarden button in the sidebar" });
  const remove = screen.getByRole("button", { name: "Remove", exact: true });
  const use = screen.getByRole("switch", { name: "Use Bitwarden", exact: true });
  const addButton = screen.getByRole("button", { name: "Add a password manager" });

  const focused = () => {
    const active = document.activeElement as HTMLElement | null;
    expect(active).not.toBeNull();
    expect(root.contains(active)).toBe(true);
    expect(active!.matches(":focus-visible")).toBe(true);
    return active;
  };

  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(master.element());
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(pin.element());
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(remove.element());
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(use.element());
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(addButton.element());

  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(focused()).toBe(use.element());
  await userEvent.keyboard(" ");
  expect(host.setEnabled).toHaveBeenCalledWith(BITWARDEN, false);

  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(addButton.element());
  await userEvent.keyboard("{Enter}");
  await expect.element(screen.getByRole("menuitem", { name: "1Password" })).toBeVisible();
  await userEvent.keyboard("{ArrowDown}");
  expect(document.activeElement?.getAttribute("role")).toBe("menuitem");

  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(document.activeElement).toBe(addButton.element()));
  expect(host.openUrl).not.toHaveBeenCalled();
});
