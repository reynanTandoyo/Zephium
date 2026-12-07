import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page as browser, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import type { SitePage } from "../lib/address-model";
import SiteDetailsBody from "../components/SiteDetailsBody.svelte";
import SiteManagerChoice from "../components/SiteManagerChoice.svelte";

const BITWARDEN = "nngceckbapebfimnlniiiahkandclblb";
const ONE_PASSWORD = "aeblfdkhhhdcdjpifhhbdiojplfjncoa";
const ROW_HEIGHT = 36;

const choice = vi.hoisted(() => ({
  managers: [] as Array<{ id: string; name: string }>,
  preferred: {} as Record<string, string>,
  available: true,
  setPreferred: vi.fn(),
}));

vi.mock("$domain/webext", () => ({
  webext: {
    managerChoices: () => choice.managers,
    managerChoiceAvailable: () => choice.available,
    preferredFor: (host: string) => choice.preferred[host] ?? null,
    setPreferred: choice.setPreferred,
  },
}));

const sitePage = {
  url: "https://example.com/login",
  security: "secure",
  warning: null,
  capture: null,
  privateWindow: false,
  zoom: null,
  standardZoom: 100,
} as unknown as SitePage;

beforeEach(() => {
  choice.managers = [
    { id: BITWARDEN, name: "Bitwarden" },
    { id: ONE_PASSWORD, name: "1Password" },
  ];
  choice.preferred = {};
  choice.available = true;
  choice.setPreferred.mockReset().mockResolvedValue(undefined);
  document.documentElement.dataset.theme = "light";
});

afterEach(async () => {
  document.body.innerHTML = "";
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

function mount() {
  document.body.innerHTML = "";
  // Closed, so the permission section reads nothing from the desktop.
  render(SiteDetailsBody, {
    props: { page: sitePage, open: false, manager: SiteManagerChoice },
  });
  return document.querySelector<HTMLElement>(".details")!;
}

function rect(element: Element) {
  const box = element.getBoundingClientRect();
  return { x: box.x, y: box.y, width: box.width, height: box.height };
}

test("is hidden with fewer than two password managers", () => {
  choice.managers = [{ id: BITWARDEN, name: "Bitwarden" }];
  mount();
  expect(document.querySelector('[data-testid="site-manager"]')).toBeNull();
});

test("the panel alone has no row: the choice arrives as its own lazy component", () => {
  document.body.innerHTML = "";
  render(SiteDetailsBody, { props: { page: sitePage, open: false } });
  expect(document.querySelector('[data-testid="site-manager"]')).toBeNull();
});

test("is hidden where the desktop does not store the choice", () => {
  choice.available = false;
  mount();
  expect(document.querySelector('[data-testid="site-manager"]')).toBeNull();
});

test("shows the stored choice for the page's host", () => {
  choice.preferred = { "example.com": ONE_PASSWORD };
  mount();
  const row = document.querySelector<HTMLElement>('[data-testid="site-manager"]')!;
  expect(row.textContent).toContain(m.address_site_manager());
  expect(row.textContent).toContain("1Password");
});

test("changing the manager calls setPreferred with the host", async () => {
  mount();
  await browser.getByRole("button", { name: m.address_site_manager(), exact: true }).click();
  await browser.getByRole("option", { name: "Bitwarden" }).click();
  expect(choice.setPreferred).toHaveBeenCalledWith("example.com", BITWARDEN);
});

test("no preference calls setPreferred with null", async () => {
  choice.preferred = { "example.com": BITWARDEN };
  mount();
  await browser.getByRole("button", { name: m.address_site_manager(), exact: true }).click();
  await browser.getByRole("option", { name: m.address_site_manager_none() }).click();
  expect(choice.setPreferred).toHaveBeenCalledWith("example.com", null);
});

test("the row takes only its own height and moves nothing above it", () => {
  choice.managers = [{ id: BITWARDEN, name: "Bitwarden" }];
  const without = rect(mount());
  choice.managers = [
    { id: BITWARDEN, name: "Bitwarden" },
    { id: ONE_PASSWORD, name: "1Password" },
  ];
  const withRow = rect(mount());
  expect(withRow.x).toBe(without.x);
  expect(withRow.y).toBe(without.y);
  expect(withRow.width).toBe(without.width);
  // The row's own height plus the list's gap between children, and nothing else.
  const grown = withRow.height - without.height;
  expect(grown).toBeGreaterThanOrEqual(ROW_HEIGHT);
  expect(grown).toBeLessThanOrEqual(ROW_HEIGHT + 4);
});

for (const locale of ["de", "ru"] as const) {
  test(`long ${locale} text stays inside the menu`, async () => {
    await applyLanguage(locale);
    const details = rect(mount());
    const row = document.querySelector<HTMLElement>('[data-testid="site-manager"]')!;
    const label = row.querySelector<HTMLElement>(".label")!;
    expect(rect(row).x + rect(row).width).toBeLessThanOrEqual(details.x + details.width + 1);
    expect(rect(label).x + rect(label).width).toBeLessThanOrEqual(details.x + details.width + 1);
  });
}

for (const theme of ["dark", "light"] as const) {
  test(`renders in the ${theme} theme`, () => {
    document.documentElement.dataset.theme = theme;
    choice.preferred = { "example.com": BITWARDEN };
    mount();
    const row = document.querySelector<HTMLElement>('[data-testid="site-manager"]')!;
    expect(getComputedStyle(row).color).not.toBe("");
    expect(rect(row).height).toBe(ROW_HEIGHT);
  });
}

test("the manager is chosen with the keyboard alone", async () => {
  mount();
  const trigger = browser.getByRole("button", { name: m.address_site_manager(), exact: true });
  await trigger.click();
  await userEvent.keyboard("{Escape}");
  const element = document.querySelector<HTMLElement>(
    `[aria-label="${m.address_site_manager()}"]`,
  )!;
  element.focus();
  await userEvent.keyboard("{Enter}");
  await browser.getByRole("option", { name: "1Password" }).click();
  expect(choice.setPreferred).toHaveBeenCalledWith("example.com", ONE_PASSWORD);
});
