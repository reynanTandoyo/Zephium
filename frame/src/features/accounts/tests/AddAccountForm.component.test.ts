import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { preferences } from "$domain/preferences";
import { resetBuiltInProviders } from "$shared/ipc/oauth-builtin";
import { applyLanguage } from "$shared/lib/locale.svelte";
import AddAccountForm from "../components/AddAccountForm.svelte";

const native = vi.hoisted(() => ({
  builtIn: vi.fn(),
  signIn: vi.fn(),
  discard: vi.fn(),
  cancel: vi.fn(),
  test: vi.fn(),
  add: vi.fn(),
  addCalendar: vi.fn(),
  settingGet: vi.fn(),
  keymap: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    oauthBuiltinProviders: native.builtIn,
    oauthSignIn: native.signIn,
    oauthDiscardGrant: native.discard,
    oauthCancelSignIn: native.cancel,
    mailTestAccount: native.test,
    mailAddAccount: native.add,
    calendarAddOauthAccount: native.addCalendar,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const failed = (error: string) => ({ status: "error" as const, error });

const grant = (over = {}) => ({
  handle: "h1",
  provider: "google" as const,
  client_id: "",
  tenant: null,
  expires_in_secs: 600,
  account_email: "me@gmail.com",
  ...over,
});
const mailAccount = {
  id: "m1",
  display_name: "me",
  email: "me@gmail.com",
  imap: { host: "imap.gmail.com", port: 993, security: "tls" as const },
  smtp: { host: "smtp.gmail.com", port: 465, security: "tls" as const },
  username: "me@gmail.com",
  colour: "#3366cc",
  signature: "",
  save_sent_copy: true,
  sign_in_failed: false,
};
const calendarAccount = {
  id: "c1",
  kind: "google" as const,
  name: "me@gmail.com",
  server_url: "https://www.googleapis.com/calendar/v3",
  username: "me@gmail.com",
  oauth: { client_id: "", tenant: null },
};

// Zephium's own Google client is built in, so one button signs in.
beforeEach(() => native.builtIn.mockResolvedValue(["google"]));

afterEach(async () => {
  resetBuiltInProviders();
  for (const mock of Object.values(native)) mock.mockReset();
  preferences.dispose();
  await applyLanguage("en");
  document.documentElement.dir = "ltr";
});

async function featuresOff(...off: string[]) {
  native.settingGet.mockImplementation(async (key: string) =>
    off.some((feature) => key === `${feature}.enabled`) ? "false" : null,
  );
  native.keymap.mockResolvedValue([]);
  await preferences.init();
}

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return [x, y, width, height].map((n) => Math.round(n * 10) / 10);
};

async function pickGoogle() {
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await page.getByLabelText("Email address").fill("me@gmail.com");
}

test("in Mail one Google sign-in also adds the calendar: the switch is on and both purposes are asked", async () => {
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AddAccountForm, { onadded: vi.fn() });
  await pickGoogle();
  await expect.element(page.getByRole("switch", { name: "Also add my calendar" })).toBeChecked();
  // Mail is the page's own kind: there is nothing to switch.
  await expect
    .element(page.getByRole("switch", { name: "Also add my mail" }))
    .not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, [
    "mail",
    "calendar",
  ]);
});

test("switching 'Also add my calendar' off asks for mail only", async () => {
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AddAccountForm, { onadded: vi.fn() });
  await pickGoogle();
  await page.getByRole("switch", { name: "Also add my calendar" }).click();
  await expect
    .element(page.getByRole("switch", { name: "Also add my calendar" }))
    .not.toBeChecked();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["mail"]);
});

test("with Calendar switched off the switch is not offered and only mail is asked", async () => {
  await featuresOff("calendar");
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AddAccountForm, { onadded: vi.fn() });
  await pickGoogle();
  await expect
    .element(page.getByRole("switch", { name: "Also add my calendar" }))
    .not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["mail"]);
});

test("a password mailbox has no calendar switch", async () => {
  render(AddAccountForm, { onadded: vi.fn() });
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await expect.element(page.getByRole("switch", { name: "Also add my calendar" })).toBeVisible();
  await page.getByRole("button", { name: "Password" }).click();
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
});

test("one sign-in adds the mailbox and the calendar and reports both", async () => {
  native.signIn.mockResolvedValue(ok(grant()));
  native.test.mockResolvedValue(ok({ imap: null, smtp: null }));
  native.add.mockResolvedValue(ok(mailAccount));
  native.addCalendar.mockResolvedValue(ok(calendarAccount));
  const added = vi.fn();
  render(AddAccountForm, { onadded: added });
  await pickGoogle();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await vi.waitFor(() => expect(added).toHaveBeenCalledTimes(1));
  expect(added).toHaveBeenCalledWith({
    mail: mailAccount,
    calendar: calendarAccount,
    calendarFailure: null,
  });
  expect(native.addCalendar).toHaveBeenCalledExactlyOnceWith("h1", "Me");
});

test("a calendar that fails after the mailbox was stored is explained and closes only on Done", async () => {
  native.signIn.mockResolvedValue(ok(grant()));
  native.test.mockResolvedValue(ok({ imap: null, smtp: null }));
  native.add.mockResolvedValue(ok(mailAccount));
  native.addCalendar.mockResolvedValue(failed("unsupported"));
  native.discard.mockResolvedValue(ok(null));
  const added = vi.fn();
  render(AddAccountForm, { onadded: added });
  await pickGoogle();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await expect
    .element(page.getByText(/Your mail was added, but the calendar was not/u))
    .toBeVisible();
  expect(added).not.toHaveBeenCalled();
  await expect.element(page.getByRole("button", { name: "Add account" })).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Done" }).click();
  expect(added).toHaveBeenCalledExactlyOnceWith({
    mail: mailAccount,
    calendar: null,
    calendarFailure: "unsupported",
  });
});

test("Test connection and Add account are hidden for Google and shown for password mailboxes", async () => {
  render(AddAccountForm, { onadded: vi.fn(), oncancel: vi.fn() });
  await page.getByRole("button", { name: "Enter servers manually" }).click();
  await expect.element(page.getByRole("button", { name: "Test connection" })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Add account" })).toBeVisible();

  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await expect
    .element(page.getByRole("button", { name: "Test connection" }))
    .not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Add account" })).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Cancel" })).toBeVisible();
});

test("a failed test after Google sign-in keeps the form open and shows the reason", async () => {
  native.signIn.mockResolvedValue(ok(grant()));
  native.test.mockResolvedValue(ok({ imap: "auth_failed", smtp: null }));
  const added = vi.fn();
  render(AddAccountForm, { onadded: added });
  await pickGoogle();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await expect.element(page.getByRole("alert")).toBeVisible();
  expect(added).not.toHaveBeenCalled();
});

test("Google sign-in layout is stable in light and dark themes and supports keyboard focus", async () => {
  render(AddAccountForm, { onadded: vi.fn(), oncancel: vi.fn() });
  await pickGoogle();
  const form = document.querySelector<HTMLElement>("form")!;
  for (const theme of ["dark", "light"] as const) {
    document.documentElement.dataset.theme = theme;
    const before = rect(form);
    const signInButton = page.getByRole("button", { name: "Sign in with Google" }).element();
    (signInButton as HTMLElement).focus();
    expect(document.activeElement).toBe(signInButton);
    expect(rect(form)).toEqual(before);
  }
  delete document.documentElement.dataset.theme;
});

test("Calendar's form has no password method, starts on Google and can add the mailbox too", async () => {
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AddAccountForm, { options: { focus: "calendar" }, onadded: vi.fn() });
  await expect.element(page.getByRole("button", { name: "Password" })).not.toBeInTheDocument();
  await expect.element(page.getByRole("switch", { name: "Also add my mail" })).toBeChecked();
  await expect
    .element(page.getByRole("switch", { name: "Also add my calendar" }))
    .not.toBeInTheDocument();
  // Mail is off: no address is needed and the sign-in asks for the calendar alone.
  await page.getByRole("switch", { name: "Also add my mail" }).click();
  await expect.element(page.getByLabelText("Email address")).toBeDisabled();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["calendar"]);
});

test("with Mail switched off Calendar's form offers no mailbox", async () => {
  await featuresOff("mail");
  render(AddAccountForm, { options: { focus: "calendar" }, onadded: vi.fn() });
  await expect.element(page.getByRole("button", { name: "Sign in with Google" })).toBeEnabled();
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Email address")).not.toBeInTheDocument();
});

test("turning a half on or off moves nothing else in the form", async () => {
  render(AddAccountForm, { options: { focus: "calendar" }, onadded: vi.fn() });
  await expect.element(page.getByRole("switch", { name: "Also add my mail" })).toBeVisible();
  const form = document.querySelector<HTMLElement>("form")!;
  const track = () =>
    [
      form,
      document.querySelector('[role="switch"]')!,
      page.getByLabelText("Email address").element(),
      page.getByRole("button", { name: "Sign in with Google" }).element(),
    ].map(rect);
  const before = track();
  await page.getByRole("switch", { name: "Also add my mail" }).click();
  await expect.element(page.getByRole("switch", { name: "Also add my mail" })).not.toBeChecked();
  expect(track()).toEqual(before);
  await page.getByRole("switch", { name: "Also add my mail" }).click();
  expect(track()).toEqual(before);
});

test("long German and Russian switch texts stay inside the form and do not push the sign-in button sideways", async () => {
  await page.viewport(420, 900);
  render(AddAccountForm, { onadded: vi.fn() });
  await pickGoogle();
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    const form = document.querySelector<HTMLElement>("form")!;
    const bounds = form.getBoundingClientRect();
    for (const el of form.querySelectorAll<HTMLElement>("label, p, button, .halves")) {
      const box = el.getBoundingClientRect();
      if (box.width === 0) continue;
      expect(box.right, `${locale} ${el.tagName}.${el.className}`).toBeLessThanOrEqual(
        bounds.right + 1,
      );
      expect(box.left, `${locale} ${el.tagName}.${el.className}`).toBeGreaterThanOrEqual(
        bounds.left - 1,
      );
    }
    expect(document.documentElement.scrollWidth, locale).toBeLessThanOrEqual(
      document.documentElement.clientWidth + 1,
    );
  }
});

test("password field includes a show/hide toggle button", async () => {
  render(AddAccountForm, { onadded: vi.fn() });
  const input = page.getByLabelText("Password", { exact: true });
  await expect.element(input).toHaveAttribute("type", "password");
  const showBtn = page.getByRole("button", { name: "Show password" });
  await showBtn.click();
  await expect.element(input).toHaveAttribute("type", "text");
  const hideBtn = page.getByRole("button", { name: "Hide password" });
  await hideBtn.click();
  await expect.element(input).toHaveAttribute("type", "password");
});

test("an address that is added already is said so and cannot be signed in again", async () => {
  render(AddAccountForm, {
    onadded: vi.fn(),
    options: { known: () => ["Me@Gmail.com"] },
  });
  await pickGoogle();
  await expect.element(page.getByText("This address is already added.")).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Sign in with Google" })).toBeDisabled();
  expect(native.signIn).not.toHaveBeenCalled();
});
