// T-765: a draft opens in the compose pane on click (T-743) and can still be
// deleted from the Drafts list, like any other message.
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import MailPage from "../components/MailPage.svelte";
import { account, body, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  del: vi.fn(),
  saveDraft: vi.fn(),
  deleteDraft: vi.fn(),
  contacts: vi.fn(),
  settingGet: vi.fn(),
  keymap: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailDelete: native.del,
    mailSaveDraft: native.saveDraft,
    mailDeleteDraft: native.deleteDraft,
    mailContacts: native.contacts,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

const drafts: MailFolderV1 = { ...folders[1]!, path: "Drafts", name: "Drafts", role: "drafts" };
const draft = message(5, { message_id: "<d5@example.com>", subject: "Plan" });

beforeEach(async () => {
  // Wide enough for the list and the compose pane side by side: below 900px
  // the open pane takes the whole page and the list's rows are hidden.
  await page.viewport(1280, 800);
  preferences.dispose();
  native.settingGet.mockImplementation(async () => null);
  native.keymap.mockResolvedValue([]);
  await preferences.init();
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok([...folders, drafts]));
  native.messages.mockImplementation(async (_account: string, path: string) =>
    pageOf(path === "Drafts" ? [draft] : [message(1)]),
  );
  native.message.mockResolvedValue(ok(body(draft, { text: "Draft text" })));
  native.setFlags.mockResolvedValue(ok(null));
  native.contacts.mockResolvedValue(ok([]));
  native.del.mockResolvedValue(ok(null));
});

afterEach(() => {
  disposeAllMailStores();
  for (const mock of Object.values(native)) mock.mockReset();
  preferences.dispose();
});

const draftRow = () =>
  [...document.querySelectorAll<HTMLElement>("button.row")].find(
    (row) => row.querySelector(".subject")?.textContent?.trim() === "Plan",
  ) ?? null;
const composePane = () => document.querySelector("section.compose");
const toolbarDelete = () =>
  page
    .getByRole("toolbar", { name: m.mail_actions() })
    .getByRole("button", { name: m.mail_action_delete(), exact: true });

/** Opens Drafts and clicks the draft: it opens in the compose pane. */
async function openDraft() {
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const folder = [...document.querySelectorAll<HTMLElement>("nav button.folder")].find(
    (el) => el.querySelector(".name")?.textContent?.trim() === "Drafts",
  )!;
  folder.click();
  await vi.waitFor(() => expect(draftRow()).not.toBeNull());
  await userEvent.click(draftRow()!);
  await vi.waitFor(() => expect(composePane()).not.toBeNull());
  expect(native.message).toHaveBeenCalledWith("acc-1", "Drafts", 5);
}

test("a draft opened in compose can be deleted with the toolbar's Delete (T-765)", async () => {
  await openDraft();
  await expect.element(toolbarDelete()).toBeEnabled();
  await toolbarDelete().click();
  await vi.waitFor(() =>
    expect(native.del).toHaveBeenCalledExactlyOnceWith("acc-1", "Drafts", [5], false),
  );
  // The draft leaves the list and its pane closes without storing it again.
  await vi.waitFor(() => expect(draftRow()).toBeNull());
  await vi.waitFor(() => expect(composePane()).toBeNull());
  expect(native.saveDraft).not.toHaveBeenCalled();
  expect(native.deleteDraft).not.toHaveBeenCalled();
});

test("the Delete key on the draft's row deletes it while it is open in compose (T-765)", async () => {
  await openDraft();
  const row = draftRow()!;
  row.focus();
  expect(document.activeElement).toBe(row);
  await userEvent.keyboard("{Delete}");
  await vi.waitFor(() =>
    expect(native.del).toHaveBeenCalledExactlyOnceWith("acc-1", "Drafts", [5], false),
  );
  await vi.waitFor(() => expect(composePane()).toBeNull());
});

test("the message menu's Delete deletes the draft open in compose (T-765)", async () => {
  await openDraft();
  const row = draftRow()!;
  row.focus();
  row.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 220,
      clientY: 180,
      detail: 1,
    }),
  );
  const menu = page.getByRole("menu", { name: m.mail_actions() });
  await expect.element(menu).toBeVisible();
  await page.getByRole("menuitem", { name: m.mail_action_delete(), exact: true }).click();
  await vi.waitFor(() =>
    expect(native.del).toHaveBeenCalledExactlyOnceWith("acc-1", "Drafts", [5], false),
  );
  await vi.waitFor(() => expect(composePane()).toBeNull());
});

test("Delete typed in the draft's fields edits the text and deletes nothing (T-765)", async () => {
  await openDraft();
  const subject = page.getByLabelText(m.mail_compose_subject());
  await subject.click();
  await userEvent.keyboard("{End}{Backspace}{Delete}");
  expect(native.del).not.toHaveBeenCalled();
  expect(composePane()).not.toBeNull();
  // Keys on the compose pane's buttons do not delete either.
  const close = page.getByRole("button", { name: m.mail_compose_close(), exact: true });
  (close.element() as HTMLElement).focus();
  await userEvent.keyboard("#");
  expect(native.del).not.toHaveBeenCalled();
});

test("a refused delete keeps the draft and its pane, and says why (T-765)", async () => {
  native.del.mockResolvedValue(failed("server_rejected"));
  await openDraft();
  await toolbarDelete().click();
  await vi.waitFor(() => expect(native.del).toHaveBeenCalledOnce());
  await vi.waitFor(() => expect(document.querySelector(".detail .notice")).not.toBeNull());
  expect(draftRow()).not.toBeNull();
  expect(composePane()).not.toBeNull();
});
