import { expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import ColourForm from "../ColourForm.svelte";

const open = async (props: Partial<Parameters<typeof render<typeof ColourForm>>[1]> = {}) => {
  const onsubmit = vi.fn(async () => null);
  const oncancel = vi.fn();
  const screen = await render(ColourForm, {
    submitLabel: "Add colour",
    onsubmit,
    oncancel,
    ...props,
  });
  return { screen, onsubmit, oncancel };
};

test("a name and the submit button hand the colour and the trimmed name to the caller", async () => {
  const { screen, onsubmit } = await open({ hex: "#1188aa" });
  const name = screen.getByRole("textbox", { name: "Name", exact: true });
  await expect.element(name).toHaveFocus();
  await userEvent.fill(name, "  Sea  ");
  await userEvent.click(screen.getByRole("button", { name: "Add colour", exact: true }));
  expect(onsubmit).toHaveBeenCalledWith("#1188aa", "Sea");
});

test("a refusal is said in words as an alert", async () => {
  const { screen } = await open({ onsubmit: vi.fn(async () => "duplicate" as const) });
  await userEvent.fill(screen.getByRole("textbox", { name: "Name", exact: true }), "Sea");
  await userEvent.click(screen.getByRole("button", { name: "Add colour", exact: true }));
  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent("This colour is already in your palette.");
});

test("renaming hides the colour well", async () => {
  const { screen } = await open({ nameOnly: true, name: "Sea", submitLabel: "Save" });
  expect(screen.container.querySelector('input[type="color"]')).toBeNull();
  await expect
    .element(screen.getByRole("textbox", { name: "Name", exact: true }))
    .toHaveValue("Sea");
});

test("the colour well shows when a new colour is added", async () => {
  const { screen } = await open();
  expect(screen.container.querySelector('input[type="color"]')).not.toBeNull();
});

test("Cancel calls oncancel", async () => {
  const { screen, oncancel } = await open();
  await userEvent.click(screen.getByRole("button", { name: "Cancel", exact: true }));
  expect(oncancel).toHaveBeenCalledOnce();
});
