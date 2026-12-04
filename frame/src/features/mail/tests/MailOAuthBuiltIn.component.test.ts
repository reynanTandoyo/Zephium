import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { resetBuiltInProviders } from "$shared/ipc/oauth-builtin";
import { AddAccountForm as AccountSetupForm } from "$features/accounts";
import { failed } from "./fixtures";

const native = vi.hoisted(() => ({
  builtIn: vi.fn(),
  signIn: vi.fn(),
  cancel: vi.fn(),
  discard: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    oauthBuiltinProviders: native.builtIn,
    oauthSignIn: native.signIn,
    oauthCancelSignIn: native.cancel,
    oauthDiscardGrant: native.discard,
  });
});

afterEach(() => {
  resetBuiltInProviders();
  for (const mock of Object.values(native)) mock.mockReset();
});

test("with a built-in Google client one button signs in and no client fields show", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await expect.element(page.getByText(/Zephium has its own Google sign-in/u)).toBeVisible();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Client secret (optional)")).not.toBeInTheDocument();
  await expect.element(page.getByText(/ships no sign-in registration/u)).not.toBeInTheDocument();
  const signIn = page.getByRole("button", { name: "Sign in with Google" });
  await expect.element(signIn).toBeDisabled();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  await expect.element(signIn).toBeEnabled();
  await signIn.click();
  // A blank client ID and no secret: native code supplies the built-in client.
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, [
    "mail",
    "calendar",
  ]);
});

test("Use my own client ID opens the fields and the typed client is sent instead", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await expect.element(page.getByText(/registered in your own account/u)).toBeVisible();
  const signIn = page.getByRole("button", { name: "Sign in with Google" });
  await expect.element(signIn).toBeDisabled();
  await page.getByLabelText("Client ID").fill("mine.apps.googleusercontent.com");
  await page.getByLabelText("Client secret (optional)").fill("mine-secret");
  await signIn.click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith(
    "google",
    "mine.apps.googleusercontent.com",
    null,
    "mine-secret",
    ["mail", "calendar"],
  );
  expect(document.body.textContent).not.toContain("mine-secret");
});

test("closing the own-client disclosure forgets what was typed and returns to the built-in client", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await page.getByLabelText("Email address").fill("me@gmail.com");
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await page.getByLabelText("Client ID").fill("mine");
  await page.getByRole("button", { name: "Use Zephium's Google sign-in" }).click();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("google", "", null, null, [
    "mail",
    "calendar",
  ]);
});

test("without a built-in client the Google fields and the original help stay", async () => {
  native.builtIn.mockResolvedValue([]);
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
  await expect.element(page.getByLabelText("Client secret (optional)")).toBeVisible();
  await expect.element(page.getByText(/ships no sign-in registration/u)).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Use my own client ID" }))
    .not.toBeInTheDocument();
});

test("Microsoft is unchanged even when Google has a built-in client", async () => {
  native.builtIn.mockResolvedValue(["google"]);
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
  await expect.element(page.getByLabelText("Tenant (optional)")).toBeVisible();
  await expect
    .element(page.getByRole("button", { name: "Use my own client ID" }))
    .not.toBeInTheDocument();
});

test("with a built-in Microsoft client the client and tenant fields hide and one button signs in", async () => {
  native.builtIn.mockResolvedValue(["microsoft"]);
  native.signIn.mockResolvedValue(failed("cancelled"));
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(page.getByText(/Zephium has its own Microsoft sign-in/u)).toBeVisible();
  await expect.element(page.getByLabelText("Client ID")).not.toBeInTheDocument();
  await expect.element(page.getByLabelText("Tenant (optional)")).not.toBeInTheDocument();
  await page.getByLabelText("Email address").fill("me@outlook.com");
  await page.getByRole("button", { name: "Sign in with Microsoft" }).click();
  expect(native.signIn).toHaveBeenCalledExactlyOnceWith("microsoft", "", null, null, [
    "mail",
    "calendar",
  ]);
  // The disclosure brings the fields back.
  await page.getByRole("button", { name: "Use my own client ID" }).click();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
  await expect.element(page.getByLabelText("Tenant (optional)")).toBeVisible();
});

test("a failed ask for built-in clients falls back to the own-client form", async () => {
  native.builtIn.mockRejectedValue(new Error("no"));
  render(AccountSetupForm, { onadded: vi.fn() });
  await page.getByRole("button", { name: "Google / Gmail" }).click();
  await expect.element(page.getByLabelText("Client ID")).toBeVisible();
});
