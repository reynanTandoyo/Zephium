import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores, MailStore } from "$domain/mail";
import MailPage from "../components/MailPage.svelte";
import MailSettings from "../components/MailSettings.svelte";
import MailSettingsPage from "../components/MailSettingsPage.svelte";
import { accountSections } from "../lib/settings-sections.svelte";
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
  accountSections.reset();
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
  // The kept accounts show at once, without a loading state. (A closed
  // section keeps its sign-in block's status words in the document, unseen.)
  expect(
    page
      .getByText("Loading…")
      .elements()
      .filter((el) => el.checkVisibility({ visibilityProperty: true })),
  ).toEqual([]);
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

const ids = () =>
  [...document.querySelectorAll<HTMLElement>("li.account")].map(
    (section) => section.dataset.accountId,
  );

/** Opens the account's order menu and returns it. */
async function orderMenu(email: string) {
  await page.getByRole("button", { name: `Order of ${email}` }).click();
  const menu = page.getByRole("menu", { name: `Order of ${email}` });
  await expect.element(menu).toBeVisible();
  return menu;
}

/** Opens an account's section by its header. */
async function openSection(id: string) {
  document.querySelector<HTMLButtonElement>(`li.account[data-account-id="${id}"] .toggle`)!.click();
  await vi.waitFor(() =>
    expect(
      document.querySelector(`li.account[data-account-id="${id}"] .body`)!.hasAttribute("hidden"),
    ).toBe(false),
  );
}

test("accounts move up and down from the order menu, and the ends cannot move further", async () => {
  native.order.mockResolvedValue(ok(null));
  shown();
  let menu = await orderMenu("a@example.com");
  await expect.element(menu.getByRole("menuitem", { name: "Move up" })).toBeDisabled();
  await userEvent.keyboard("{Escape}");
  menu = await orderMenu("c@example.com");
  await expect.element(menu.getByRole("menuitem", { name: "Move down" })).toBeDisabled();
  await menu.getByRole("menuitem", { name: "Move up" }).click();
  expect(native.order).toHaveBeenCalledExactlyOnceWith(["a", "c", "b"]);
  await vi.waitFor(() => expect(ids()).toEqual(["a", "c", "b"]));
  menu = await orderMenu("a@example.com");
  await menu.getByRole("menuitem", { name: "Move down" }).click();
  expect(native.order).toHaveBeenLastCalledWith(["c", "a", "b"]);
  await vi.waitFor(() => expect(ids()).toEqual(["c", "a", "b"]));
});

test("the order menu works from the keyboard alone and gives the focus back", async () => {
  native.order.mockResolvedValue(ok(null));
  shown();
  const trigger = page.getByRole("button", { name: "Order of b@example.com" });
  (trigger.element() as HTMLElement).focus();
  // Arrow down opens the menu on its first usable item.
  await userEvent.keyboard("{ArrowDown}");
  const menu = page.getByRole("menu", { name: "Order of b@example.com" });
  await expect.element(menu.getByRole("menuitem", { name: "Move up" })).toHaveFocus();
  await userEvent.keyboard("{ArrowDown}");
  await expect.element(menu.getByRole("menuitem", { name: "Move down" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(native.order).toHaveBeenCalledExactlyOnceWith(["a", "c", "b"]);
  await vi.waitFor(() => expect(ids()).toEqual(["a", "c", "b"]));
  await expect.element(trigger).toHaveFocus();
});

test("a refused reorder keeps the order and says why", async () => {
  native.order.mockResolvedValue(failed("busy"));
  shown();
  const menu = await orderMenu("b@example.com");
  await menu.getByRole("menuitem", { name: "Move up" }).click();
  await expect.element(page.getByRole("alert")).toHaveTextContent(/busy/iu);
  expect(ids()).toEqual(["a", "b", "c"]);
});

const press = (target: Element, y: number) =>
  target.dispatchEvent(
    new PointerEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, clientY: y }),
  );
const moveTo = (y: number) =>
  window.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientY: y }));
const release = (y: number) =>
  window.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientY: y }));
const handleOf = (id: string) =>
  document.querySelector<HTMLElement>(`li.account[data-account-id="${id}"] .handle`)!;
const sectionOf = (id: string) =>
  document.querySelector<HTMLElement>(`li.account[data-account-id="${id}"]`)!;
const middle = (el: Element) => {
  const box = el.getBoundingClientRect();
  return box.y + box.height / 2;
};

test("dragging a section's handle onto another saves the new order once; nothing moves before the drop", async () => {
  native.order.mockResolvedValue(ok(null));
  shown();
  await expect.element(page.getByRole("button", { name: "Order of c@example.com" })).toBeVisible();
  const boxes = () => ids().map((id) => sectionOf(id!).getBoundingClientRect().y);
  const before = boxes();
  press(handleOf("a"), middle(handleOf("a")));
  moveTo(middle(sectionOf("c")));
  await vi.waitFor(() => expect(sectionOf("c").classList.contains("drop-target")).toBe(true));
  expect(sectionOf("a").classList.contains("dragging")).toBe(true);
  expect(boxes()).toEqual(before);
  release(middle(sectionOf("c")));
  // The native call starts on the next microtask (callMail).
  await vi.waitFor(() => expect(native.order).toHaveBeenCalledExactlyOnceWith(["b", "c", "a"]));
  await vi.waitFor(() => expect(ids()).toEqual(["b", "c", "a"]));
  // The handle opens nothing.
  expect(sectionOf("a").classList.contains("open")).toBe(false);
});

test("Escape during a drag, or a press that does not move, saves nothing", async () => {
  native.order.mockResolvedValue(ok(null));
  shown();
  await expect.element(page.getByRole("button", { name: "Order of c@example.com" })).toBeVisible();
  press(handleOf("a"), middle(handleOf("a")));
  moveTo(middle(sectionOf("c")));
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  release(middle(sectionOf("c")));
  press(handleOf("b"), middle(handleOf("b")));
  release(middle(handleOf("b")) + 2);
  await new Promise((done) => setTimeout(done, 10));
  expect(native.order).not.toHaveBeenCalled();
  expect(ids()).toEqual(["a", "b", "c"]);
  expect(document.querySelectorAll(".dragging, .drop-target")).toHaveLength(0);
});

test("an account whose sign-in was refused says so on its header, and the others do not", async () => {
  native.rules.mockResolvedValue(ok([]));
  const store = new MailStore();
  store.accounts = [three[0]!, { ...three[1]!, sign_in_failed: true }];
  render(MailSettings, { store, onadd: vi.fn(), onback: vi.fn() });
  // Shown on the header while the section is still closed (the closed body
  // holds the sign-in block's own status line, unseen).
  await vi.waitFor(() => expect(sectionOf("b")).not.toBeNull());
  await expect
    .element(
      page.elementLocator(sectionOf("b").querySelector(".header")!).getByText("Sign-in failed"),
    )
    .toBeVisible();
  expect(sectionOf("b").querySelector<HTMLElement>(".body")!.hidden).toBe(true);
  expect(document.querySelectorAll("li.account .header .badge")).toHaveLength(1);
  expect(sectionOf("b").querySelector(".badge")).not.toBeNull();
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

test("the stored-mail card reads like the other settings rows (T-802)", async () => {
  shown();
  const help = page.getByText(/kept encrypted on this device/u).element();
  const probe = document.createElement("span");
  probe.style.fontSize = "var(--text-label)";
  document.body.append(probe);
  const label = getComputedStyle(probe).fontSize;
  probe.remove();
  // The help text has the label size of a settings row's description.
  expect(getComputedStyle(help).fontSize).toBe(label);
  const title = page.getByRole("heading", { name: "Mail on this device" }).element();
  expect(getComputedStyle(title).fontWeight).toBe("500");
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
  await openSection("acc-1");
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
  await openSection("acc-1");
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
