import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { CalendarAccountV1 } from "$shared/ipc/bindings";

// T-779: a CalDAV account signs in again with a new password. The accounts
// panel replaces it in place; the calendar list's "Sign in again" opens the
// panel with that field focused. The password leaves the field before the
// call, and "saved" shows only after native code says the server accepted.
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const caldav: CalendarAccountV1 = {
  id: "dav1",
  kind: "caldav",
  name: "Office",
  server_url: "https://dav.example.test/",
  username: "me",
  oauth: null,
};
const feed: CalendarAccountV1 = {
  id: "feed1",
  kind: "subscription",
  name: "Holidays",
  server_url: "https://example.org/holidays.ics",
  username: null,
  oauth: null,
};

const store = vi.hoisted(() => ({ update: vi.fn() }));
vi.mock("$domain/calendar", async (importOriginal) => {
  const actual = await importOriginal<typeof import("$domain/calendar")>();
  return {
    ...actual,
    calendar: {
      accounts: () => [caldav, feed],
      busy: () => null,
      updateCaldavPassword: store.update,
      removeAccount: vi.fn(async () => ({ ok: true, value: null })),
    },
  };
});

import { calendarPasswordRequest } from "$domain/calendar";
import AccountsPanel from "../components/AccountsPanel.svelte";

afterEach(() => {
  store.update.mockReset();
  calendarPasswordRequest.take(caldav.id);
  document.body.innerHTML = "";
});

const changeButton = () => page.getByRole("button", { name: "Change password for Office" });
// A row's actions are inside it (T-1527).
const openRow = (name: string) => page.getByRole("button", { name: new RegExp(`^${name}`, "u") });
const field = () => page.getByLabelText("New password", { exact: true });
const saveButton = () => page.getByRole("button", { name: "Save password" });

test("only a CalDAV account offers a new password, and it is saved through native code", async () => {
  store.update.mockResolvedValue({ ok: true, value: caldav });
  render(AccountsPanel, {});
  await openRow("Holidays").click();
  await expect.element(page.getByRole("button", { name: "Remove" })).toBeVisible();
  expect(
    page.getByRole("button", { name: "Change password for Holidays" }).elements(),
  ).toHaveLength(0);
  await openRow("Office").click();
  await changeButton().click();
  await expect.element(field()).toHaveFocus();
  await expect.element(saveButton()).toBeDisabled();
  await field().fill("new secret");
  await saveButton().click();
  expect(store.update).toHaveBeenCalledExactlyOnceWith("dav1", "new secret");
  await expect.element(page.getByRole("status")).toHaveTextContent(/Password saved/u);
  await expect.element(field()).not.toBeInTheDocument();
});

test("a refused password says why, stays unsaved and leaves the field empty", async () => {
  store.update.mockResolvedValue({ ok: false, error: "unauthorized" });
  render(AccountsPanel, {});
  await openRow("Office").click();
  await changeButton().click();
  await field().fill("wrong");
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(page.getByText(/Password saved/u).elements()).toHaveLength(0);
  await expect.element(field()).toHaveValue("");
  await expect.element(field()).toBeVisible();
});

test("Escape closes the field without saving", async () => {
  render(AccountsPanel, {});
  await openRow("Office").click();
  await changeButton().click();
  await field().fill("typed");
  await userEvent.keyboard("{Escape}");
  await expect.element(field()).not.toBeInTheDocument();
  expect(store.update).not.toHaveBeenCalled();
  await expect.element(changeButton()).toBeVisible();
});

test("the calendar list's Sign in again opens the panel with the field focused", async () => {
  calendarPasswordRequest.ask(caldav.id);
  render(AccountsPanel, {});
  await expect.element(field()).toHaveFocus();
  expect(calendarPasswordRequest.current()).toBeNull();
});
