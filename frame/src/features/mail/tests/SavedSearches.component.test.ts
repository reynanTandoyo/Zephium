import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import type { MailSavedSearchV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import { account, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  search: vi.fn(),
  saved: vi.fn(),
  setSaved: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailSearch: native.search,
    mailSavedSearches: native.saved,
    mailSetSavedSearches: native.setSaved,
  });
});

afterEach(() => {
  for (const mock of Object.values(native)) mock.mockReset();
  disposeAllMailStores();
});

const flagged = { seen: true, flagged: true, answered: false, draft: false, deleted: false };

function start(saved: MailSavedSearchV1[] = []) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(
    pageOf([
      message(1, { subject: "Plain one" }),
      message(2, { subject: "Flagged one", flags: flagged }),
    ]),
  );
  native.search.mockResolvedValue(ok([message(5, { subject: "Invoice" })]));
  native.saved.mockResolvedValue(ok(saved));
  native.setSaved.mockResolvedValue(ok(null));
  render(MailPage);
}

const folderButton = (name: string) =>
  page.getByRole("navigation", { name: "Folders" }).getByRole("button", { name, exact: true });

test("a filter is saved as a folder that opens with the filter applied", async () => {
  start();
  await expect.element(page.getByText("Plain one")).toBeVisible();
  const save = page.getByRole("button", { name: "Save search as a folder" });
  // Nothing chosen yet: nothing to save, but the button holds its place.
  await expect.element(save).toBeDisabled();
  await page.getByRole("button", { name: "Flagged", exact: true }).click();
  await expect.element(page.getByText("Plain one")).not.toBeInTheDocument();
  await save.click();
  const name = page
    .getByRole("dialog", { name: "Name of the saved search" })
    .getByRole("textbox", { name: "Folder name" });
  await expect.element(name).toHaveValue("Flagged");
  await name.fill("Important");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await vi.waitFor(() => expect(native.setSaved).toHaveBeenCalledOnce());
  const [list] = native.setSaved.mock.calls[0]! as [MailSavedSearchV1[]];
  expect(list).toEqual([
    expect.objectContaining({ name: "Important", query: "", filter: "flagged", everywhere: false }),
  ]);
  // It is the open view now, named in the heading.
  await expect.element(folderButton("Important")).toHaveAttribute("aria-current", "page");
  await expect.element(page.getByRole("heading", { name: "Important" })).toBeVisible();
  // Another folder leaves it and its filter; opening it again applies the filter.
  await page
    .getByRole("navigation", { name: "Folders" })
    .getByRole("button", { name: /^All inboxes/u })
    .click();
  await expect.element(page.getByText("Plain one")).toBeVisible();
  await folderButton("Important").click();
  await expect.element(page.getByText("Flagged one")).toBeVisible();
  await expect.element(page.getByText("Plain one")).not.toBeInTheDocument();
});

test("a saved query runs again when opened and can be removed from its menu", async () => {
  start([{ id: "s-1", name: "Invoices", query: "invoice", filter: "all", everywhere: false }]);
  await folderButton("Invoices").click();
  await expect.element(page.getByText("Invoice", { exact: true })).toBeVisible();
  expect(native.search).toHaveBeenCalledWith(account.id, "INBOX", "invoice");
  await expect.element(page.getByRole("searchbox")).toHaveValue("invoice");
  // Saved already: nothing more to save.
  await expect
    .element(page.getByRole("button", { name: "Save search as a folder" }))
    .toBeDisabled();
  folderButton("Invoices")
    .element()
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 40 }));
  await page.getByRole("menuitem", { name: "Remove saved search" }).click();
  await vi.waitFor(() => expect(native.setSaved).toHaveBeenCalledWith([]));
  await expect.element(folderButton("Invoices")).not.toBeInTheDocument();
  await expect
    .element(
      page
        .getByRole("navigation", { name: "Folders" })
        .getByRole("button", { name: /^All inboxes/u }),
    )
    .toHaveAttribute("aria-current", "page");
});

test("a refused save keeps the prompt open with the reason", async () => {
  start();
  await expect.element(page.getByText("Plain one")).toBeVisible();
  native.setSaved.mockResolvedValue(failed("too_large"));
  await page.getByRole("button", { name: "Unread", exact: true }).click();
  await page.getByRole("button", { name: "Save search as a folder" }).click();
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.setSaved).toHaveBeenCalledOnce());
  await expect
    .element(
      page
        .getByRole("dialog", { name: "Name of the saved search" })
        .getByRole("textbox", { name: "Folder name" }),
    )
    .toBeVisible();
  await expect
    .element(page.getByRole("navigation", { name: "Folders" }))
    .not.toHaveTextContent("Unread");
});
