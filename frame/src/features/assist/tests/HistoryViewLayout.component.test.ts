import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { PageAssistPastV1, PageAssistStatusV1 } from "$shared/ipc/bindings";
import { PROFILE } from "$shared/testing/work-models";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { SPACE, TAB, person, reply, resetSeq, status, text } from "./fixtures";

// The history sheet (T-442): search, app and model, rename, pin and a
// two-press delete, with rows that keep one size in every state (DEC-022).
// T-792: Archive with Undo on every row, an Archived shelf with Unarchive and
// Delete, and compact ages with the full date as a tooltip.

const server = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  list: [] as PageAssistPastV1[],
  rename: vi.fn(async (_space: string, id: string, title: string) => {
    const entry = server.list.find((past) => past.id === id);
    if (!entry || !title.trim()) return false;
    entry.title = title.trim();
    return true;
  }),
  pin: vi.fn(async (_space: string, id: string, pinned: boolean) => {
    const entry = server.list.find((past) => past.id === id);
    if (!entry) return false;
    entry.pinned = pinned;
    return true;
  }),
  remove: vi.fn(async (_space: string, id: string) => {
    server.list = server.list.filter((past) => past.id !== id);
    return true;
  }),
  refuseArchive: false,
  archive: vi.fn(async (_space: string, id: string, archived: boolean) => {
    const entry = server.list.find((past) => past.id === id);
    if (!entry || server.refuseArchive) return false;
    entry.archived = archived;
    return true;
  }),
  fresh: vi.fn(async () => true),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: async () => true, currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistStatus: async () => server.status!,
    pageAssistClose: async () => true,
    pageAssistHistory: async () => ({
      version: 2,
      conversations: server.list.map((past) => ({ ...past })),
    }),
    pageAssistOpen: async () => true,
    pageAssistDelete: server.remove,
    pageAssistRename: server.rename,
    pageAssistPin: server.pin,
    pageAssistArchive: server.archive,
    pageAssistNew: server.fresh,
    workModels: async () => {
      const view = models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" });
      return { ...view, effective: { ...view.effective, page: "claude-code/sonnet" } };
    },
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

const LONG_DE =
  "Preisvergleich der Unternehmensabonnements mit Jahresrabatt und Mehrwertsteuerregelungen";
const LONG_RU = "Сравнение тарифов для организаций с годовой скидкой и правилами налогообложения";

const past = (id: string, title: string, extra: Partial<PageAssistPastV1> = {}) => ({
  id,
  title,
  space: SPACE,
  updated_ms: Date.now() - 3_600_000,
  app: "claude_code",
  model: "claude-sonnet-4-5-extended-reasoning-preview",
  pinned: false,
  ...extra,
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

beforeEach(() => {
  vi.clearAllMocks();
  resetSeq();
  server.refuseArchive = false;
  server.status = status([person(1, "Hi"), reply(2, [text("Hello.")])]);
  server.list = [
    past("c0", "Pricing on the Pro plan"),
    past("c1", "Trip to Lisbon", { app: "open_ai", model: "gpt-5" }),
    past("c2", "Garden plan", { app: "", model: "" }),
  ];
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

afterEach(async () => {
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
  delete document.documentElement.dataset.fontSize;
});

async function openHistory() {
  await page.viewport(400, 820);
  const screen = await render(PanelStage, { profile: PROFILE, onclose: vi.fn() });
  await expect.element(screen.getByRole("textbox", { name: m.assist_placeholder() })).toBeVisible();
  await screen.getByRole("button", { name: m.tool_more() }).click();
  await page.getByRole("menuitem", { name: m.assist_history() }).click();
  await expect
    .element(screen.getByRole("searchbox", { name: m.assist_history_search() }))
    .toBeVisible();
  await expect
    .poll(() => document.querySelectorAll(".sheet .row").length)
    .toBe(server.list.filter((past) => !past.archived).length);
  return screen;
}

const sheet = () => document.querySelector<HTMLElement>(".sheet")!;
const rows = () => [...document.querySelectorAll<HTMLElement>(".sheet .row")];
const titles = () => rows().map((row) => row.querySelector(".title")?.textContent?.trim() ?? "");
const rowOf = (title: string) => rows().find((row) => row.textContent?.includes(title))!;

/** The parts outside the rows that must never move. */
const frame = () => ({
  sheet: rect(sheet()),
  header: rect(sheet().querySelector("header")!),
  search: rect(sheet().querySelector(".search")!),
});

test("search filters by title and by app name, and says when nothing matches", async () => {
  const screen = await openHistory();
  const before = frame();
  const search = screen.getByRole("searchbox", { name: m.assist_history_search() });
  await search.fill("  LISBON ");
  await expect.poll(titles).toEqual(["Trip to Lisbon"]);
  await search.fill("claude code");
  await expect.poll(titles).toEqual(["Pricing on the Pro plan"]);
  await search.fill("nothing like this");
  await expect.element(screen.getByText(m.assist_history_empty_search())).toBeVisible();
  expect(frame()).toEqual(before);
  await search.fill("");
  await expect.poll(() => rows().length).toBe(3);
});

test("each row shows the app mark and model; the row keeps its size in every state", async () => {
  const screen = await openHistory();
  const row = rowOf("Pricing on the Pro plan");
  expect(row.querySelector("svg.provider-mark, .meta svg")).not.toBeNull();
  expect(row.querySelector(".model")?.textContent).toContain("claude-sonnet");
  expect(rowOf("Garden plan").querySelector(".model")).toBeNull();

  const before = { frame: frame(), row: rect(row), others: rows().map(rect) };
  // Hover.
  await page.elementLocator(row).hover();
  expect(rect(row)).toEqual(before.row);
  // Armed delete.
  await screen.getByRole("button", { name: "Delete “Pricing on the Pro plan”" }).click();
  expect(row.dataset.armed).toBeDefined();
  expect(rect(row)).toEqual(before.row);
  await userEvent.keyboard("{Escape}");
  expect(row.dataset.armed).toBeUndefined();
  // Renaming.
  await screen.getByRole("button", { name: m.assist_history_rename() }).first().click();
  const field = screen.getByRole("textbox", { name: m.assist_history_rename_label() });
  await expect.element(field).toHaveFocus();
  expect(rect(rowOf("Pricing") ?? row)).toEqual(before.row);
  await userEvent.keyboard("{Escape}");
  await expect.element(field).not.toBeInTheDocument();
  expect(rows().map(rect)).toEqual(before.others);
  expect(frame()).toEqual(before.frame);
});

test("rename saves with Enter, cancels with Escape, and focus returns to its button", async () => {
  const screen = await openHistory();
  const button = screen.getByRole("button", { name: m.assist_history_rename() }).first();
  await button.click();
  const field = screen.getByRole("textbox", { name: m.assist_history_rename_label() });
  await expect.element(field).toHaveValue("Pricing on the Pro plan");
  await userEvent.keyboard("Thrown away");
  await userEvent.keyboard("{Escape}");
  expect(server.rename).not.toHaveBeenCalled();
  await expect.element(button).toHaveFocus();

  await button.click();
  // Rust keeps at most 60 characters; the field stops there.
  await expect.element(field).toHaveAttribute("maxlength", "60");
  await field.fill("Pro plan, final");
  await userEvent.keyboard("{Enter}");
  await expect
    .poll(() => server.rename.mock.calls.at(-1))
    .toEqual([SPACE, "c0", "Pro plan, final"]);
  await expect.poll(titles).toContain("Pro plan, final");
  await expect.element(button).toHaveFocus();
});

test("pin moves a row first and marks it; unpin puts it back", async () => {
  const screen = await openHistory();
  expect(titles()[0]).toBe("Pricing on the Pro plan");
  const garden = rowOf("Garden plan");
  await page.elementLocator(garden).hover();
  await page.elementLocator(garden).getByRole("button", { name: m.assist_history_pin() }).click();
  await expect.poll(() => server.pin.mock.calls.at(-1)).toEqual([SPACE, "c2", true]);
  await expect.poll(() => titles()[0]).toBe("Garden plan");
  const pinned = rowOf("Garden plan");
  expect(pinned.dataset.pinned).toBeDefined();
  const unpin = page.elementLocator(pinned).getByRole("button", { name: m.assist_history_unpin() });
  await expect.element(unpin).toHaveAttribute("aria-pressed", "true");
  // A pinned row shows its pin without hover.
  await expect.poll(() => getComputedStyle(unpin.element()).opacity).toBe("1");
  await unpin.click();
  await expect.poll(() => titles()[0]).toBe("Pricing on the Pro plan");
  void screen;
});

test("delete needs a second press; Escape or leaving the row backs out", async () => {
  const screen = await openHistory();
  const remove = screen.getByRole("button", { name: "Delete “Trip to Lisbon”" });
  const confirm = screen.getByRole("button", { name: "Click again to delete “Trip to Lisbon”" });
  await remove.click();
  expect(server.remove).not.toHaveBeenCalled();
  // Armed, the button says what the next press does and turns red.
  await expect.element(confirm).toBeVisible();
  const quiet = getComputedStyle(
    screen.getByRole("button", { name: "Delete “Garden plan”" }).element(),
  ).color;
  // The colour eases in over the control's short colour transition.
  await expect.poll(() => getComputedStyle(confirm.element()).color).not.toBe(quiet);
  await userEvent.keyboard("{Escape}");
  // The panel did not take that Escape: the sheet is still open.
  await expect.element(screen.getByRole("searchbox")).toBeVisible();
  await expect.element(remove).toBeVisible();
  await remove.click();
  await screen.getByRole("searchbox").click();
  expect(rowOf("Trip to Lisbon").dataset.armed).toBeUndefined();
  await remove.click();
  await confirm.click();
  await expect.poll(() => server.remove.mock.calls.at(-1)).toEqual([SPACE, "c1"]);
  await expect.poll(titles).not.toContain("Trip to Lisbon");
});

test("archive takes a chat off the list after Rust's yes, with an Undo that brings it back", async () => {
  const screen = await openHistory();
  const before = frame();
  await screen.getByRole("button", { name: "Archive “Trip to Lisbon”" }).click();
  await expect.poll(() => server.archive.mock.calls.at(-1)).toEqual([SPACE, "c1", true]);
  await expect.poll(titles).toEqual(["Pricing on the Pro plan", "Garden plan"]);
  const notice = screen.getByRole("status").filter({ hasText: "Archived “Trip to Lisbon”" });
  await expect.element(notice).toBeVisible();
  expect(frame()).toEqual(before);
  await notice.getByRole("button", { name: m.assist_undo() }).click();
  await expect.poll(() => server.archive.mock.calls.at(-1)).toEqual([SPACE, "c1", false]);
  await expect.poll(titles).toContain("Trip to Lisbon");
  await expect.element(notice).not.toBeInTheDocument();
});

test("a refused archive leaves the row where it is and shows no Undo", async () => {
  server.refuseArchive = true;
  const screen = await openHistory();
  await screen.getByRole("button", { name: "Archive “Garden plan”" }).click();
  await expect.poll(() => server.archive.mock.calls.length).toBe(1);
  expect(titles()).toContain("Garden plan");
  expect(document.querySelector("[data-archive-notice]")).toBeNull();
});

test("the Archived shelf lists archived chats with Unarchive and Delete only", async () => {
  server.list[2]!.archived = true;
  const screen = await openHistory();
  expect(titles()).toEqual(["Pricing on the Pro plan", "Trip to Lisbon"]);
  const before = frame();
  await screen.getByRole("radio", { name: m.assist_history_filter_archived() }).click();
  await expect.poll(titles).toEqual(["Garden plan"]);
  expect(frame()).toEqual(before);
  const row = page.elementLocator(rowOf("Garden plan"));
  await expect.element(row.getByRole("button", { name: "Unarchive “Garden plan”" })).toBeVisible();
  await expect.element(row.getByRole("button", { name: "Delete “Garden plan”" })).toBeVisible();
  for (const absent of [m.assist_history_pin(), m.assist_history_rename()])
    await expect.element(row.getByRole("button", { name: absent })).not.toBeInTheDocument();
  // Exact: "Unarchive “Garden plan”" also contains this name.
  await expect
    .element(row.getByRole("button", { name: "Archive “Garden plan”", exact: true }))
    .not.toBeInTheDocument();

  await row.getByRole("button", { name: "Unarchive “Garden plan”" }).click();
  await expect.poll(() => server.archive.mock.calls.at(-1)).toEqual([SPACE, "c2", false]);
  await expect.element(screen.getByText(m.assist_history_archived_empty())).toBeVisible();
  await screen.getByRole("radio", { name: m.assist_history_filter_chats() }).click();
  await expect.poll(titles).toContain("Garden plan");

  // An archived chat is deleted with the same two presses.
  await screen.getByRole("button", { name: "Archive “Pricing on the Pro plan”" }).click();
  await expect.poll(titles).not.toContain("Pricing on the Pro plan");
  await screen.getByRole("radio", { name: m.assist_history_filter_archived() }).click();
  await expect.poll(titles).toEqual(["Pricing on the Pro plan"]);
  await screen.getByRole("button", { name: "Delete “Pricing on the Pro plan”" }).click();
  await screen
    .getByRole("button", { name: "Click again to delete “Pricing on the Pro plan”" })
    .click();
  await expect.poll(() => server.remove.mock.calls.at(-1)).toEqual([SPACE, "c0"]);
  await expect.element(screen.getByText(m.assist_history_archived_empty())).toBeVisible();
});

test("a row's age is compact and its full date and time is its tooltip", async () => {
  server.list = [
    past("c0", "Fresh", { updated_ms: Date.now() - 20_000 }),
    past("c1", "Minutes", { updated_ms: Date.now() - 15 * 60_000 - 5_000 }),
    past("c2", "Hours", { updated_ms: Date.now() - 8 * 3_600_000 - 5_000 }),
    past("c3", "Days", { updated_ms: Date.now() - 2 * 86_400_000 - 5_000 }),
  ];
  await openHistory();
  const ages = () => rows().map((row) => row.querySelector("time")?.textContent?.trim());
  await expect.poll(ages).toEqual(["now", "15m", "8h", "2d"]);
  for (const time of document.querySelectorAll<HTMLTimeElement>(".sheet .row time"))
    expect(Number.isNaN(Date.parse(time.dateTime))).toBe(false);
});

test("New conversation starts a fresh chat and leaves the history", async () => {
  const screen = await openHistory();
  // The panel's own header has one too; this is the sheet's.
  await page.elementLocator(sheet()).getByRole("button", { name: m.assist_new() }).click();
  await expect.poll(() => server.fresh.mock.calls.length).toBe(1);
  await expect.element(screen.getByRole("searchbox")).not.toBeInTheDocument();
});

test("the keyboard reaches every row action with visible focus", async () => {
  const screen = await openHistory();
  const search = screen.getByRole("searchbox", { name: m.assist_history_search() });
  await search.click();
  await userEvent.tab();
  // The shelf (Chats, Archived) is one stop, on the chosen shelf.
  expect(document.activeElement?.getAttribute("role")).toBe("radio");
  expect(document.activeElement?.getAttribute("aria-checked")).toBe("true");
  await userEvent.tab();
  const first = document.activeElement as HTMLElement;
  expect(first.classList.contains("open")).toBe(true);
  expect(getComputedStyle(first).outlineStyle).not.toBe("none");
  await userEvent.tab();
  const pin = document.activeElement as HTMLElement;
  expect(pin.getAttribute("aria-label")).toBe(m.assist_history_pin());
  // Focus brings the row's actions in (after their fade).
  await expect.poll(() => getComputedStyle(pin).opacity).toBe("1");
  await userEvent.tab();
  expect(document.activeElement?.getAttribute("aria-label")).toBe(m.assist_history_rename());
  await userEvent.keyboard("{Enter}");
  await expect
    .element(screen.getByRole("textbox", { name: m.assist_history_rename_label() }))
    .toHaveFocus();
  await userEvent.keyboard("{Escape}");
  expect(document.activeElement?.getAttribute("aria-label")).toBe(m.assist_history_rename());
  await userEvent.tab();
  expect(document.activeElement?.getAttribute("aria-label")).toBe(
    "Archive “Pricing on the Pro plan”",
  );
  await userEvent.tab();
  expect(document.activeElement?.getAttribute("aria-label")).toBe(
    "Delete “Pricing on the Pro plan”",
  );
  expect(sheet().contains(document.activeElement)).toBe(true);
  await userEvent.tab({ shift: true });
  expect(document.activeElement?.getAttribute("aria-label")).toBe(
    "Archive “Pricing on the Pro plan”",
  );
});

test("German and Russian, dark and light: long titles and models end in an ellipsis inside the row", async () => {
  server.list = [
    past("c0", LONG_DE, { model: "claude-sonnet-4-5-extended-reasoning-preview-20260901" }),
    past("c1", LONG_RU, { pinned: true }),
  ];
  const colours: Record<string, string> = {};
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const tag = `${locale}/${look}`;
      const screen = await openHistory();
      const box = rect(sheet());
      const heights = new Set<number>();
      for (const row of rows()) {
        const r = rect(row);
        heights.add(r.height);
        expect(r.x, tag).toBeGreaterThanOrEqual(box.x);
        expect(r.x + r.width, tag).toBeLessThanOrEqual(box.x + box.width);
        for (const part of row.querySelectorAll<HTMLElement>(".title, .model")) {
          const p = rect(part);
          expect(p.x + p.width, tag).toBeLessThanOrEqual(r.x + r.width);
          if (part.scrollWidth > part.clientWidth + 1)
            expect(getComputedStyle(part).textOverflow, tag).toBe("ellipsis");
        }
        for (const button of row.querySelectorAll("button")) {
          const b = rect(button);
          expect(b.x + b.width, tag).toBeLessThanOrEqual(r.x + r.width);
        }
      }
      expect(heights.size, tag).toBe(1);
      const title = rows()[0]!.querySelector<HTMLElement>(".title")!;
      expect(title.scrollWidth, tag).toBeGreaterThan(title.clientWidth);
      colours[tag] = getComputedStyle(sheet().querySelector(".search")!).backgroundColor;
      await screen.unmount();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});

test("the history follows the text size, and Ask Zephium's own size over it (T-804, T-805)", async () => {
  document.documentElement.dataset.fontSize = "18";
  await openHistory();
  const host = document.querySelector<HTMLElement>(".assist-host")!;
  // Same as app until the person picks a size of its own.
  expect(host.dataset.assistSize).toBe("app");
  const row = rows()[0]!;
  const size = (selector: string) => getComputedStyle(sheet().querySelector(selector)!).fontSize;
  expect(size(".row .title")).toBe("18.5px");
  expect(size(".row .meta")).toBe("14px");
  expect(size(".search input")).toBe("18px");
  // The Chats/Archived switch above the rows reads the same body size.
  expect(size(".shelf .segment")).toBe("18px");
  // Two lines still fit the row's one fixed height.
  const open = row.querySelector<HTMLElement>(".open")!;
  expect(open.scrollHeight).toBeLessThanOrEqual(open.clientHeight);
  expect(rect(row).height).toBe(48);

  // Ask Zephium's own size wins inside the panel only.
  host.dataset.assistSize = "13";
  expect(size(".row .title")).toBe("13.5px");
  expect(size(".row .meta")).toBe("11.5px");
  host.dataset.assistSize = "16";
  expect(size(".row .title")).toBe("16.5px");
  expect(getComputedStyle(document.documentElement).getPropertyValue("--text-body").trim()).toBe(
    "18px",
  );
});
