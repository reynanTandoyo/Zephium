import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { DownloadCall, DownloadPreferences } from "$shared/ipc/bindings";
import DownloadPreferencesRows from "../components/DownloadPreferences.svelte";

const native = vi.hoisted(() => ({
  call: vi.fn(),
  preferences: {
    ask_destination: false,
    directory: null,
    directory_identity: null,
    booster_off: false,
    speed_limit_kib: null,
  } as DownloadPreferences,
  supported: true,
}));

vi.mock("$domain/tabs", () => ({ tabs: { profile: () => ({ id: "profile" }) } }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ downloadCall: native.call });
});

beforeEach(() => {
  native.preferences = {
    ask_destination: false,
    directory: null,
    directory_identity: null,
    booster_off: false,
    speed_limit_kib: null,
  };
  native.supported = true;
  // Native answers every preference call with the preferences it now holds.
  native.call.mockImplementation(async (_profile: string, call: DownloadCall) => {
    if (call.kind === "set_booster") {
      native.preferences = { ...native.preferences, booster_off: !call.enabled };
    } else if (call.kind === "set_speed_limit") {
      native.preferences = { ...native.preferences, speed_limit_kib: call.kib_per_second };
    }
    return {
      kind: "preferences",
      preferences: native.preferences,
      site_downloads_require_confirmation: false,
      supported: native.supported,
    };
  });
});

afterEach(() => vi.resetAllMocks());

const sent = () => native.call.mock.calls.map(([, call]) => call as DownloadCall);

test("the faster downloads switch shows the saved choice and sends the change", async () => {
  await render(DownloadPreferencesRows);
  const control = page.getByRole("switch", { name: "Faster downloads" });
  await expect.element(control).toBeChecked();

  await control.click();
  await expect.element(control).not.toBeChecked();
  expect(sent()).toContainEqual({ kind: "set_booster", enabled: false });

  await control.click();
  await expect.element(control).toBeChecked();
  expect(sent()).toContainEqual({ kind: "set_booster", enabled: true });
});

test("faster downloads that were turned off start off", async () => {
  native.preferences = { ...native.preferences, booster_off: true };
  await render(DownloadPreferencesRows);
  await expect.element(page.getByRole("switch", { name: "Faster downloads" })).not.toBeChecked();
});

test("choosing 1 MB per second sends that limit and shows it", async () => {
  await render(DownloadPreferencesRows);
  const select = page.getByRole("button", { name: "Speed limit" });
  await expect.element(select).toHaveTextContent("No limit");
  await expect.element(select).toBeEnabled();

  await select.click();
  await page.getByRole("option", { name: "1 MB per second" }).click();
  expect(sent()).toContainEqual({ kind: "set_speed_limit", kib_per_second: 1024 });
  await expect.element(select).toHaveTextContent("1 MB per second");

  await select.click();
  await page.getByRole("option", { name: "No limit" }).click();
  expect(sent()).toContainEqual({ kind: "set_speed_limit", kib_per_second: null });
});

test("the speed limit cannot be changed while faster downloads are off", async () => {
  native.preferences = { ...native.preferences, booster_off: true, speed_limit_kib: 2048 };
  await render(DownloadPreferencesRows);
  await expect.element(page.getByRole("button", { name: "Speed limit" })).toBeDisabled();
});

test("both rows are hidden where downloads are not supported", async () => {
  native.supported = false;
  await render(DownloadPreferencesRows);
  await expect.element(page.getByRole("button", { name: "Choose folder…" })).toBeInTheDocument();
  await expect.element(page.getByText("Faster downloads")).not.toBeInTheDocument();
  await expect.element(page.getByText("Speed limit")).not.toBeInTheDocument();
});
