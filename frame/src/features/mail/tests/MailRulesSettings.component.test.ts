import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import MailRulesSettings from "../components/MailRulesSettings.svelte";
import { account, folders, message, ok, pageOf } from "./fixtures";

// T-916: Rules have a Settings page of their own, on the profile's kept Mail
// store. With no account there is only a note.
const native = vi.hoisted(() => ({
  rules: vi.fn(),
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailRules: native.rules,
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
  });
});

afterEach(() => {
  disposeAllMailStores();
  for (const mock of Object.values(native)) mock.mockReset();
});

test("with an account the Rules section shows", async () => {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.rules.mockResolvedValue(ok([]));
  render(MailRulesSettings, { profile: "p-rules" });
  await expect.element(page.getByRole("heading", { name: "Rules" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Add rule" })).toBeVisible();
  expect(page.getByText("Add a mail account first").elements()).toHaveLength(0);
});

test("with no account a note says to add one first", async () => {
  native.accounts.mockResolvedValue(ok([]));
  native.folders.mockResolvedValue(ok([]));
  native.messages.mockResolvedValue(pageOf([]));
  render(MailRulesSettings, { profile: "p-none" });
  await expect
    .element(page.getByText("Add a mail account first; rules belong to an account."))
    .toBeVisible();
  expect(page.getByRole("heading", { name: "Rules" }).elements()).toHaveLength(0);
  expect(native.rules).not.toHaveBeenCalled();
});
