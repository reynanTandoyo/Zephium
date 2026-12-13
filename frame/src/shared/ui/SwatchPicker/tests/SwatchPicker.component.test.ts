import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import SwatchPicker from "../SwatchPicker.svelte";

const colours = [
  { hex: "#d50000", name: "Tomato" },
  { hex: "#0b8043", name: "Basil" },
  { hex: "#3b6fd4", name: "Cobalt" },
];

const open = async (props: Partial<Parameters<typeof render<typeof SwatchPicker>>[1]> = {}) => {
  const onpick = vi.fn();
  const screen = await render(SwatchPicker, {
    colours,
    value: "#3b6fd4",
    label: "Colour",
    onpick,
    ...props,
  });
  await screen.getByRole("button", { name: "Colour", exact: true }).click();
  return { screen, onpick };
};

test("opening shows every name as a button and ticks the current colour", async () => {
  const { screen } = await open();
  for (const name of ["Tomato", "Basil", "Cobalt"])
    await expect.element(screen.getByRole("button", { name, exact: true })).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Cobalt", exact: true }))
    .toHaveAttribute("aria-pressed", "true");
  await expect
    .element(screen.getByRole("button", { name: "Basil", exact: true }))
    .toHaveAttribute("aria-pressed", "false");
});

test("picking another colour reports its hex and closes the panel", async () => {
  const { screen, onpick } = await open();
  await screen.getByRole("button", { name: "Basil", exact: true }).click();
  expect(onpick).toHaveBeenCalledWith("#0b8043");
  await expect
    .element(screen.getByRole("button", { name: "Colour", exact: true }))
    .toHaveAttribute("aria-expanded", "false");
});

test("arrow keys move between swatches", async () => {
  const { screen } = await open();
  screen.getByRole("button", { name: "Cobalt", exact: true }).element().focus();
  await userEvent.keyboard("{ArrowLeft}");
  await expect.element(screen.getByRole("button", { name: "Basil", exact: true })).toHaveFocus();
  await userEvent.keyboard("{ArrowLeft}");
  await expect.element(screen.getByRole("button", { name: "Tomato", exact: true })).toHaveFocus();
});

test("a colour outside the list shows as a pressed Custom swatch", async () => {
  const { screen } = await open({ value: "#123456" });
  await expect
    .element(screen.getByRole("button", { name: "Custom (#123456)", exact: true }).first())
    .toHaveAttribute("aria-pressed", "true");
});

test("Custom colour shows the form, and a saved colour is picked", async () => {
  const onadd = vi.fn(async () => null);
  const { screen, onpick } = await open({ onadd });
  expect(document.querySelector('input[type="color"]')).toBeNull();
  await screen.getByRole("button", { name: "Custom colour…" }).click();
  expect(document.querySelector('input[type="color"]')).not.toBeNull();
  await screen.getByRole("textbox", { name: "Name", exact: true }).fill("Sea");
  await screen.getByRole("button", { name: "Add colour", exact: true }).click();
  expect(onadd).toHaveBeenCalledWith("#3b6fd4", "Sea");
  expect(onpick).toHaveBeenCalledWith("#3b6fd4");
});

test("the open panel is opaque", async () => {
  await open();
  const panel = document.querySelector<HTMLElement>('.ui-disclosure-panel[data-open="true"]')!;
  await expect
    .poll(() => {
      const color = getComputedStyle(panel).backgroundColor;
      const alpha = /rgba\(.*,\s*([\d.]+)\)$/u.exec(color)?.[1];
      return alpha === undefined ? 1 : Number(alpha);
    })
    .toBe(1);
  expect(getComputedStyle(panel).backdropFilter).toBe("none");
  void page;
});
