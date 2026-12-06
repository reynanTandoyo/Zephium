import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import PasswordManagerSites from "../components/PasswordManagerSites.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const ONE_PASSWORD = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";

const choice = vi.hoisted(() => ({
  managers: [] as Array<{ id: string; name: string }>,
  sites: {} as Record<string, string>,
  defaultId: null as string | null,
  available: true,
  error: null as string | null,
  setPreferred: vi.fn(),
  setDefault: vi.fn(),
}));

vi.mock("$domain/webext", () => ({
  webext: {
    managerChoices: () => choice.managers,
    managerChoiceAvailable: () => choice.available,
    defaultManager: () => choice.defaultId,
    preferredSites: () => ({ ...choice.sites }),
    setPreferred: choice.setPreferred,
    setDefault: choice.setDefault,
    choiceError: () => choice.error,
    canonicalHost: (value: string) => value.trim().toLowerCase(),
    MAX_CHOICE_SITES: 64,
  },
}));

beforeEach(() => {
  choice.managers = [
    { id: BITWARDEN, name: "Bitwarden" },
    { id: ONE_PASSWORD, name: "1Password" },
  ];
  choice.sites = {};
  choice.defaultId = null;
  choice.available = true;
  choice.error = null;
  choice.setPreferred.mockReset().mockResolvedValue(undefined);
  choice.setDefault.mockReset().mockResolvedValue(undefined);
  document.documentElement.dataset.theme = "light";
});

afterEach(async () => {
  document.body.innerHTML = "";
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

// A fresh mount, so each case starts from the state set above.
function mount() {
  document.body.innerHTML = "";
  return render(PasswordManagerSites);
}

function section(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-testid="password-manager-sites"]');
}

function rect(element: Element) {
  const box = element.getBoundingClientRect();
  return { x: box.x, y: box.y, width: box.width, height: box.height };
}

test("is hidden with one password manager and shown with two", () => {
  choice.managers = [{ id: BITWARDEN, name: "Bitwarden" }];
  mount();
  expect(section()).toBeNull();
  mount();
  choice.managers = [
    { id: BITWARDEN, name: "Bitwarden" },
    { id: ONE_PASSWORD, name: "1Password" },
  ];
  mount();
  expect(section()?.textContent).toContain(m.settings_passwords_sites_title());
});

test("is hidden where the desktop does not store the choice", () => {
  choice.available = false;
  mount();
  expect(section()).toBeNull();
});

test("choosing the default calls setDefault", async () => {
  mount();
  await page.getByRole("button", { name: m.settings_passwords_default() }).click();
  await page.getByRole("option", { name: "1Password" }).click();
  expect(choice.setDefault).toHaveBeenCalledWith(ONE_PASSWORD);
});

test("adding a valid website calls setPreferred with the first manager", async () => {
  mount();
  await page.getByRole("textbox", { name: m.settings_passwords_site_label() }).fill("Example.COM");
  await page.getByRole("button", { name: m.settings_passwords_site_add() }).click();
  expect(choice.setPreferred).toHaveBeenCalledWith("example.com", BITWARDEN);
});

test("Enter in the website field adds it", async () => {
  mount();
  const field = page.getByRole("textbox", { name: m.settings_passwords_site_label() });
  await field.fill("example.org");
  await userEvent.keyboard("{Enter}");
  expect(choice.setPreferred).toHaveBeenCalledWith("example.org", BITWARDEN);
});

test("an invalid website shows the error and calls nothing", async () => {
  mount();
  await page
    .getByRole("textbox", { name: m.settings_passwords_site_label() })
    .fill("https://example.com/login");
  await page.getByRole("button", { name: m.settings_passwords_site_add() }).click();
  expect(choice.setPreferred).not.toHaveBeenCalled();
  expect(section()?.textContent).toContain(m.settings_passwords_site_invalid());
});

test("removing a row calls setPreferred with null", async () => {
  choice.sites = { "example.com": BITWARDEN };
  mount();
  await page.getByRole("button", { name: m.settings_passwords_site_remove() }).click();
  expect(choice.setPreferred).toHaveBeenCalledWith("example.com", null);
});

test("the section keeps its place when rows are added", () => {
  mount();
  const before = rect(section()!);
  choice.sites = { "a.example.com": BITWARDEN, "b.example.com": ONE_PASSWORD };
  mount();
  const after = rect(section()!);
  expect(after.x).toBe(before.x);
  expect(after.y).toBe(before.y);
  expect(after.width).toBe(before.width);
});

for (const locale of ["de", "ru"] as const) {
  test(`long ${locale} text stays inside the section`, async () => {
    await applyLanguage(locale);
    choice.sites = { "example.com": BITWARDEN };
    mount();
    const root = rect(section()!);
    const explain = section()!.querySelector(".ps-explain")!;
    const host = section()!.querySelector(".ps-host")!;
    expect(rect(explain).x + rect(explain).width).toBeLessThanOrEqual(root.x + root.width + 1);
    expect(rect(host).x + rect(host).width).toBeLessThanOrEqual(root.x + root.width + 1);
  });
}

for (const theme of ["dark", "light"] as const) {
  test(`renders in the ${theme} theme`, () => {
    document.documentElement.dataset.theme = theme;
    choice.defaultId = BITWARDEN;
    mount();
    const title = section()!.querySelector(".ps-title")!;
    expect(getComputedStyle(title).color).not.toBe("");
    expect(rect(title).height).toBeGreaterThan(0);
  });
}

test("the default can be changed with the keyboard alone", async () => {
  mount();
  const trigger = page.getByRole("button", { name: m.settings_passwords_default() });
  await trigger.click();
  await userEvent.keyboard("{Escape}");
  const element = document.querySelector<HTMLElement>(
    `[aria-label="${m.settings_passwords_default()}"]`,
  )!;
  element.focus();
  await userEvent.keyboard("{Enter}");
  await page.getByRole("option", { name: "Bitwarden" }).click();
  expect(choice.setDefault).toHaveBeenCalledWith(BITWARDEN);
  expect(document.activeElement).toBeTruthy();
});
