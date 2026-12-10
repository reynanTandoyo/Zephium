import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { newEvent } from "$domain/calendar-link";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

// Calendar and Tasks are other surfaces: only what Mail hands them is checked here.
const other = vi.hoisted(() => ({ open: vi.fn(), create: vi.fn() }));
vi.mock("$domain/surface", async (original) => {
  const real = await original<typeof import("$domain/surface")>();
  return { surface: { ...real.surface, open: other.open } };
});
vi.mock("$domain/resources", async (original) => ({
  ...(await original<typeof import("$domain/resources")>()),
  taskSession: () => ({ create: other.create }),
}));

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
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
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

let settings: Record<string, string> = {};
beforeEach(async () => {
  settings = {};
  native.settingGet.mockImplementation(async (key: string) => settings[key] ?? null);
  native.keymap.mockResolvedValue([]);
  await preferences.init();
});

afterEach(() => {
  for (const mock of [...Object.values(native), ...Object.values(other)]) mock.mockReset();
  newEvent.clear();
  disposeAllMailStores();
  preferences.dispose();
});

const plan = message(1, { subject: "Budget review" });

function start(profile?: string) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([plan]));
  native.message.mockResolvedValue(
    ok(body(plan, { text: "Can we meet on Friday about the budget?", html: null })),
  );
  render(MailPage, profile ? { profile } : {});
}

async function menuOn(subject: string) {
  const row = page.getByRole("button", { name: new RegExp(subject, "u") });
  await expect.element(row).toBeVisible();
  const element = row.element() as HTMLElement;
  element.focus();
  element.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 220, clientY: 180 }),
  );
}

test("Create event opens Calendar with the subject as title and the message as notes", async () => {
  start("p1");
  await menuOn("Budget review");
  await page.getByRole("menuitem", { name: "Create event…" }).click();
  await vi.waitFor(() => expect(other.open).toHaveBeenCalledWith("calendar"));
  const request = newEvent.pending();
  expect(request?.summary).toBe("Budget review");
  expect(request?.description).toMatch(/^From Ann Example <ann@example\.org>, /u);
  expect(request?.description).toContain("Can we meet on Friday about the budget?");
});

test("Add as task adds a task named after the message and says so", async () => {
  start("p1");
  other.create.mockResolvedValue("t1");
  await menuOn("Budget review");
  await page.getByRole("menuitem", { name: "Add as task" }).click();
  await vi.waitFor(() =>
    expect(other.create).toHaveBeenCalledWith({ title: "Budget review", inbox: true }),
  );
  await expect.element(page.getByText("Added “Budget review” to Tasks.")).toBeVisible();
});

test("Create event is not offered with Calendar off, nor Add as task without a profile", async () => {
  settings["calendar.enabled"] = "false";
  preferences.dispose();
  await preferences.init();
  expect(preferences.value("calendar.enabled")).toBe("false");
  start();
  await menuOn("Budget review");
  await expect.element(page.getByRole("menuitem", { name: "Print" })).toBeVisible();
  await expect
    .element(page.getByRole("menuitem", { name: "Create event…" }))
    .not.toBeInTheDocument();
  await expect.element(page.getByRole("menuitem", { name: "Add as task" })).not.toBeInTheDocument();
});
