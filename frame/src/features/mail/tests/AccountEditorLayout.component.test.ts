import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import type { MailStore } from "$domain/mail";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailSettings from "../components/MailSettings.svelte";
import { accountSections } from "../lib/settings-sections.svelte";
import { account } from "./fixtures";

// The account's section starts closed (T-791): these tests look inside it.
beforeEach(() => accountSections.set(account.id, true));

afterEach(async () => {
  accountSections.reset();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};

const makeStore = (acct = account): MailStore =>
  ({
    accounts: [acct],
    updateAccount: vi.fn().mockResolvedValue(true),
    removeAccount: vi.fn().mockResolvedValue(true),
    moveAccount: vi.fn().mockResolvedValue(true),
    clearCache: vi.fn().mockResolvedValue(true),
  }) as unknown as MailStore;

test("colour field has a visible label and aligns with Display name in en, de, ru and both themes", async () => {
  await page.viewport(900, 900);
  render(MailSettings, { store: makeStore(), onadd: vi.fn() });
  await expect.element(page.getByText(account.email).first()).toBeVisible();

  for (const theme of ["dark", "light"] as const) {
    document.documentElement.dataset.theme = theme;
    for (const locale of ["en", "de", "ru"]) {
      await applyLanguage(locale);
      const grid = document.querySelector<HTMLElement>(".account .grid")!;
      const nameLabel = grid.querySelector<HTMLElement>("label")!;
      const colourLabel = grid.querySelector<HTMLElement>(".colour-label")!;
      const nameInput = grid.querySelector<HTMLInputElement>(
        "input[type='text'], input:not([type])",
      )!;
      const colourWell = grid.querySelector<HTMLElement>(".colour-field > :last-child")!;

      const gridBox = rect(grid);
      const nameLabelBox = rect(nameLabel);
      const colourLabelBox = rect(colourLabel);
      const nameInputBox = rect(nameInput);
      const colourWellBox = rect(colourWell);

      expect(
        Math.abs(nameLabelBox.y - colourLabelBox.y),
        `${theme}/${locale} label y`,
      ).toBeLessThanOrEqual(1);
      expect(
        Math.abs(nameInputBox.y - colourWellBox.y),
        `${theme}/${locale} control y`,
      ).toBeLessThanOrEqual(1);
      expect(
        Math.abs(nameInputBox.height - colourWellBox.height),
        `${theme}/${locale} control h`,
      ).toBeLessThanOrEqual(1);
      expect(colourWellBox.x + colourWellBox.width, `${theme}/${locale} right`).toBeLessThanOrEqual(
        gridBox.x + gridBox.width + 1,
      );

      nameInput.focus();
      expect(document.activeElement).toBe(nameInput);
      expect(rect(grid)).toEqual(gridBox);
    }
  }
});

test("display name shows derived placeholder when stored as email and never saves the raw address", async () => {
  const emailAsName = {
    ...account,
    email: "reynan.tandoyo@gmail.com",
    display_name: "reynan.tandoyo@gmail.com",
  };
  const store = makeStore(emailAsName);
  render(MailSettings, { store, onadd: vi.fn() });
  const input = page.getByLabelText("Display name");
  await expect.element(input).toHaveValue("");
  await expect.element(input).toHaveAttribute("placeholder", "Reynan Tandoyo");

  await input.fill("Reynan T.");
  await page.getByRole("button", { name: "Save" }).click();
  expect(store.updateAccount).toHaveBeenLastCalledWith(
    expect.objectContaining({ display_name: "Reynan T." }),
  );
});

test("clearing an existing display name saves the derived name instead of the raw address", async () => {
  const named = {
    ...account,
    email: "reynan.tandoyo@gmail.com",
    display_name: "Custom Name",
  };
  const store = makeStore(named);
  render(MailSettings, { store, onadd: vi.fn() });
  const input = page.getByLabelText("Display name");
  await expect.element(input).toHaveValue("Custom Name");

  await input.fill("");
  await page.getByRole("button", { name: "Save" }).click();
  expect(store.updateAccount).toHaveBeenLastCalledWith(
    expect.objectContaining({ display_name: "Reynan Tandoyo" }),
  );
});

test("embedded Settings > Mail and Mail mode settings show the same aligned card at sizes 12 and 18", async () => {
  await page.viewport(900, 900);
  const measureCard = async (embedded: boolean) => {
    const host = document.createElement("div");
    host.style.width = "640px";
    document.body.appendChild(host);
    render(MailSettings, {
      target: host,
      props: { store: makeStore(), embedded, onadd: vi.fn() },
    });
    await expect.element(page.getByText(account.email)).toBeVisible();
    const card = host.querySelector<HTMLElement>(".account")!;
    const grid = card.querySelector<HTMLElement>(".grid")!;
    const nameLabel = grid.querySelector<HTMLElement>("label")!;
    const colourLabel = grid.querySelector<HTMLElement>(".colour-label")!;
    const nameInput = grid.querySelector<HTMLInputElement>(
      "input[type='text'], input:not([type])",
    )!;
    const colourWell = grid.querySelector<HTMLElement>(".colour-field > :last-child")!;
    const cardBox = rect(card);
    expect(Math.abs(rect(nameLabel).y - rect(colourLabel).y)).toBeLessThanOrEqual(1);
    expect(Math.abs(rect(nameInput).y - rect(colourWell).y)).toBeLessThanOrEqual(1);
    expect(Math.abs(rect(nameInput).height - rect(colourWell).height)).toBeLessThanOrEqual(1);
    expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth + 1);
    host.remove();
    return cardBox.width;
  };

  for (const size of ["12", "18"]) {
    document.documentElement.dataset.fontSize = size;
    const embeddedWidth = await measureCard(true);
    const standaloneWidth = await measureCard(false);
    expect(Math.abs(embeddedWidth - standaloneWidth)).toBeLessThanOrEqual(64);
  }
  delete document.documentElement.dataset.fontSize;
});

test("the account colour is picked from named swatches, with no RGB field until asked (T-913)", async () => {
  await page.viewport(900, 900);
  const store = makeStore();
  render(MailSettings, { store, onadd: vi.fn() });
  await expect.element(page.getByText(account.email).first()).toBeVisible();
  expect(document.querySelector('input[type="color"]')).toBeNull();

  await page.getByRole("button", { name: "Colour", exact: true }).click();
  expect(document.querySelector('input[type="color"]')).toBeNull();
  await page.getByRole("button", { name: "Basil", exact: true }).click();
  await page.getByRole("button", { name: "Save" }).click();
  expect(store.updateAccount).toHaveBeenLastCalledWith(
    expect.objectContaining({ colour: "#0b8043" }),
  );
});
