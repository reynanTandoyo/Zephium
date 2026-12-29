import { afterEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { resetBuiltInProviders } from "$shared/ipc/oauth-builtin";
import AccountsPanel from "../components/AccountsPanel.svelte";

const native = vi.hoisted(() => ({
  builtIn: vi.fn(),
  signIn: vi.fn(),
  addOauth: vi.fn(),
  discard: vi.fn(),
  cancel: vi.fn(),
}));
const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok([]),
    calendarCalendars: async () => ok([]),
    oauthBuiltinProviders: native.builtIn,
    oauthSignIn: native.signIn,
    calendarAddOauthAccount: native.addOauth,
    oauthDiscardGrant: native.discard,
    oauthCancelSignIn: native.cancel,
  });
});

afterEach(() => {
  resetBuiltInProviders();
  for (const mock of Object.values(native)) mock.mockReset();
});

// Calendar's "Add Google or Microsoft account" opens the one shared account form.
// It starts on Google and also adds the mailbox; these tests are about the
// calendar half, so the mailbox switch goes off first.
async function openForm() {
  render(AccountsPanel, {});
  await page.getByRole("button", { name: "Add account" }).click();
  await page.getByRole("button", { name: "Add Google or Microsoft account" }).click();
  await page.getByRole("switch", { name: "Also add my mail" }).click();
}

async function openGoogle() {
  await openForm();
}

test("with a built-in Google client the form has no client fields and signs in blank", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue({ status: "error", error: "cancelled" });
  await openGoogle();
  await expect.element(page.getByText(/Zephium has its own Google sign-in/u)).toBeVisible();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Client secret (optional)")).not.toBeInTheDocument();
  await expect.element(page.getByText(/ships no sign-in registration/u)).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).last().click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["calendar"]),
  );
});

test("Use my own client ID shows the fields and sends the typed client and secret", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue({ status: "error", error: "cancelled" });
  await openGoogle();
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await expect.element(page.getByText(/registered in your own account/u)).toBeVisible();
  await page.getByLabelText("Client ID").fill("mine.apps.googleusercontent.com");
  await page.getByLabelText("Client secret (optional)").fill("mine-secret");
  await page.getByRole("button", { name: "Sign in with Google" }).last().click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith(
      "google",
      "mine.apps.googleusercontent.com",
      null,
      "mine-secret",
      ["calendar"],
    ),
  );
  expect(document.body.textContent).not.toContain("mine-secret");
});

test("closing the disclosure hides the fields again and drops what was typed", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue({ status: "error", error: "cancelled" });
  await openGoogle();
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await page.getByLabelText("Client ID").fill("mine");
  await page.getByRole("button", { name: "Use Zephium's Google sign-in" }).click();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).last().click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, ["calendar"]),
  );
});

test("without a built-in client the Google fields stay and there is no disclosure", async () => {
  native.builtIn.mockResolvedValue([]);
  await openGoogle();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
  await expect.element(page.getByLabelText("Client secret (optional)")).toBeVisible();
  await expect.element(page.getByText(/ships no sign-in registration/u)).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Use my own client ID" }))
    .not.toBeInTheDocument();
});

test("Microsoft keeps its client ID and tenant even with a built-in Google client", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  await openForm();
  await page.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
  await expect.element(page.getByLabelText("Tenant (optional)")).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Use my own client ID" }))
    .not.toBeInTheDocument();
});

test("with a built-in Microsoft client the client and tenant fields hide and sign-in is blank", async () => {
  native.builtIn.mockResolvedValue(["microsoft"]);
  native.signIn.mockResolvedValue({ status: "error", error: "cancelled" });
  await openForm();
  await page.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(page.getByText(/Zephium has its own Microsoft sign-in/u)).toBeVisible();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Tenant (optional)")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Microsoft" }).last().click();
  await vi.waitFor(() => expect(native.signIn).toHaveBeenCalledTimes(1));
  expect(native.signIn.mock.calls[0]?.[0]).toBe("microsoft");
  expect(native.signIn.mock.calls[0]?.[1]).toBe("");
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await expect.element(page.getByLabelText("Tenant (optional)")).toBeVisible();
});

test("by default one sign-in asks for mail and calendar and needs the address", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue({ status: "error", error: "cancelled" });
  render(AccountsPanel, {});
  await page.getByRole("button", { name: "Add account" }).click();
  await page.getByRole("button", { name: "Add Google or Microsoft account" }).click();
  // Google is chosen, there is no password sign-in in Calendar, and the mailbox is on.
  await expect.element(page.getByRole("button", { name: "Password" })).not.toBeInTheDocument();
  await expect.element(page.getByRole("switch", { name: "Also add my mail" })).toBeChecked();
  await expect
    .element(page.getByRole("switch", { name: "Also add my calendar" }))
    .not.toBeInTheDocument();
  const signIn = page.getByRole("button", { name: "Sign in with Google" });
  await expect.element(signIn).toBeDisabled();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  await signIn.click();
  await vi.waitFor(() =>
    expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, [
      "mail",
      "calendar",
    ]),
  );
});
