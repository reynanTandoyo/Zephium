import { afterEach, expect, test } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import "$styles/global.css";
import { PASSWORD_MANAGERS } from "$domain/extensions";
import { chosen, reset } from "../lib/passwords.svelte";
import Passwords from "../components/steps/Passwords.svelte";

afterEach(reset);

const bitwarden = PASSWORD_MANAGERS[0].id;
const keepassxc = PASSWORD_MANAGERS[2].id;

test("offers every manager and None as one radio group", async () => {
  const screen = await render(Passwords);
  expect(screen.getByRole("radio").elements()).toHaveLength(12);
  await expect.element(screen.getByRole("radio", { name: "None" })).toBeVisible();
  await expect.element(screen.getByText(/store page so you can add it/u)).toBeVisible();
});

test("choosing a manager updates the choice and None clears it", async () => {
  const screen = await render(Passwords);
  await screen.getByRole("radio", { name: "Bitwarden" }).click();
  expect(chosen()).toBe(bitwarden);
  await expect
    .element(screen.getByRole("radio", { name: "Bitwarden" }))
    .toHaveAttribute("aria-checked", "true");
  await screen.getByRole("radio", { name: "None" }).click();
  expect(chosen()).toBeNull();
});

test("arrow keys move the choice and Space chooses", async () => {
  const screen = await render(Passwords);
  screen.getByRole("radio", { name: "Bitwarden" }).element().focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(chosen()).toBe(PASSWORD_MANAGERS[1].id);
  await userEvent.keyboard("{ArrowLeft}");
  expect(chosen()).toBe(bitwarden);
  screen.getByRole("radio", { name: "1Password" }).element().focus();
  await userEvent.keyboard(" ");
  expect(chosen()).toBe(PASSWORD_MANAGERS[1].id);
});

test("the KeePassXC note shows only for KeePassXC-Browser", async () => {
  const screen = await render(Passwords);
  const note = screen.getByText("KeePassXC cannot connect to its app on Windows yet.");
  await expect.element(note).not.toBeInTheDocument();
  await screen.getByRole("radio", { name: "KeePassXC-Browser" }).click();
  expect(chosen()).toBe(keepassxc);
  await expect.element(note).toBeVisible();
  await screen.getByRole("radio", { name: "Bitwarden" }).click();
  await expect.element(note).not.toBeInTheDocument();
});
