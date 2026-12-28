import { createRawSnippet } from "svelte";
import { expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import AccountRow from "../components/AccountRow.svelte";
import AddAccountRow from "../components/AddAccountRow.svelte";

const rows = () => [...document.querySelectorAll<HTMLElement>(".account-row")];

test("a row without expanded has no aria-expanded, and a click anywhere in it selects the account", async () => {
  const onselect = vi.fn();
  render(AccountRow, { kind: "google", title: "me@gmail.com", meta: "Google", onselect });
  const button = page.getByRole("button", { name: "me@gmail.com" });
  await expect.element(button).toBeVisible();
  expect(button.element().getAttribute("aria-expanded")).toBeNull();

  // The padding at the top-left corner, and the chevron area at the end of the row.
  const row = rows()[0]!;
  const { width, height } = row.getBoundingClientRect();
  await userEvent.click(row, { position: { x: 3, y: 3 } });
  await userEvent.click(row, { position: { x: width - 4, y: height / 2 } });
  expect(onselect).toHaveBeenCalledTimes(2);
});

test("with expanded the row reports whether its panel is open, and names the panel", async () => {
  render(AccountRow, {
    kind: "imap",
    title: "me@company.example",
    meta: "IMAP",
    expanded: false,
    controls: "account-panel",
    onselect: vi.fn(),
  });
  const button = page.getByRole("button", { name: "me@company.example" });
  await expect.element(button).toHaveAttribute("aria-expanded", "false");
  await expect.element(button).toHaveAttribute("aria-controls", "account-panel");
});

test("a button passed as the aside is clicked on its own and does not select the account", async () => {
  const onselect = vi.fn();
  const onremove = vi.fn();
  render(AccountRow, {
    kind: "google",
    title: "me@gmail.com",
    meta: "Google",
    onselect,
    aside: createRawSnippet(() => ({
      render: () => '<button type="button">Remove</button>',
    })),
  });
  const remove = page.getByRole("button", { name: "Remove" });
  await expect.element(remove).toBeVisible();
  remove.element().addEventListener("click", onremove);
  await remove.click();
  expect(onremove).toHaveBeenCalledOnce();
  expect(onselect).not.toHaveBeenCalled();
});

test("a row with an account colour and a row without one have the same height", async () => {
  render(AccountRow, {
    kind: "google",
    title: "me@gmail.com",
    meta: "Google",
    colour: "#3366cc",
    onselect: vi.fn(),
  });
  render(AccountRow, { kind: "google", title: "me@gmail.com", meta: "Google", onselect: vi.fn() });
  await expect.element(page.getByRole("button", { name: "me@gmail.com" }).first()).toBeVisible();
  const [coloured, plain] = rows();
  expect(coloured!.querySelectorAll(".dot")).toHaveLength(1);
  expect(plain!.querySelectorAll(".dot")).toHaveLength(0);
  expect(coloured!.getBoundingClientRect().height).toBe(plain!.getBoundingClientRect().height);
});

test("the add row calls onclick", async () => {
  const onclick = vi.fn();
  render(AddAccountRow, { label: "Add account", onclick });
  await page.getByRole("button", { name: "Add account" }).click();
  expect(onclick).toHaveBeenCalledOnce();
});
