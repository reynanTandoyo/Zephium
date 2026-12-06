import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { ItemsChanged } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { calendar } from "$domain/calendar";
import { disposeAllMailStores, MailStore } from "$domain/mail";
import { surface } from "$domain/surface";
import { tabs } from "$domain/tabs";
import { uiCommands } from "$domain/ui-commands";
import { environmentSession } from "$domain/work-environment";
import * as sidebar from "$session/sidebar-mode.svelte";
import Shell from "../Shell.svelte";

// Leaving a mode and coming back keeps what it showed (T-303, T-347): Mail's
// folder, open message and search; Calendar's lists; Work's session. The
// shell frame never moves while the page inside it changes (DEC-022).

const native = vi.hoisted(() => {
  const ok = <T>(data: T) => ({ status: "ok" as const, data });
  const header = (uid: number, subject: string) => ({
    uid,
    message_id: `<m${uid}@x>`,
    subject,
    from: [{ name: "Ann Example", email: "ann@example.org" }],
    to: [{ name: null, email: "me@example.com" }],
    cc: [],
    date: Math.floor(Date.now() / 1000) - uid * 60,
    flags: { seen: true, flagged: false, answered: false, draft: false, deleted: false },
    size: 1200,
    has_attachments: false,
    snippet: `Snippet ${uid}`,
    in_reply_to: null,
    references: [],
  });
  const folder = (path: string, role: "inbox" | "sent" | "trash") => ({
    path,
    name: path,
    delimiter: "/",
    role,
    unread: 0,
    total: 1,
    selectable: true,
    counts_known: true,
  });
  return {
    ok,
    header,
    run: vi.fn(async (id: string) => {
      const { emitNativeEvent: emit } = await import("$shared/testing/native-events");
      emit("uiCommand", id);
      return { accepted: true, operation_id: null };
    }),
    mailAccounts: vi.fn(async () =>
      ok([
        {
          id: "acc-1",
          display_name: "Work",
          email: "me@example.com",
          imap: { host: "imap.example.com", port: 993, security: "tls" as const },
          smtp: { host: "smtp.example.com", port: 465, security: "tls" as const },
          username: "me@example.com",
          colour: "#3b6fd4",
          signature: "",
          save_sent_copy: true,
          sign_in_failed: false,
        },
      ]),
    ),
    mailFolders: vi.fn(async () =>
      ok([folder("INBOX", "inbox"), folder("Sent", "sent"), folder("Trash", "trash")]),
    ),
    mailMessages: vi.fn(async () =>
      ok({
        messages: [header(1, "Quarterly plan"), header(2, "Lunch")],
        next_before: null,
        total: 2,
        from_cache: false,
      }),
    ),
    mailMessage: vi.fn(async () =>
      ok({
        header: header(1, "Quarterly plan"),
        reply_to: [],
        text: "The plan body",
        html: null,
        truncated: false,
        attachments: [],
        inline_images: [],
        invitations: [],
      }),
    ),
    mailSearch: vi.fn(async () => ok([header(1, "Quarterly plan")])),
    calendarAccounts: vi.fn(async () =>
      ok([
        {
          id: "cal-acc",
          kind: "caldav" as const,
          name: "Team",
          server_url: "https://cal.example.com",
          username: "me",
        },
      ]),
    ),
  };
});

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$shared/lib/motion", async (original) => ({
  ...(await original<typeof import("$shared/lib/motion")>()),
  reducedMotion: () => true,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const ok = native.ok;
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    tabsActivate: async () => ({ accepted: true, operation_id: null }),
    runCommand: native.run,
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    sidebarSetHidden: async () => {},
    sidebarSetWidth: async () => {},
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
    mailAccounts: native.mailAccounts,
    mailFolders: native.mailFolders,
    mailMessages: native.mailMessages,
    mailMessage: native.mailMessage,
    mailSearch: native.mailSearch,
    mailSetFlags: async () => ok(null),
    mailWatch: async () => ok(null),
    calendarAccounts: native.calendarAccounts,
    calendarCalendars: async () =>
      ok([
        {
          id: "team",
          account_id: "cal-acc",
          url: "u1",
          name: "Team",
          color: "#3366ff",
          read_only: false,
          visible: true,
        },
      ]),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
  });
});

const PROFILE = "profile";
const SPACE = "home";

function project() {
  const all = ["a", "b"].map((id) => tabFixture({ id, title: `Tab ${id}` }));
  const items: ItemsChanged = {
    projection_revision: revision(300),
    profile: { id: PROFILE, name: "Personal", kind: "default" },
    spaces: [spaceFixture(SPACE, "Home")],
    active_space_id: SPACE,
    nodes: all.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: "today" as const,
      kind: { type: "tab" as const, tab_id: tab.id },
    })),
    tabs: all,
    active: "a",
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
}

// The Shell warms its heavy pages when the window is idle; a request still in
// flight for a mocked module when the file ends breaks the run (T-519).
beforeEach(() => {
  vi.stubGlobal("requestIdleCallback", () => 0);
  vi.stubGlobal("cancelIdleCallback", () => {});
});

beforeEach(async () => {
  await page.viewport(1200, 760);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  await surface.init();
  await tabs.init();
  await uiCommands.init();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.setMode("default");
  project();
});

afterEach(async () => {
  await cleanup();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  calendar.dispose();
  disposeAllMailStores();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

type Box = { x: number; y: number; width: number; height: number };
const rect = (element: Element): Box => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};

function frame(container: HTMLElement) {
  return {
    rail: rect(container.querySelector("aside")!),
    stage: rect(container.querySelector(".stage-column")!),
  };
}

const nextFrame = () => new Promise<void>((done) => requestAnimationFrame(() => done()));

async function enter(container: HTMLElement, mode: "mail" | "calendar" | "work") {
  emitNativeEvent("uiCommand", `browser.${mode}`);
  await expect.poll(() => surface.currentPage()).toBe(mode);
  await expect.poll(() => container.querySelector("aside")!.style.width).toBe("56px");
}

async function leave(container: HTMLElement) {
  emitNativeEvent("uiCommand", "browser.return");
  await expect.poll(() => surface.currentPage()).toBeNull();
  await expect.poll(() => container.querySelector("aside")!.style.width).not.toBe("56px");
}

const mailRegion = () => page.getByRole("region", { name: "Mail", exact: true });

test("ten trips to Mail, ten to Calendar and ten to Work keep each mode's state and the frame", async () => {
  const mailLoads = vi.spyOn(MailStore.prototype, "loadAccounts");
  const screen = await render(Shell);
  const container = screen.container;
  await expect.poll(() => container.querySelector("aside")).not.toBeNull();
  const browseFrame = frame(container);

  // First visit: Mail loads once, a search is typed and its hit opened (a
  // search closes the open message, so the order matters).
  await enter(container, "mail");
  await expect.element(mailRegion()).toBeVisible();
  await expect.element(page.getByRole("button", { name: /Lunch/u })).toBeVisible();
  await page.getByLabelText("Search this folder").fill("plan");
  await vi.waitFor(() => expect(native.mailSearch).toHaveBeenCalledWith("acc-1", "INBOX", "plan"));
  await expect.element(page.getByRole("button", { name: /Lunch/u })).not.toBeInTheDocument();
  await page.getByRole("button", { name: /Quarterly plan/u }).click();
  await expect.element(page.getByText("The plan body")).toBeVisible();
  await nextFrame();
  const mailFrame = frame(container);
  // The unread badge stays loaded across the trips (T-537): its holder in the
  // sidebar remounts on every mode switch, yet no account is read again.
  const accountReads = native.mailAccounts.mock.calls.length;

  for (let round = 0; round < 10; round++) {
    await leave(container);
    expect(frame(container), `browse ${round}`).toEqual(browseFrame);
    await enter(container, "mail");
    await expect.element(mailRegion()).toBeVisible();
    // Coming back shows the kept page at once: no loading state of its own.
    expect(mailRegion().element().textContent, `mail ${round}`).not.toContain("Loading…");
    await expect.element(page.getByText("The plan body")).toBeVisible();
    await expect.element(page.getByLabelText("Search this folder")).toHaveValue("plan");
    await nextFrame();
    expect(frame(container), `mail ${round}`).toEqual(mailFrame);
  }
  expect(mailLoads).toHaveBeenCalledTimes(1);
  expect(native.mailAccounts.mock.calls.length).toBe(accountReads);

  // Calendar: its lists stay loaded however often the page is left. Coming
  // back refreshes them quietly from the saved copy (T-345): at most one read
  // per visit, and the lists never fall back to loading or empty (T-539).
  await leave(container);
  await enter(container, "calendar");
  const calendarRegion = page.getByRole("region", { name: "Calendar", exact: true });
  await expect.element(calendarRegion).toBeVisible();
  await expect.poll(() => calendar.accounts().length).toBe(1);
  await expect.poll(() => calendar.listState()).toBe("ready");
  await nextFrame();
  const calendarFrame = frame(container);
  const calendarReads = native.calendarAccounts.mock.calls.length;
  for (let round = 0; round < 10; round++) {
    await leave(container);
    expect(frame(container), `browse ${round}`).toEqual(browseFrame);
    await enter(container, "calendar");
    expect(calendar.listState(), `calendar ${round}`).toBe("ready");
    expect(calendar.accounts(), `calendar ${round}`).toHaveLength(1);
    await expect.element(calendarRegion).toBeVisible();
    expect(calendarRegion.element().textContent, `calendar ${round}`).not.toContain("Loading…");
    await nextFrame();
    expect(frame(container), `calendar ${round}`).toEqual(calendarFrame);
    expect(calendar.listState(), `calendar ${round}`).toBe("ready");
  }
  expect(native.calendarAccounts.mock.calls.length).toBeLessThanOrEqual(calendarReads + 10);

  // Work: the profile's session is the same object after every trip.
  await leave(container);
  const session = environmentSession(PROFILE, SPACE);
  expect(session).not.toBeNull();
  await enter(container, "work");
  await expect.poll(() => container.querySelector("[data-work-stage-stub]")).not.toBeNull();
  await nextFrame();
  const workFrame = frame(container);
  for (let round = 0; round < 10; round++) {
    await leave(container);
    expect(frame(container), `browse ${round}`).toEqual(browseFrame);
    await enter(container, "work");
    await expect.poll(() => container.querySelector("[data-work-stage-stub]")).not.toBeNull();
    await nextFrame();
    expect(frame(container), `work ${round}`).toEqual(workFrame);
    expect(environmentSession(PROFILE, SPACE)).toBe(session);
  }

  // Mail is still where it was after all of that.
  await leave(container);
  await enter(container, "mail");
  await expect.element(page.getByText("The plan body")).toBeVisible();
  await expect.element(page.getByLabelText("Search this folder")).toHaveValue("plan");
  expect(mailLoads).toHaveBeenCalledTimes(1);
});

for (const theme of ["light", "dark"] as const) {
  test(`in ${theme}, German and Russian the mode switch keeps the frame and the labels inside it`, async () => {
    document.documentElement.dataset.theme = theme;
    const mailLoads = vi.spyOn(MailStore.prototype, "loadAccounts");
    const screen = await render(Shell);
    const container = screen.container;
    await expect.poll(() => container.querySelector("aside")).not.toBeNull();
    for (const locale of ["de", "ru"]) {
      await applyLanguage(locale);
      await nextFrame();
      const browseFrame = frame(container);
      await enter(container, "mail");
      await expect
        .element(page.getByRole("region", { name: locale === "de" ? "E-Mail" : "Почта" }))
        .toBeVisible();
      await expect.element(page.getByRole("button", { name: /Lunch/u })).toBeVisible();
      await nextFrame();
      const mailFrame = frame(container);
      for (let round = 0; round < 3; round++) {
        await leave(container);
        expect(frame(container), `${locale} browse ${round}`).toEqual(browseFrame);
        await enter(container, "mail");
        await expect.element(page.getByRole("button", { name: /Lunch/u })).toBeVisible();
        await nextFrame();
        expect(frame(container), `${locale} mail ${round}`).toEqual(mailFrame);
      }
      // The long search label stays inside the list column.
      const head = rect(container.querySelector(".list-head")!);
      const list = rect(container.querySelector(".listcol")!);
      expect(head.x + head.width).toBeLessThanOrEqual(list.x + list.width + 1);
      expect(document.documentElement.scrollWidth).toBeLessThanOrEqual(
        document.documentElement.clientWidth + 1,
      );
      await leave(container);
    }
    expect(mailLoads).toHaveBeenCalledTimes(1);
  });
}

test("the rail's mode cells switch with the keyboard and the focus stays visible on the cell", async () => {
  const mailLoads = vi.spyOn(MailStore.prototype, "loadAccounts");
  const screen = await render(Shell);
  const container = screen.container;
  await expect.poll(() => container.querySelector("aside")).not.toBeNull();
  await enter(container, "mail");
  await expect.element(mailRegion()).toBeVisible();
  await page.getByRole("button", { name: /Quarterly plan/u }).click();
  await expect.element(page.getByText("The plan body")).toBeVisible();
  await nextFrame();
  const mailFrame = frame(container);
  const rail = container.querySelector("aside")!;

  // The rail carries one cell per mode: Enter on Calendar, Space back on Mail.
  const calendarCell = page.getByRole("button", { name: "Calendar", exact: true });
  await expect.element(calendarCell).toBeVisible();
  (calendarCell.element() as HTMLElement).focus();
  await userEvent.keyboard("{Enter}");
  await expect.poll(() => surface.currentPage()).toBe("calendar");
  expect(frame(container)).toEqual(mailFrame);

  const mailCell = page.getByRole("button", { name: "Mail", exact: true });
  await expect.element(mailCell).toBeVisible();
  (mailCell.element() as HTMLElement).focus();
  await userEvent.keyboard(" ");
  await expect.poll(() => surface.currentPage()).toBe("mail");
  await expect.element(mailRegion()).toBeVisible();
  // Mail is where the keyboard left it, and the frame did not move.
  await expect.element(page.getByText("The plan body")).toBeVisible();
  await nextFrame();
  expect(frame(container)).toEqual(mailFrame);
  await expect.element(mailCell).toHaveAttribute("aria-pressed", "true");
  // The focus stays on a cell inside the rail and shows a ring.
  const focused = document.activeElement as HTMLElement | null;
  expect(focused !== null && rail.contains(focused)).toBe(true);
  expect(getComputedStyle(focused!).outlineStyle).not.toBe("none");
  expect(mailLoads).toHaveBeenCalledTimes(1);
});
