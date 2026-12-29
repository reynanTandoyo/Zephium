import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import * as m from "$shared/i18n/messages";
import { defaultBrowser } from "$domain/default-browser";
import DefaultAppsCard from "../components/DefaultAppsCard.svelte";

const native = vi.hoisted(() => ({ status: vi.fn(), request: vi.fn(), enabled: vi.fn() }));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    defaultBrowserStatus: native.status,
    defaultBrowserRequest: native.request,
  });
});

vi.mock("$domain/preferences", () => ({
  preferences: { enabled: native.enabled },
}));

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

/** Reads the native answer for the three rows and waits for it. */
async function answer(browsing: boolean, mail: boolean, calendar: boolean) {
  native.status.mockResolvedValue({
    is_default: browsing,
    can_request: true,
    mail_default: mail,
    calendar_default: calendar,
  });
  await defaultBrowser.refresh();
}

async function mount() {
  await page.viewport(1200, 900);
  const host = document.createElement("div");
  host.style.width = "640px";
  document.body.append(host);
  await render(DefaultAppsCard, { target: host });
  await vi.waitFor(() => expect(host.querySelector(".ui-settings-row")).not.toBeNull());
  return host;
}

/** The settings row whose title is `title`. */
function rowTitled(host: HTMLElement, title: string): HTMLElement {
  const row = [...host.querySelectorAll<HTMLElement>(".ui-settings-row")].find(
    (el) => el.querySelector("h3")?.textContent?.trim() === title,
  );
  if (!row) throw new Error(`no row titled ${title}`);
  return row;
}

const titles = () => [
  m.general_default_apps_browsing(),
  m.general_default_apps_email(),
  m.general_default_apps_calendar(),
];

beforeEach(() => {
  vi.resetAllMocks();
  native.enabled.mockReturnValue(true);
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("General settings: default apps card (T-1537)", () => {
  it("shows Browsing, Email and Calendar rows, each with a button while it is not the default", async () => {
    await answer(false, false, false);
    const host = await mount();
    expect(
      rowTitled(host, m.general_default_apps_browsing()).querySelector("button"),
    ).not.toBeNull();
    for (const title of titles()) {
      const button = rowTitled(host, title).querySelector("button");
      expect(button?.textContent?.trim()).toBe(m.general_default_action());
    }
  });

  it("shows Default and no button for a row that already is the default", async () => {
    await answer(true, false, true);
    const host = await mount();
    const browsing = rowTitled(host, m.general_default_apps_browsing());
    expect(browsing.textContent).toContain(m.general_default_apps_is_default());
    expect(browsing.querySelector("button")).toBeNull();
    expect(rowTitled(host, m.general_default_apps_email()).querySelector("button")).not.toBeNull();
    const calendar = rowTitled(host, m.general_default_apps_calendar());
    expect(calendar.textContent).toContain(m.general_default_apps_is_default());
    expect(calendar.querySelector("button")).toBeNull();
  });

  it("hides the Email row while mail is switched off in Features", async () => {
    native.enabled.mockImplementation((feature: string) => feature !== "mail");
    await answer(false, false, false);
    const host = await mount();
    const shown = [...host.querySelectorAll(".ui-settings-row h3")].map((h) =>
      h.textContent?.trim(),
    );
    expect(shown).toEqual([m.general_default_apps_browsing(), m.general_default_apps_calendar()]);
  });

  it("keeps every row in the same place and size whether the answer is yes or no", async () => {
    await answer(false, false, false);
    const host = await mount();
    const before = titles().map((title) => rect(rowTitled(host, title)));
    await answer(true, true, true);
    await vi.waitFor(() =>
      expect(rowTitled(host, m.general_default_apps_browsing()).textContent).toContain(
        m.general_default_apps_is_default(),
      ),
    );
    const after = titles().map((title) => rect(rowTitled(host, title)));
    expect(after).toHaveLength(before.length);
    before.forEach((box, i) => expectSameRect(box, after[i] as Box));
    await answer(false, false, false);
    await vi.waitFor(() =>
      expect(
        rowTitled(host, m.general_default_apps_browsing()).querySelector("button"),
      ).not.toBeNull(),
    );
    const again = titles().map((title) => rect(rowTitled(host, title)));
    expect(again).toHaveLength(before.length);
    before.forEach((box, i) => expectSameRect(box, again[i] as Box));
  });
});
