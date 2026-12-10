import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores, MailStore } from "$domain/mail";
import MailPage from "../components/MailPage.svelte";
import MailSettings from "../components/MailSettings.svelte";
import MailSettingsPage from "../components/MailSettingsPage.svelte";
import { account, failed, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  order: vi.fn(),
  rules: vi.fn(),
  update: vi.fn(),
  clear: vi.fn(),
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailSetAccountOrder: native.order,
    mailRules: native.rules,
    mailUpdateAccount: native.update,
    mailClearCache: native.clear,
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    // The contacts section (T-703) loads with the settings.
    mailSavedContacts: async () => ({ status: "ok" as const, data: [] }),
  });
});

afterEach(() => {
  disposeAllMailStores();
  for (const mock of Object.values(native)) mock.mockReset();
});

test("Mail mode and then Settings > Mail in one profile read the accounts once", async () => {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.rules.mockResolvedValue(ok([]));
  const mail = await render(MailPage, { profile: "p-shared" });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  await mail.unmount();

  const settings = await render(MailSettingsPage, { profile: "p-shared" });
  // The kept accounts show at once, without a loading state.
  expect(document.body.textContent).not.toContain("Loading…");
  await expect.element(page.getByText(account.email).first()).toBeVisible();
  expect(native.accounts).toHaveBeenCalledTimes(1);
  await settings.unmount();

  // Another profile reads its own accounts.
  await render(MailSettingsPage, { profile: "p-other" });
  await vi.waitFor(() => expect(native.accounts).toHaveBeenCalledTimes(2));
});

const three = [
  { ...account, id: "a", email: "a@example.com" },
  { ...account, id: "b", email: "b@example.com" },
  { ...account, id: "c", email: "c@example.com" },
];

function shown() {
  native.rules.mockResolvedValue(ok([]));
  const store = new MailStore();
  store.accounts = three;
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  return store;
}

const emails = () =>
  [...document.querySelectorAll("li.account h3")].map((heading) => heading.textContent);

test("accounts move up and down, and the ends cannot move further", async () => {
  native.order.mockResolvedValue(ok(null));
  shown();
  await expect.element(page.getByRole("button", { name: "Move a@example.com up" })).toBeDisabled();
  await expect
    .element(page.getByRole("button", { name: "Move c@example.com down" }))
    .toBeDisabled();
  await page.getByRole("button", { name: "Move c@example.com up" }).click();
  expect(native.order).toHaveBeenCalledExactlyOnceWith(["a", "c", "b"]);
  await vi.waitFor(() =>
    expect(emails()).toEqual(["a@example.com", "c@example.com", "b@example.com"]),
  );
  await page.getByRole("button", { name: "Move a@example.com down" }).click();
  expect(native.order).toHaveBeenLastCalledWith(["c", "a", "b"]);
  await vi.waitFor(() =>
    expect(emails()).toEqual(["c@example.com", "a@example.com", "b@example.com"]),
  );
});

test("a refused reorder keeps the order and says why", async () => {
  native.order.mockResolvedValue(failed("busy"));
  shown();
  await page.getByRole("button", { name: "Move b@example.com up" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/busy/iu);
  expect(emails()).toEqual(["a@example.com", "b@example.com", "c@example.com"]);
});

test("an account whose sign-in was refused says so, and the others do not", async () => {
  native.rules.mockResolvedValue(ok([]));
  const store = new MailStore();
  store.accounts = [three[0]!, { ...three[1]!, sign_in_failed: true }];
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  await expect.element(page.getByText(/Sign-in failed/u)).toBeVisible();
  expect(document.querySelectorAll(".signin")).toHaveLength(1);
  // Let the rule lists finish loading before the mocks are reset.
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("stored mail is cleared only after confirming", async () => {
  native.clear.mockResolvedValue(ok(null));
  shown();
  await page.getByRole("button", { name: "Clear stored mail" }).click();
  expect(native.clear).not.toHaveBeenCalled();
  await page.getByRole("alertdialog").getByRole("button", { name: "Clear stored mail" }).click();
  expect(native.clear).toHaveBeenCalledOnce();
  await expect.element(page.getByText("Stored mail removed.")).toBeVisible();
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("a refused clear says why", async () => {
  native.clear.mockResolvedValue(failed("busy"));
  shown();
  await page.getByRole("button", { name: "Clear stored mail" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Clear stored mail" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/busy/iu);
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("the private reason is named", async () => {
  const store = shown();
  store.notice = { action: "account", error: "private" };
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("Mail is not available in a private window.");
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("aliases are saved one per line", async () => {
  native.rules.mockResolvedValue(ok([]));
  const updated = { ...account, aliases: ["team@example.com", "sales@example.org"] };
  native.update.mockResolvedValue(ok(updated));
  const store = new MailStore();
  store.accounts = [{ ...account, aliases: ["team@example.com"] }];
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  const box = page.getByRole("textbox", { name: "Other addresses" });
  await expect.element(box).toHaveValue("team@example.com");
  await box.fill("team@example.com\nsales@example.org");
  await page.getByRole("button", { name: "Save changes" }).click();
  expect(native.update).toHaveBeenCalledWith(
    expect.objectContaining({
      id: "acc-1",
      aliases: ["team@example.com", "sales@example.org"],
    }),
  );
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("an HTML signature is previewed cleaned and saved with its format", async () => {
  native.rules.mockResolvedValue(ok([]));
  native.update.mockImplementation(async (update) => ok({ ...account, ...update }));
  const store = new MailStore();
  store.accounts = [{ ...account }];
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  await expect.element(page.getByRole("radio", { name: "Plain text" })).toBeChecked();
  await page
    .getByRole("textbox", { name: "Signature" })
    .fill(
      '<b>Ann</b> <img src="x" onerror="alert(1)"><script>alert(2)</script><a href="javascript:x">go</a>',
    );
  await page.getByRole("radio", { name: "HTML" }).click();
  const preview = page.getByRole("document", { name: "Signature preview" });
  await expect.element(preview).toBeVisible();
  const shown = preview.element();
  await vi.waitFor(() => expect(shown.querySelector("b")?.textContent).toBe("Ann"));
  // The picture without an https or data: address, the script and the
  // javascript: target are gone.
  expect(shown.querySelector("img, script, [onerror]")).toBeNull();
  expect(shown.querySelector("a")?.hasAttribute("href")).toBe(false);
  // Markdown is rendered too.
  await page.getByRole("radio", { name: "Markdown" }).click();
  await page.getByRole("textbox", { name: "Signature" }).fill("**Ann** _Co_");
  await vi.waitFor(() => expect(shown.querySelector("strong")?.textContent).toBe("Ann"));
  await page.getByRole("button", { name: "Save changes" }).click();
  expect(native.update).toHaveBeenCalledWith(
    expect.objectContaining({
      id: "acc-1",
      signature: "**Ann** _Co_",
      signature_format: "markdown",
    }),
  );
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("stored mail is cleared only after confirming", async () => {
  native.clear.mockResolvedValue(ok(null));
  shown();
  await page.getByRole("button", { name: "Clear stored mail" }).click();
  expect(native.clear).not.toHaveBeenCalled();
  await page.getByRole("alertdialog").getByRole("button", { name: "Clear stored mail" }).click();
  expect(native.clear).toHaveBeenCalledOnce();
  await expect.element(page.getByText("Stored mail removed.")).toBeVisible();
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("a refused clear says why", async () => {
  native.clear.mockResolvedValue(failed("busy"));
  shown();
  await page.getByRole("button", { name: "Clear stored mail" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Clear stored mail" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/busy/iu);
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});

test("the private reason is named", async () => {
  const store = shown();
  store.notice = { action: "account", error: "private" };
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("Mail is not available in a private window.");
  await vi.waitFor(() => expect(native.rules).toHaveBeenCalled());
});
