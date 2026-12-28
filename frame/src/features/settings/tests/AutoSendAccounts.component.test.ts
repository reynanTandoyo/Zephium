import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { commands, MailAccountV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import AutoSendAccounts from "../components/AutoSendAccounts.svelte";

type MailReply = Awaited<ReturnType<typeof commands.mailAccounts>>;
const native = vi.hoisted(() => ({
  state: null as unknown as PreferenceFixture,
  accounts: (async () => ({ status: "ok", data: [] })) as () => Promise<MailReply>,
}));
vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.state = new PreferenceFixture();
  return { preferences: native.state };
});
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: () => native.accounts(),
  });
});

const ok = (data: MailAccountV1[]) => ({ status: "ok" as const, data });
const account = (id: string, name: string): MailAccountV1 => ({
  id,
  display_name: name,
  email: `${id}@example.com`,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: `${id}@example.com`,
  colour: "#3b6fd4",
  signature: "",
  save_sent_copy: true,
});

const DEFAULTS: Record<string, string> = {
  "assist.auto_send_email": "false",
  "assist.auto_send_accounts": "",
};

const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

/** Page coordinates of the heading and the bottom of the last row: the space the list takes. */
function block() {
  const head = document.querySelector(".head")!.getBoundingClientRect();
  const rows = document.querySelectorAll(".ui-settings-row");
  const last = rows[rows.length - 1]!.getBoundingClientRect();
  return {
    top: Math.round(head.top + window.scrollY),
    bottom: Math.round(last.bottom + window.scrollY),
  };
}

beforeEach(async () => {
  await page.viewport(1100, 900);
  await applyLanguage("en");
  native.state.reset();
  native.state.values = { ...DEFAULTS };
  native.accounts = async () => ok([account("acc-1", "Work"), account("acc-2", "Home")]);
  vi.spyOn(native.state, "set").mockClear();
});

afterEach(async () => {
  await applyLanguage("en");
  vi.restoreAllMocks();
});

describe("Accounts that may send without asking", () => {
  it("while the main switch is off, the accounts show what is stored, disabled, and cannot be changed", async () => {
    native.state.values["assist.auto_send_accounts"] = "acc-2";
    const screen = await render(AutoSendAccounts, { props: { disabled: true } });
    await expect
      .element(screen.getByRole("switch", { name: "Home" }))
      .toHaveAttribute("aria-checked", "true");
    await expect
      .element(screen.getByRole("switch", { name: "Work" }))
      .toHaveAttribute("aria-checked", "false");
    await expect.element(screen.getByRole("switch", { name: "Home" })).toBeDisabled();
    await expect.element(screen.getByRole("switch", { name: "Work" })).toBeDisabled();

    // A disabled switch takes no click, and the list writes nothing on its own.
    (screen.getByRole("switch", { name: "Work" }).element() as HTMLElement).click();
    expect(native.state.set).not.toHaveBeenCalled();
    expect(native.state.values["assist.auto_send_accounts"]).toBe("acc-2");
  });

  it("turning the main switch on enables the accounts; only a click saves", async () => {
    const screen = await render(AutoSendAccounts, { props: { disabled: true } });
    await expect.element(screen.getByRole("switch", { name: "Work" })).toBeDisabled();

    await screen.rerender({ disabled: false });
    await expect.element(screen.getByRole("switch", { name: "Work" })).toBeEnabled();
    await expect.element(screen.getByRole("switch", { name: "Home" })).toBeEnabled();
    expect(native.state.set).not.toHaveBeenCalled();

    await screen.getByRole("switch", { name: "Home" }).click();
    expect(native.state.set).toHaveBeenCalledExactlyOnceWith("assist.auto_send_accounts", "acc-2");
    await expect
      .element(screen.getByRole("switch", { name: "Home" }))
      .toHaveAttribute("aria-checked", "true");
    await expect
      .element(screen.getByRole("switch", { name: "Work" }))
      .toHaveAttribute("aria-checked", "false");
  });

  it("with the main switch on, both accounts start off", async () => {
    native.state.values["assist.auto_send_email"] = "true";
    const screen = await render(AutoSendAccounts);
    await expect
      .element(screen.getByRole("heading", { name: "Accounts that may send without asking" }))
      .toBeVisible();
    await expect
      .element(screen.getByRole("switch", { name: "Work" }))
      .toHaveAttribute("aria-checked", "false");
    await expect
      .element(screen.getByRole("switch", { name: "Home" }))
      .toHaveAttribute("aria-checked", "false");
    expect(native.state.set).not.toHaveBeenCalled();
  });

  it("a second account is added on its own line, and turning one off keeps the other", async () => {
    native.state.values["assist.auto_send_accounts"] = "acc-2";
    const screen = await render(AutoSendAccounts, { props: { disabled: false } });
    await screen.getByRole("switch", { name: "Work" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.auto_send_accounts", "acc-2\nacc-1");
    await expect
      .element(screen.getByRole("switch", { name: "Work" }))
      .toHaveAttribute("aria-checked", "true");

    await screen.getByRole("switch", { name: "Home" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.auto_send_accounts", "acc-1");
  });

  it("the list keeps its space while the accounts load, and their arrival moves nothing", async () => {
    let answer!: (reply: MailReply) => void;
    native.accounts = () => new Promise<MailReply>((done) => (answer = done));
    const screen = await render(AutoSendAccounts);
    await frame();
    await frame();
    const reserved = block();
    expect(reserved.bottom).toBeGreaterThan(reserved.top);

    answer(ok([account("acc-1", "Work")]));
    await expect.element(screen.getByRole("switch", { name: "Work" })).toBeVisible();
    await frame();
    await frame();
    expect(block()).toEqual(reserved);
  });

  it("with no mail account, the text takes the reserved row and nothing moves", async () => {
    let answer!: (reply: MailReply) => void;
    native.accounts = () => new Promise<MailReply>((done) => (answer = done));
    const screen = await render(AutoSendAccounts);
    await frame();
    await frame();
    const reserved = block();

    answer(ok([]));
    await expect.element(screen.getByText("No mail account yet.")).toBeVisible();
    await frame();
    await frame();
    expect(block()).toEqual(reserved);
    expect(document.querySelectorAll('[role="switch"]').length).toBe(0);
  });
});
