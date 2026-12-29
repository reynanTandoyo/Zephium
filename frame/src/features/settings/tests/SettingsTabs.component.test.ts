import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import * as state from "../lib/settings-state.svelte";
import Settings from "../components/Settings.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

afterEach(() => state.select("general"));

const tab = (name: string) => page.getByRole("radio", { name, exact: true });

test("a page with parts shows them as tabs; a change swaps only what is below (T-1212)", async () => {
  await page.viewport(1000, 800);
  state.select("tabs");
  const screen = await render(Settings);
  const heading = screen.container.querySelector<HTMLElement>("h1")!;
  await expect.element(tab("Tabs")).toBeChecked();
  await expect.element(page.getByText("Opening", { exact: true })).toBeVisible();
  const before = heading.getBoundingClientRect();
  const strip = screen.container.querySelector(".settings-tabs")!.getBoundingClientRect();

  await tab("New Tab").click();
  await expect.element(tab("New Tab")).toBeChecked();
  expect(state.section()).toBe("newtab");
  // The same title and tabs stay where they are, and so does the focus.
  expect(screen.container.querySelector("h1")).toBe(heading);
  expect(heading.getBoundingClientRect()).toEqual(before);
  expect(screen.container.querySelector(".settings-tabs")!.getBoundingClientRect()).toEqual(strip);
  await expect.element(tab("New Tab")).toHaveFocus();
  await userEvent.keyboard("{ArrowLeft}");
  await expect.element(tab("Tabs")).toHaveFocus();
  expect(state.section()).toBe("tabs");
});

test("an old link opens its tab, and a page of one part has no tabs", async () => {
  await page.viewport(1000, 800);
  state.handleNativeSection("settings.section.colours");
  const screen = await render(Settings);
  await expect.element(page.getByRole("heading", { level: 1 })).toHaveTextContent("Appearance");
  await expect.element(tab("Colours")).toBeChecked();
  state.select("performance");
  await expect.element(page.getByRole("heading", { level: 1 })).toHaveTextContent("Performance");
  expect(screen.container.querySelector(".settings-tabs")).toBeNull();
});

test("a search result names its page and tab and opens it", async () => {
  await page.viewport(1000, 800);
  await render(Settings);
  state.setQuery("bitwarden");
  await expect
    .element(page.getByRole("button", { name: /Passwords and extensions/u }).first())
    .toBeVisible();
  state.setQuery("pgp");
  const result = page.getByRole("button", { name: /Mail · Encryption/u }).first();
  await result.click();
  await expect.element(page.getByRole("heading", { level: 1 })).toHaveTextContent("Mail");
  await expect.element(tab("Encryption")).toBeChecked();
});

test("the Accounts tabs keep their place in a narrow window (T-1555)", async () => {
  await page.viewport(640, 800);
  state.select("accounts");
  const screen = await render(Settings);
  await expect.element(tab("Accounts")).toBeChecked();
  const top = () => screen.container.querySelector(".settings-tabs")!.getBoundingClientRect().top;
  // The page slides in when it opens; its places count from then on.
  await Promise.all(document.getAnimations().map((animation) => animation.finished));
  const before = top();
  for (const name of ["Mailboxes", "Calendars", "Accounts"]) {
    await tab(name).click();
    await expect.element(tab(name)).toBeChecked();
    expect(top(), name).toBe(before);
  }
});
