import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { disposeAllMailStores, MailStore } from "$domain/mail";
import type { MailAccountV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailSettings from "../components/MailSettings.svelte";
import { accountSections } from "../lib/settings-sections.svelte";
import { account, ok } from "./fixtures";

// T-791 (DEC-086, ASM-015): Settings > Mail shows one section per account.
// Its header row (colour, name, address, provider, a badge while the sign-in
// failed, chevron) is always there; the whole row opens and closes it, by
// pointer or keyboard; every section starts closed and stays as left for the
// session. Opening shows the final size at once and moves the sections below
// by its height alone. Inside, the groups share one control height and type
// size; Save ends the footer and Remove starts it.
const native = vi.hoisted(() => ({ rules: vi.fn(), calendarAccounts: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailRules: native.rules,
    calendarAccounts: native.calendarAccounts,
    mailSavedContacts: async () => ({ status: "ok" as const, data: [] }),
  } as never);
});

afterEach(async () => {
  disposeAllMailStores();
  accountSections.reset();
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
});

const google: MailAccountV1 = {
  ...account,
  id: "g",
  display_name: "Reynan",
  email: "reynan@gmail.com",
  username: "reynan@gmail.com",
  oauth: { provider: "google", client_id: "123-abc.apps.googleusercontent.com", tenant: null },
};
const company: MailAccountV1 = { ...account, id: "c", email: "me@company.example" };
const third: MailAccountV1 = { ...account, id: "t", email: "third@example.com" };

async function shown(accounts: MailAccountV1[], width?: number) {
  native.rules.mockResolvedValue(ok([]));
  native.calendarAccounts.mockResolvedValue(ok([]));
  const store = new MailStore();
  store.accounts = accounts;
  const screen = await render(MailSettings, { store, onadd: vi.fn(), embedded: true });
  if (width) screen.container.style.cssText = `inline-size:${width}px`;
  await expect.element(page.getByText(accounts[0]!.email).first()).toBeVisible();
  return { store, screen };
}

const section = (id: string) =>
  document.querySelector<HTMLElement>(`li.account[data-account-id="${id}"]`)!;
const header = (id: string) => section(id).querySelector<HTMLElement>(".header")!;
const toggle = (id: string) => section(id).querySelector<HTMLButtonElement>(".toggle")!;
const body = (id: string) => section(id).querySelector<HTMLElement>(".body")!;
const box = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};
const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

test("every section starts closed with its header: colour, name, address, provider and chevron", async () => {
  await shown([google, company]);
  for (const id of ["g", "c"]) {
    expect(body(id).hidden).toBe(true);
    expect(toggle(id).getAttribute("aria-expanded")).toBe("false");
    expect(section(id).querySelector(".mark .dot")).not.toBeNull();
    expect(section(id).querySelector(".chevron")).not.toBeNull();
  }
  expect(header("g").textContent).toContain("Reynan");
  expect(header("g").textContent).toContain("reynan@gmail.com · Google");
  expect(header("c").textContent).toContain("me@company.example · Password mailbox");
  // No badge while every sign-in is valid.
  expect(document.querySelectorAll(".header .badge")).toHaveLength(0);
});

// T-1525: each header is the shared account row (T-1523). The card around the
// list frames the accounts, so a section has no frame of its own, only a line
// between two; an open section's header keeps a divider above its body.
test("each header is the shared account row, and only an open one has a divider", async () => {
  await shown([google, company]);
  for (const id of ["g", "c"]) {
    expect(header(id).classList.contains("account-row"), id).toBe(true);
    expect(header(id).querySelector(".mark"), id).not.toBeNull();
    expect(getComputedStyle(section(id)).borderLeftWidth, id).toBe("0px");
    expect(getComputedStyle(section(id)).borderBottomWidth, id).toBe("0px");
  }
  expect(getComputedStyle(section("g")).borderTopWidth).toBe("0px");
  expect(getComputedStyle(section("c")).borderTopWidth).toBe("1px");
  expect(getComputedStyle(header("g")).boxShadow).toBe("none");
  toggle("g").click();
  await vi.waitFor(() => expect(body("g").hidden).toBe(false));
  expect(getComputedStyle(header("g")).boxShadow).not.toBe("none");
  expect(getComputedStyle(header("c")).boxShadow).toBe("none");
});

test("a press anywhere on the header row opens one section; the others move by its height alone", async () => {
  await shown([google, company, third]);
  const before = { g: box(header("g")), c: box(header("c")), t: box(header("t")) };
  const closed = box(section("g")).height;
  // At the far end of the row, over the chevron: the row is one target.
  await userEvent.click(header("g"), { position: { x: before.g.width - 16, y: 20 } });
  expect(toggle("g").getAttribute("aria-expanded")).toBe("true");
  expect(body("g").hidden).toBe(false);
  expect(body("c").hidden).toBe(true);
  // The first frame shows the final size: it does not grow afterwards.
  await frame();
  const opened = box(section("g")).height;
  await new Promise((done) => setTimeout(done, 400));
  expect(box(section("g")).height).toBe(opened);
  const grew = opened - closed;
  expect(grew).toBeGreaterThan(100);
  // The header itself never moves; the sections below move by that height alone.
  expect(box(header("g"))).toEqual(before.g);
  for (const id of ["c", "t"] as const) {
    const now = box(header(id));
    expect(now.x, id).toBe(before[id].x);
    expect(now.width, id).toBe(before[id].width);
    expect(now.height, id).toBe(before[id].height);
    expect(Math.abs(now.y - (before[id].y + grew)), id).toBeLessThanOrEqual(0.5);
  }
  // Closing puts everything back.
  await userEvent.click(header("g"), { position: { x: 60, y: 20 } });
  expect(body("g").hidden).toBe(true);
  expect(box(header("c"))).toEqual(before.c);
});

test("Enter and Space on the header open and close it, with aria-expanded and aria-controls", async () => {
  await shown([google, company]);
  expect(toggle("g").getAttribute("aria-controls")).toBe(body("g").id);
  toggle("g").focus();
  await userEvent.keyboard("{Enter}");
  expect(toggle("g").getAttribute("aria-expanded")).toBe("true");
  expect(body("g").hidden).toBe(false);
  await userEvent.keyboard(" ");
  expect(toggle("g").getAttribute("aria-expanded")).toBe("false");
  expect(body("g").hidden).toBe(true);
  await expect.element(page.elementLocator(toggle("g"))).toHaveFocus();
  // The focus ring is drawn on the whole row.
  await userEvent.keyboard("{Tab}");
  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(getComputedStyle(header("g")).outlineStyle).toBe("solid");
});

test("an open section stays open when the page is left and opened again, for this session only", async () => {
  const first = await shown([google, company]);
  toggle("c").click();
  await vi.waitFor(() => expect(body("c").hidden).toBe(false));
  await first.screen.unmount();
  disposeAllMailStores();

  await shown([google, company]);
  expect(body("c").hidden).toBe(false);
  expect(body("g").hidden).toBe(true);
  // A new window (a restart) starts closed.
  accountSections.reset();
  await vi.waitFor(() => expect(body("c").hidden).toBe(true));
});

test("Sign-in: Sign in again is locked while valid, unlocked and lit when it failed; a password account changes its password", async () => {
  await shown([google, { ...company, sign_in_failed: true }]);
  toggle("g").click();
  toggle("c").click();
  const locked = page.getByRole("button", { name: "Sign in again to reynan@gmail.com" });
  await expect.element(locked).toBeDisabled();
  await expect.element(locked).toHaveAccessibleDescription("Your sign-in is up to date.");
  // The failed password account: a badge on its header, its status, Change
  // password lit and usable, Try again beside it.
  expect(header("c").querySelector(".badge")?.textContent).toContain("Sign-in failed");
  const change = section("c").querySelector<HTMLElement>(".actions > button")!;
  expect(change.textContent?.trim()).toBe("Change password");
  expect(change.hasAttribute("disabled")).toBe(false);
  expect(change.dataset.variant).toBe("primary");
  await expect
    .element(page.getByRole("button", { name: "Try me@company.example again" }))
    .toBeVisible();
});

test("a valid password account keeps Change password usable", async () => {
  await shown([company]);
  toggle("c").click();
  const change = page.getByRole("button", { name: "Change password" });
  await expect.element(change).toBeEnabled();
  expect((change.element() as HTMLElement).dataset.variant).toBe("secondary");
  await change.click();
  await expect.element(page.getByLabelText("New password", { exact: true })).toHaveFocus();
});

test("inside, one control height and type size; the format switch ends on the signature box; Remove starts the footer and Save ends it, in en, de and ru", async () => {
  // Settings' narrowest content column and a roomy one.
  for (const width of [360, 640]) {
    for (const locale of ["en", "de", "ru"]) {
      await applyLanguage(locale);
      const tag = `${locale}/${width}`;
      const { screen } = await shown([company], width);
      accountSections.set("c", true);
      await vi.waitFor(() => expect(body("c").hidden).toBe(false));
      await new Promise((done) => setTimeout(done, 300));
      const inner = body("c");
      const segmented = inner.querySelector<HTMLElement>(".format [role='radiogroup']")!;
      const segment = inner.querySelector<HTMLElement>(".format [role='radio']")!;
      const textarea = inner.querySelector<HTMLElement>(".signature textarea")!;
      const footer = inner.querySelector<HTMLElement>(".footer")!;
      const [remove, save] = [...footer.querySelectorAll<HTMLElement>("button")];
      const heads = [...inner.querySelectorAll<HTMLElement>(".group-head")];

      // The switch speaks at the buttons' size and stands at their height.
      expect(getComputedStyle(segment).fontSize, tag).toBe(getComputedStyle(save!).fontSize);
      expect(Math.round(box(segmented).height), tag).toBe(Math.round(box(save!).height));
      // Attached: it ends on the box's end edge, right above it.
      expect(
        Math.abs(box(segmented).x + box(segmented).width - (box(textarea).x + box(textarea).width)),
        tag,
      ).toBeLessThanOrEqual(1);
      expect(box(textarea).y - (box(segmented).y + box(segmented).height), tag).toBeLessThanOrEqual(
        12,
      );
      // Every group heading row takes one control's height.
      expect(heads.length, tag).toBe(4);
      expect(new Set(heads.map((head) => Math.round(box(head).height))).size, tag).toBe(1);
      // Remove on the start edge, Save on the end edge, same height.
      expect(Math.abs(box(remove!).x - box(textarea).x), tag).toBeLessThanOrEqual(1);
      expect(
        Math.abs(box(save!).x + box(save!).width - (box(textarea).x + box(textarea).width)),
        tag,
      ).toBeLessThanOrEqual(1);
      expect(box(remove!).height, tag).toBe(box(save!).height);
      expect(box(save!).x - (box(remove!).x + box(remove!).width), tag).toBeGreaterThan(40);
      // Nothing sticks out of the section.
      expect(section("c").scrollWidth, tag).toBeLessThanOrEqual(section("c").clientWidth + 1);
      await screen.unmount();
      screen.container.remove();
      disposeAllMailStores();
    }
  }
});

test("Remove asks over the footer, takes the focus, and Cancel gives it back without moving anything", async () => {
  await shown([company]);
  toggle("c").click();
  await vi.waitFor(() => expect(body("c").hidden).toBe(false));
  await new Promise((done) => setTimeout(done, 300));
  const before = box(section("c"));
  const removeButton = page.getByRole("button", { name: "Remove account" });
  await removeButton.click();
  const question = page.getByRole("alertdialog", { name: "Remove account" });
  await expect.element(question).toBeVisible();
  await expect.element(question.getByRole("button", { name: "Cancel" })).toHaveFocus();
  expect(box(section("c"))).toEqual(before);
  await userEvent.keyboard("{Escape}");
  await expect.element(question).not.toBeInTheDocument();
  await expect.element(removeButton).toHaveFocus();
  expect(box(section("c"))).toEqual(before);
});

// T-1460: with two or more accounts the up and down arrows stand one above the
// other in one column, each at least 24px high, inside the 56px header row.
test("the up and down arrows stack in one column inside the 56px header row", async () => {
  await shown([google, company, third]);
  const up = section("c").querySelector<HTMLElement>('.order [data-step="-1"] button')!;
  const down = section("c").querySelector<HTMLElement>('.order [data-step="1"] button')!;
  const upBox = box(up);
  const downBox = box(down);
  expect(downBox.y).toBeGreaterThanOrEqual(upBox.y + upBox.height);
  expect(Math.abs(downBox.x - upBox.x)).toBeLessThanOrEqual(0.5);
  expect(upBox.height).toBeGreaterThanOrEqual(24);
  expect(downBox.height).toBeGreaterThanOrEqual(24);
  expect(box(header("c")).height).toBe(56);
});

test("Rules, Contacts and Encryption are not part of the accounts view (T-916)", async () => {
  await shown([google]);
  for (const name of ["Rules", "Contacts", "Encryption"]) {
    expect(page.getByRole("heading", { name, exact: true }).elements()).toHaveLength(0);
  }
  expect(native.rules).not.toHaveBeenCalled();
});
