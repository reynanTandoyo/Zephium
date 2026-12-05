import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import MailNoticeHost from "./MailNoticeHost.svelte";

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};
const settle = (ms = 250) => new Promise((done) => setTimeout(done, ms));
const column = () => document.getElementById("column")!;
const notice = () => document.querySelector<HTMLElement>("[role=alertdialog]")!;

afterEach(async () => {
  document.documentElement.dataset.theme = "";
  await applyLanguage("en");
});

function props() {
  return { app: "Claude Code", oncontinue: vi.fn(), oncancel: vi.fn(), open: true };
}

test("names the app, starts on Continue and both buttons call back", async () => {
  const p = props();
  render(MailNoticeHost, p);
  await settle();
  expect(notice().textContent).toContain("Claude Code");
  const continueButton = page.getByRole("button", { name: m.assist_mail_notice_continue() });
  await expect.element(continueButton).toHaveFocus();
  await continueButton.click();
  expect(p.oncontinue).toHaveBeenCalledOnce();
  await page.getByRole("button", { name: m.assist_mail_notice_cancel() }).click();
  expect(p.oncancel).toHaveBeenCalledOnce();
});

test("Escape cancels and does not reach the page", async () => {
  const p = props();
  const outer = vi.fn();
  document.addEventListener("keydown", outer);
  render(MailNoticeHost, p);
  await settle();
  await userEvent.keyboard("{Escape}");
  document.removeEventListener("keydown", outer);
  expect(p.oncancel).toHaveBeenCalledOnce();
  expect(p.oncontinue).not.toHaveBeenCalled();
  expect(outer).not.toHaveBeenCalled();
});

test("keyboard only: Tab and Shift+Tab stay on the card buttons, Enter and Space act", async () => {
  const p = props();
  render(MailNoticeHost, p);
  await settle();
  const cancel = page.getByRole("button", { name: m.assist_mail_notice_cancel() });
  await userEvent.tab();
  await expect.element(cancel).toHaveFocus();
  await userEvent.tab({ shift: true });
  await expect
    .element(page.getByRole("button", { name: m.assist_mail_notice_continue() }))
    .toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(p.oncontinue).toHaveBeenCalledOnce();
  await userEvent.tab();
  await userEvent.keyboard(" ");
  expect(p.oncancel).toHaveBeenCalledOnce();
  const focused = document.activeElement as HTMLElement;
  expect(notice().contains(focused)).toBe(true);
  expect(
    getComputedStyle(focused).outlineStyle !== "none" || focused.matches(":focus-visible"),
  ).toBe(true);
});

for (const theme of ["light", "dark"]) {
  for (const locale of ["en", "de", "ru"]) {
    test(`fits a 300px panel and moves nothing around it (${locale}, ${theme})`, async () => {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = theme;
      const p = props();
      render(MailNoticeHost, { ...p, open: false });
      const toggle = () => document.getElementById("trigger")!.click();
      await settle();
      const before = { column: rect(column()), above: rect(document.getElementById("above")!) };
      toggle();
      await settle();
      const during = { column: rect(column()), above: rect(document.getElementById("above")!) };
      expect(during).toEqual(before);
      const card = rect(notice());
      expect(card.width).toBeLessThanOrEqual(before.column.width);
      expect(card.x).toBeGreaterThanOrEqual(before.column.x);
      const el = notice();
      expect(el.scrollWidth).toBeLessThanOrEqual(el.clientWidth);
      for (const child of el.querySelectorAll("h4, p, button")) {
        const r = rect(child);
        expect(r.x + r.width).toBeLessThanOrEqual(card.x + card.width + 0.5);
        expect(r.x).toBeGreaterThanOrEqual(card.x - 0.5);
      }
      toggle();
      await settle();
      expect({ column: rect(column()), above: rect(document.getElementById("above")!) }).toEqual(
        before,
      );
    });
  }
}
