import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { ALL_INBOXES, emptySearchFilter, type MailStore, type MailThread } from "$domain/mail";
import { timeText } from "$domain/mail-invitation";
import MessageList from "../components/MessageList.svelte";
import { formatFull } from "../lib/text";
import { account, message } from "./fixtures";

const native = vi.hoisted(() => ({ prefs: null as unknown as PreferenceFixture }));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.prefs = new PreferenceFixture();
  return { preferences: native.prefs };
});

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

function rect(el: Element): Box {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

function expectSameRect(a: Box, b: Box): void {
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.width - b.width)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(0.5);
}

// Today at 16:05, so the list shows the time rather than the date.
const today = new Date();
const afternoon = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 16, 5);
const seconds = Math.floor(afternoon.getTime() / 1000);

const thread = (uid: number): MailThread => {
  const msg = message(uid, { date: seconds - (uid - 1) * 60 });
  const row = { key: `a1:INBOX:${uid}`, account: "a1", folder: "INBOX", message: msg };
  return {
    key: row.key,
    subject: msg.subject,
    latest: row,
    rows: [row],
    unread: 0,
    flagged: false,
    attachments: false,
  };
};

const store = (): MailStore =>
  ({
    accounts: [account],
    threads: [thread(1), thread(2)],
    searchFilter: emptySearchFilter(),
    selection: { account: ALL_INBOXES, folder: "INBOX" },
    open: null,
    fromCache: false,
    listState: "ready",
    listError: null,
    searching: false,
    loadingMore: false,
    hasMore: false,
    account: (id: string) => (id === account.id ? account : undefined),
    isPending: () => false,
    selected: new Set<string>(),
    loadList: vi.fn(),
    loadMore: vi.fn(),
  }) as unknown as MailStore;

async function mount(width = 420) {
  await page.viewport(1200, 800);
  const host = document.createElement("div");
  host.style.width = `${width}px`;
  host.style.height = "400px";
  document.body.append(host);
  const screen = await render(MessageList, {
    target: host,
    props: { store: store(), onopen: vi.fn() },
  });
  await vi.waitFor(() => expect(host.querySelectorAll("time.when").length).toBe(2));
  const times = () => Array.from(host.querySelectorAll<HTMLElement>("time.when"));
  const rowOf = (el: Element) => el.closest<HTMLElement>("li, [role='option'], button")!;
  return { host, screen, times, rowOf };
}

beforeEach(() => {
  native.prefs.reset();
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Mail time format", () => {
  it("writes list times in 12 or 24 hour and keeps the rows in place", async () => {
    native.prefs.values["ui.time-format"] = "12h";
    const { screen, times, rowOf } = await mount();
    expect(times()[0]!.textContent).toMatch(/^4:05\sPM$/u);
    const rows = times().map(rowOf);
    const before = rows.map(rect);
    const timeBox = rect(times()[0]!);

    native.prefs.values["ui.time-format"] = "24h";
    await vi.waitFor(() => expect(times()[0]!.textContent).toBe("16:05"));
    expect(times()[1]!.textContent).toBe("16:04");
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));
    // The time keeps to its own row and does not push the row wider.
    const row = rect(rows[0]!);
    const box = rect(times()[0]!);
    expect(box.x + box.width).toBeLessThanOrEqual(row.x + row.width + 0.5);
    expect(box.y).toBeCloseTo(timeBox.y, 0);

    native.prefs.values["ui.time-format"] = "system";
    await vi.waitFor(() => expect(times()[0]!.textContent).toMatch(/^4:05\sPM$/u));
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));
    screen.unmount();
  });

  it("writes the reading pane date and invitation times in the chosen format", () => {
    native.prefs.values["ui.time-format"] = "24h";
    const full = formatFull(seconds);
    expect(full).toContain("16:05");
    expect(full).not.toMatch(/PM/u);
    native.prefs.values["ui.time-format"] = "12h";
    expect(formatFull(seconds)).toMatch(/4:05\sPM/u);

    const invitation = {
      start: "2026-11-20T16:05:00",
      end: "2026-11-20T17:30:00",
      all_day: false,
    };
    native.prefs.values["ui.time-format"] = "24h";
    const text = timeText(invitation, "en");
    expect(text).toContain("16:05");
    expect(text).toContain("17:30");
    native.prefs.values["ui.time-format"] = "12h";
    expect(timeText(invitation, "de")).toMatch(/4:05\sPM/u);
  });

  it("fits the time in its row in de and ru, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const sizes: Box[] = [];
        for (const format of ["system", "12h", "24h"] as const) {
          native.prefs.values["ui.time-format"] = format;
          const { host, screen, times, rowOf } = await mount(320);
          const time = times()[0]!;
          const row = rect(rowOf(time));
          sizes.push(row);
          const box = rect(time);
          expect(box.x + box.width).toBeLessThanOrEqual(row.x + row.width + 0.5);
          expect(time.scrollWidth).toBeLessThanOrEqual(time.clientWidth + 1);
          screen.unmount();
          host.remove();
        }
        // The row is the same size whatever the format.
        expect(sizes[1]!.height).toBeCloseTo(sizes[0]!.height, 1);
        expect(sizes[2]!.height).toBeCloseTo(sizes[0]!.height, 1);
      }
    }
  });

  it("keeps the time readable on a row reached by keyboard", async () => {
    native.prefs.values["ui.time-format"] = "24h";
    const { host, screen, times, rowOf } = await mount();
    const first = rowOf(times()[0]!);
    const focusable = first.matches("button, [tabindex]")
      ? first
      : first.querySelector<HTMLElement>("button, [tabindex]")!;
    focusable.focus();
    expect(host.contains(document.activeElement)).toBe(true);
    await userEvent.keyboard("{ArrowDown}");
    expect(host.contains(document.activeElement)).toBe(true);
    expect((document.activeElement as HTMLElement).matches(":focus-visible")).toBe(true);
    expect(times()[0]!.textContent).toBe("16:05");
    screen.unmount();
  });
});
