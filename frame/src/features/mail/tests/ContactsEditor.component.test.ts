import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import ContactsEditor from "../components/ContactsEditor.svelte";

// T-703: contacts saved by hand are listed, added, changed and removed, and
// saved only after Rust accepted the list.
const native = vi.hoisted(() => ({ list: vi.fn(), save: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mailSavedContacts: native.list, mailSetSavedContacts: native.save });
});

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

afterEach(() => {
  native.list.mockReset();
  native.save.mockReset();
});

test("saved contacts are listed, a new one is added and saved, one is removed", async () => {
  native.list.mockReturnValue(ok([{ name: "Ann", email: "ann@example.org" }]));
  native.save.mockReturnValue(ok(null));
  render(ContactsEditor);
  await expect.element(page.getByLabelText("Email address").first()).toHaveValue("ann@example.org");
  await page.getByRole("button", { name: "Add contact" }).click();
  const save = page.getByRole("button", { name: "Save contacts" });
  await expect.element(save).toBeDisabled();
  await page.getByLabelText("Email address").first().fill("bob");
  await expect.element(page.getByText("Enter a valid email address.")).toBeVisible();
  await page.getByLabelText("Email address").first().fill("bob@example.org");
  await page.getByLabelText("Name").first().fill("Bob");
  await save.click();
  expect(native.save).toHaveBeenCalledExactlyOnceWith([
    { name: "Bob", email: "bob@example.org" },
    { name: "Ann", email: "ann@example.org" },
  ]);
  await expect.element(page.getByText("Saved", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Remove contact ann@example.org" }).click();
  await expect.element(page.getByLabelText("Email address")).toHaveValue("bob@example.org");
});

test("a second entry with the same address cannot be saved", async () => {
  native.list.mockReturnValue(ok([{ name: null, email: "ann@example.org" }]));
  render(ContactsEditor);
  await expect.element(page.getByLabelText("Email address").first()).toHaveValue("ann@example.org");
  await page.getByRole("button", { name: "Add contact" }).click();
  await page.getByLabelText("Email address").first().fill("ANN@example.org");
  // The new entry is on top, so the older one below it is the twin.
  await expect.element(page.getByText("This address is already in the list.")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Save contacts" })).toBeDisabled();
});
