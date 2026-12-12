import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { formForSlot, place } from "$domain/calendar";
import EventDetails from "../components/EventDetails.svelte";
import EventEditor from "../components/EventEditor.svelte";

// T-794: inside the Calendar side panel the editor and the details share one
// frame (16px from the panel's edges, a title row as wide as the cards),
// switch labels read at the field-label size, and Guests is one label over
// one row of field and Add button.

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const meeting: CalendarOccurrenceV1 = {
  calendar_id: "google",
  uid: "sync",
  recurrence_id: null,
  summary: "Sync",
  description: "Agenda",
  location: "Room 4",
  start: "2026-06-10T09:00:00",
  end: "2026-06-10T10:00:00",
  all_day: false,
  tzid: null,
  color: "#3b82f6",
  status: "confirmed",
  recurring: false,
  read_only: false,
  url: null,
  organizer: null,
  attendees: [{ email: "bob@example.com", name: "Bob", partstat: "accepted" }],
  reminders: [10],
};

type Box = { left: number; right: number; top: number; bottom: number; width: number };
const box = (el: Element): Box => {
  const r = el.getBoundingClientRect();
  return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width };
};
const near = (a: number, b: number) => expect(Math.abs(a - b)).toBeLessThanOrEqual(0.5);
const style = (el: Element) => getComputedStyle(el);

/** A box as wide as the Calendar side panel. */
function panel(): HTMLElement {
  const host = document.createElement("div");
  host.style.width = "320px";
  document.body.append(host);
  return host;
}

async function editor(host: HTMLElement) {
  const start = new Date(2026, 5, 10, 9);
  return render(EventEditor, {
    target: host,
    props: {
      initial: formForSlot("google", start, new Date(2026, 5, 10, 10)),
      editing: false,
      scope: null,
      calendars: [{ id: "google", name: "Gmail", call: "meet" as const }],
      guestsAllowed: true,
      pending: false,
      fault: null,
      onsave: () => {},
      oncancel: () => {},
    },
  });
}

/** The Guests block, once its lazy part is in. */
async function guests(host: HTMLElement): Promise<HTMLElement> {
  await vi.waitFor(() => expect(host.querySelector(".guests")).not.toBeNull());
  return host.querySelector<HTMLElement>(".guests")!;
}

afterEach(async () => {
  await applyLanguage("en");
  document.body.innerHTML = "";
});

test("switch labels are the size and weight of the field labels (T-794)", async () => {
  const host = panel();
  const screen = await editor(host);
  await expect.element(screen.getByLabelText(m.calendar_field_title())).toBeVisible();
  const fieldLabel = Array.from(host.querySelectorAll("label")).find(
    (label) => label.textContent?.trim() === m.calendar_field_title(),
  )!;
  for (const name of [m.calendar_all_day(), m.calendar_call_meet()]) {
    await expect.element(screen.getByRole("switch", { name })).toBeVisible();
    const label = Array.from(host.querySelectorAll("label")).find(
      (item) => item.textContent?.trim() === name,
    )!;
    expect(style(label).fontSize).toBe(style(fieldLabel).fontSize);
    expect(style(label).fontWeight).toBe(style(fieldLabel).fontWeight);
  }
});

test("the editor's title row lines up with its cards and has no rule (T-794)", async () => {
  const host = panel();
  const screen = await editor(host);
  const form = screen.getByRole("form", { name: m.calendar_new_title() }).element();
  const header = form.querySelector("header")!;
  const card = form.querySelector(".group")!;
  const title = header.querySelector("h2")!;
  const close = screen.getByRole("button", { name: m.calendar_cancel() }).first().element();

  near(box(title).left, box(card).left);
  near(box(close).right, box(card).right);
  near(box(card).left - box(form).left, 16);
  near(box(form).right - box(card).right, 16);
  expect(style(header).borderBottomStyle).toBe("none");
  // The first card follows the title row at the cards' own gap.
  near(box(card).top - box(header).bottom, 10);
});

test("Guests is one label over the field and its Add button on one row (T-794)", async () => {
  const host = panel();
  const screen = await editor(host);
  const block = await guests(host);

  // One visible label: the block's, which also names the field and the group.
  const visible = Array.from(block.querySelectorAll<HTMLElement>("label, span, legend")).filter(
    (el) =>
      el.textContent?.trim() === m.calendar_guests() && el.getBoundingClientRect().width > 1,
  );
  expect(visible).toHaveLength(1);
  await expect.element(screen.getByRole("group", { name: m.calendar_guests() })).toBeVisible();
  const field = screen.getByRole("textbox", { name: m.calendar_guests() });
  const add = screen.getByRole("button", { name: m.calendar_guest_add() });

  const input = box(field.element());
  const button = box(add.element());
  near(input.top, button.top);
  near(input.bottom, button.bottom);
  expect(button.left).toBeGreaterThan(input.right);
  near(button.right, box(block).right);

  // The ordinary secondary button: disabled only while the field is empty.
  await expect.element(add).toHaveAttribute("data-variant", "secondary");
  await expect.element(add).toBeDisabled();
  // Dimmed while disabled (the opacity eases, so wait for it to settle).
  await vi.waitFor(() => expect(Number(style(add.element()).opacity)).toBeLessThan(1));
  await field.fill("   ");
  await expect.element(add).toBeDisabled();
  await field.fill("bob@example.com");
  await expect.element(add).toBeEnabled();
  await vi.waitFor(() => expect(style(add.element()).opacity).toBe("1"));
  await add.click();
  await expect.element(screen.getByText("bob@example.com")).toBeVisible();
  await expect.element(field).toHaveValue("");
  await expect.element(add).toBeDisabled();
});

test("a wrong address keeps the Add button level with the field (T-794)", async () => {
  const host = panel();
  const screen = await editor(host);
  await guests(host);
  const field = screen.getByRole("textbox", { name: m.calendar_guests() });
  const add = screen.getByRole("button", { name: m.calendar_guest_add() });
  await field.fill("nope");
  await add.click();
  await expect.element(screen.getByText(m.calendar_guest_invalid())).toBeVisible();
  await expect.element(field).toHaveAttribute("aria-invalid", "true");
  near(box(field.element()).top, box(add.element()).top);
});

test("the Guests row fits a 320px panel in German and Russian (T-794)", async () => {
  for (const lang of ["de", "ru"] as const) {
    await applyLanguage(lang);
    const host = panel();
    const screen = await editor(host);
    const block = await guests(host);
    const add = screen.getByRole("button", { name: m.calendar_guest_add() }).element();
    const field = screen.getByRole("textbox", { name: m.calendar_guests() }).element();
    expect(add.scrollWidth).toBeLessThanOrEqual(add.clientWidth + 1);
    expect(box(add).right).toBeLessThanOrEqual(box(block).right + 0.5);
    expect(box(field).width).toBeGreaterThanOrEqual(100);
    for (const name of [m.calendar_all_day(), m.calendar_call_meet()]) {
      const label = Array.from(host.querySelectorAll("label")).find(
        (item) => item.textContent?.trim() === name,
      )!;
      expect(box(label).right).toBeLessThanOrEqual(box(host).right + 0.5);
    }
    screen.unmount();
    host.remove();
  }
});

test("the details use the editor's frame, cards and labels (T-794)", async () => {
  const detailsHost = panel();
  await render(EventDetails, {
    target: detailsHost,
    props: {
      event: place(meeting)!,
      calendarName: "Gmail",
      pending: false,
      fault: null,
      onedit: () => {},
      ondelete: () => {},
      onjoin: () => {},
      task: "idle",
      ontask: () => {},
      onclose: () => {},
    },
  });
  const editorHost = panel();
  const screen = await editor(editorHost);
  await expect.element(screen.getByLabelText(m.calendar_field_title())).toBeVisible();

  const details = detailsHost.querySelector<HTMLElement>(".details")!;
  const header = details.querySelector("header")!;
  const cards = Array.from(details.querySelectorAll<HTMLElement>(".group"));
  // When and calendar, then where, notes, reminder and guests.
  expect(cards).toHaveLength(2);
  const editorCard = editorHost.querySelector<HTMLElement>(".group")!;
  const editorHeader = editorHost.querySelector("header")!;

  near(box(cards[0]!).left - box(details).left, 16);
  near(box(details).right - box(cards[0]!).right, 16);
  near(box(header).top - box(details).top, box(editorHeader).top - box(editorHost).top);
  near(box(header).bottom - box(header).top, box(editorHeader).bottom - box(editorHeader).top);
  for (const card of cards) {
    expect(style(card).borderTopLeftRadius).toBe(style(editorCard).borderTopLeftRadius);
    expect(style(card).backgroundColor).toBe(style(editorCard).backgroundColor);
    near(box(card).width, box(editorCard).width);
  }

  // Each fact is labelled like a field in the editor.
  const fieldLabel = Array.from(editorHost.querySelectorAll("label")).find(
    (label) => label.textContent?.trim() === m.calendar_field_title(),
  )!;
  const terms = Array.from(details.querySelectorAll("dt"));
  expect(terms.map((term) => term.textContent?.trim())).toEqual([
    m.calendar_field_location(),
    m.calendar_field_notes(),
    m.calendar_field_reminder(),
    m.calendar_attendees(),
  ]);
  for (const term of terms) {
    expect(style(term).fontSize).toBe(style(fieldLabel).fontSize);
    expect(style(term).fontWeight).toBe(style(fieldLabel).fontWeight);
  }
});

test("an event with nothing more to say shows one card (T-794)", async () => {
  const host = panel();
  await render(EventDetails, {
    target: host,
    props: {
      event: place({
        ...meeting,
        description: "",
        location: "",
        attendees: [],
        reminders: [],
      })!,
      calendarName: "Gmail",
      pending: false,
      fault: null,
      onedit: () => {},
      ondelete: () => {},
      onjoin: () => {},
      task: "idle",
      ontask: () => {},
      onclose: () => {},
    },
  });
  await vi.waitFor(() => expect(host.querySelector(".details")).not.toBeNull());
  expect(host.querySelectorAll(".group")).toHaveLength(1);
  expect(host.querySelector("dl")).toBeNull();
});
