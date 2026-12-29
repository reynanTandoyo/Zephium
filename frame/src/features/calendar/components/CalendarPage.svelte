<!--
  Calendar as a full-window mode: a sidebar with the month navigator and the
  calendars, the day, week, month or agenda view in the middle, and one panel on
  the side for an event's details, the editor, or the accounts. State owned by
  Rust is read through `$domain/calendar`; this page keeps only the view, the
  date and which panel is open.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    Add01Icon,
    ArrowLeft01Icon,
    ArrowRight01Icon,
    Calendar01Icon,
    RefreshIcon,
    TaskDone01Icon,
  } from "@hugeicons/core-free-icons";
  import { preferences } from "$domain/preferences";
  import * as m from "$shared/i18n/messages";
  import { isComposing } from "$shared/lib/keyboard";
  import Button from "$shared/ui/Button";
  import EmptyState from "$shared/ui/EmptyState";
  import LazyView from "$shared/ui/LazyView";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { ContextMenu, type MenuAction, type MenuEntry } from "$shared/ui/Menu";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import { meetingLink } from "$domain/calendar-agenda";
  import {
    addDays,
    inLocalTime,
    calendar,
    calendarGroups,
    calendarIncoming,
    defaultCalendarId,
    editPolicy,
    canMoveCalendar,
    eventOpen,
    newEvent,
    linkId,
    parseCalendarTime,
    parseDayKey,
    taskInputOf,
    formForSlot,
    formFromEvent,
    formToDraft,
    movedForm,
    placeAll,
    rangeOf,
    customDayCount,
    rememberCalendar,
    calendarPasswordRequest,
    startOfDay,
    stepAnchor,
    visibleDays,
    type CalendarFault,
    type CalendarView,
    type DraggedTask,
    type EventForm,
    type PlacedEvent,
    type QuickResult,
    type QuickSlot,
    type Scope,
  } from "$domain/calendar";
  import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
  import { tabs } from "$domain/tabs";
  import { firstWeekday } from "$domain/time";
  import AgendaList from "./AgendaList.svelte";
  import CalendarList from "./CalendarList.svelte";
  import CalendarTitle from "./CalendarTitle.svelte";
  import EventDetails from "./EventDetails.svelte";
  import EventSearch from "./EventSearch.svelte";
  import EventEditor from "./EventEditor.svelte";
  import GoToDate from "./GoToDate.svelte";
  import MiniMonth from "./MiniMonth.svelte";
  import MonthGrid from "./MonthGrid.svelte";
  import TimeGrid, { type Placeholder } from "./TimeGrid.svelte";
  import { faultText, viewTitles } from "../lib/format";
  import { withUniqueIds } from "../lib/keys";
  import { eventMenu, slotMenu, type CalendarContextTarget } from "../lib/menus";

  let { onopenaccounts: _onopenaccounts }: { onopenaccounts?: () => void } = $props();

  type IncomingFileItem = Extract<
    NonNullable<ReturnType<typeof calendarIncoming.pending>>,
    { kind: "file" }
  >;

  type SlotUpdate = { seq: number; start: Date; end: Date; allDay: boolean };

  type Panel =
    | { kind: "details"; id: string }
    | {
        kind: "editor";
        editing: PlacedEvent | null;
        scope: Scope | null;
        form: EventForm;
        slot?: SlotUpdate;
      }
    | { kind: "scope"; action: "edit" | "move" | "delete"; event: PlacedEvent; start: Date | null }
    | { kind: "accounts"; feed?: string }
    | { kind: "incoming"; file: IncomingFileItem }
    | { kind: "keys" }
    | { kind: "look"; id: string }
    | { kind: "tasks" };

  // Weeks start on the day chosen in Settings > General, else where the
  // locale says; counted from Sunday as 0.
  const firstDay = $derived(firstWeekday());

  const view = $derived(calendar.view());
  const anchor = $derived(startOfDay(calendar.anchor()));
  let panel = $state<Panel | null>(null);
  let panelFault = $state<CalendarFault | null>(null);
  let moveFault = $state<CalendarFault | null>(null);
  let panelElement = $state<HTMLElement>();
  let pageElement = $state<HTMLElement>();
  let viewElement = $state<HTMLElement>();
  let mainWidth = $state(window.innerWidth);

  // The outcome of a dropped .ics import (T-728), shown in the toolbar for a while.
  let fileNote = $state<string | null>(null);
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  function showNote(text: string) {
    fileNote = text;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (fileNote = null), 6000);
  }

  async function importDropped(target: string, paths: readonly string[]) {
    let added = 0;
    let skipped = 0;
    for (const path of paths) {
      const result = await calendar.importDropped(target, path);
      if (!result.ok) {
        showNote(faultText(result.error));
        return;
      }
      added += result.value.added;
      skipped += result.value.skipped;
    }
    showNote(m.calendar_imported({ added, skipped }));
  }

  // .ics files dropped on the page are imported: into the calendar whose row
  // they land on when it takes events, else into the usual one. Rust reads
  // only paths of the latest native drop.
  const MAX_DROPPED_FILES = 4;
  $effect(() => {
    const dropped = (event: Event) => {
      const detail = (event as CustomEvent<{ paths?: unknown; x?: unknown; y?: unknown }>).detail;
      if (!pageElement || typeof detail?.x !== "number" || typeof detail.y !== "number") return;
      const box = pageElement.getBoundingClientRect();
      const inside =
        detail.x >= box.left &&
        detail.x <= box.right &&
        detail.y >= box.top &&
        detail.y <= box.bottom;
      if (!inside || !Array.isArray(detail.paths)) return;
      const paths = detail.paths
        .filter((path): path is string => typeof path === "string" && /\.ics$/iu.test(path))
        .slice(0, MAX_DROPPED_FILES);
      if (paths.length === 0) return;
      const row = document
        .elementFromPoint(detail.x, detail.y)
        ?.closest<HTMLElement>("[data-calendar-id]");
      const target =
        writable.find((entry) => entry.id === row?.dataset.calendarId)?.id ?? defaultCalendar();
      if (target) void importDropped(target, paths);
    };
    window.addEventListener("zephium:work-paths-dropped", dropped);
    return () => {
      window.removeEventListener("zephium:work-paths-dropped", dropped);
      clearTimeout(noteTimer);
    };
  });
  let opener: HTMLElement | null = null;
  let wasOpen = false;

  onMount(() => {
    void calendar.init();
    return () => {
      eventOpen.clear();
      calendarIncoming.clear();
      newEvent.clear();
      calendar.release();
    };
  });

  // The N-day view's span (T-720), from Settings > Calendar.
  const dayCount = $derived(customDayCount(preferences.value("calendar.custom_days")));
  const days = $derived(visibleDays(view, anchor, firstDay, dayCount));
  $effect(() => {
    const range = rangeOf(view, anchor, firstDay, dayCount);
    void calendar.setRange(range.fromText, range.toText);
  });

  const placed = $derived(withUniqueIds(placeAll(calendar.occurrences())));
  const writable = $derived(calendar.writableCalendars());
  // Writable calendars grouped by account, in account order: the editor's
  // picker shows the account above its calendars.
  const calendarChoices = $derived(calendarGroups(calendar.accounts(), calendar.calendars()));
  const editorCalendars = $derived(
    calendarChoices.flatMap((group) => {
      const kind = calendar.accounts().find((account) => account.id === group.account.id)?.kind;
      const oneReminder = kind === "microsoft";
      // Google and Microsoft make a call when asked; CalDAV cannot (T-729).
      const call: "meet" | "teams" | null =
        kind === "google" ? "meet" : kind === "microsoft" ? "teams" : null;
      return group.calendars.map((entry) => ({
        ...entry,
        accountLabel: group.account.label,
        oneReminder,
        call,
      }));
    }),
  );
  const calendarName = (id: string) =>
    calendar.calendars().find((entry) => entry.id === id)?.name ?? "";

  const shown = $derived.by(() => {
    if (panel?.kind !== "details") return null;
    const id = panel.id;
    return placed.find((event) => event.id === id) ?? null;
  });
  const selectedId = $derived(panel?.kind === "details" ? panel.id : null);
  const lookEntry = $derived.by(() => {
    const id = panel?.kind === "look" ? panel.id : null;
    return id === null ? null : (calendar.calendars().find((item) => item.id === id) ?? null);
  });
  const open = $derived(panel !== null && (panel.kind !== "details" || shown !== null));
  const empty = $derived(calendar.listState() === "ready" && calendar.accounts().length === 0);

  $effect(() => {
    const kind = open && panel ? panel.kind : null;
    if (kind && !wasOpen) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    if (kind && panelElement) {
      const target = panelElement;
      void tick().then(() => {
        if (!target.isConnected) return;
        const first =
          target.querySelector<HTMLElement>(
            "input:not([disabled]), textarea:not([disabled]), select:not([disabled])",
          ) ??
          target.querySelector<HTMLElement>(
            "button:not([disabled]), [href], [tabindex]:not([tabindex='-1'])",
          );
        (first ?? target).focus();
      });
    } else if (!kind && wasOpen) {
      const returnTo = opener;
      opener = null;
      if (returnTo?.isConnected) void tick().then(() => returnTo.focus());
    }
    wasOpen = kind !== null;
  });

  const titles = $derived(viewTitles(view, days, anchor));
  const viewOptions = $derived([
    { value: "day", label: m.calendar_view_day() },
    { value: "days", label: m.calendar_view_days({ count: dayCount }) },
    { value: "week", label: m.calendar_view_week() },
    { value: "month", label: m.calendar_view_month() },
    { value: "year", label: m.calendar_view_year() },
    { value: "agenda", label: m.calendar_view_agenda() },
  ]);

  const go = (day: Date) => calendar.setAnchor(startOfDay(day));
  const step = (direction: 1 | -1) =>
    calendar.setAnchor(stepAnchor(view, anchor, direction, dayCount));
  let goingTo = $state(false);
  const today = () => go(new Date());

  function close() {
    panel = null;
    panelFault = null;
  }

  // Quick add (T-719): a click on an empty slot opens a small card beside it
  // instead of the full editor, unless switched off in Settings.
  type Quick = { slot: QuickSlot; current: QuickResult; calendarId: string };
  let quick = $state<Quick | null>(null);
  let quickFault = $state<CalendarFault | null>(null);
  let quickHeight = $state(0);
  let quickPlace = $state({ top: 8, left: 8 });

  function slotClicked(start: Date, end: Date, allDay = false) {
    const newEditor = panel?.kind === "editor" && panel.editing === null;
    if (newEditor || preferences.value("calendar.quick_create") === "false") {
      draftEvent(start, end, allDay);
      return;
    }
    const calendarId = quick?.calendarId ?? defaultCalendar();
    if (!calendarId) return;
    panel = null;
    quickFault = null;
    const slot = { start, end, allDay };
    quick = { slot, current: { ...slot, title: "" }, calendarId };
  }

  /** Guests are the organizer's to change (T-718): a new event, or one
   *  without an organizer or organized from this calendar's account. */
  function guestsAllowed(event: PlacedEvent | null, calendarId: string): boolean {
    const organizer = event?.occurrence.organizer;
    if (!organizer) return true;
    const account = calendar.calendars().find((entry) => entry.id === calendarId)?.account_id;
    const own = calendar.accounts().find((entry) => entry.id === account)?.username ?? "";
    return own !== "" && own.toLowerCase() === organizer.email.toLowerCase();
  }

  function closeQuick() {
    quick = null;
    quickFault = null;
  }

  /** The new event as the quick card reads it, as a draft for the backend. */
  function quickDraft(result: QuickResult, calendarId: string): CalendarEventDraftV1 | null {
    const form = formForSlot(calendarId, result.start, result.end, result.allDay);
    const draft = formToDraft({ ...form, summary: result.title });
    return draft.ok ? draft.draft : null;
  }

  async function saveQuick(result: QuickResult) {
    const current = quick;
    if (!current) return;
    const draft = quickDraft(result, current.calendarId);
    if (!draft) {
      quickFault = "invalid_input";
      return;
    }
    quickFault = null;
    const created = await calendar.createEvent(current.calendarId, draft);
    if (quick !== current) return;
    if (!created.ok) {
      quickFault = created.error;
      return;
    }
    closeQuick();
  }

  /** Carries the quick card into the full editor, with what it read. */
  function moreQuick(result: QuickResult) {
    const current = quick;
    if (!current) return;
    closeQuick();
    panelFault = null;
    const form = formForSlot(current.calendarId, result.start, result.end, result.allDay);
    panel = {
      kind: "editor",
      editing: null,
      scope: null,
      form: { ...form, summary: result.title },
      slot: { seq: 0, start: result.start, end: result.end, allDay: result.allDay },
    };
  }

  // The card goes when anything else opens, or the view has no time grid.
  $effect(() => {
    if (panel !== null || !["day", "days", "week"].includes(view)) closeQuick();
  });

  // Beside the placeholder, kept inside the view: after it when there is
  // room, else before it.
  $effect(() => {
    if (!quick || !viewElement) return;
    void [quick.current.start, quick.current.end, quick.current.allDay, quickHeight];
    const host = viewElement;
    const frame = requestAnimationFrame(() => {
      const mark = host.querySelector<HTMLElement>(".placeholder");
      const box = host.getBoundingClientRect();
      const width = 300;
      const gap = 8;
      const last = Math.max(gap, box.width - width - gap);
      if (!mark) {
        quickPlace = { top: gap, left: last };
        return;
      }
      const at = mark.getBoundingClientRect();
      const after = at.right - box.left + gap;
      const before = at.left - box.left - width - gap;
      const left = after + width <= box.width - gap ? after : before >= gap ? before : last;
      const lowest = Math.max(gap, box.height - quickHeight - gap);
      quickPlace = { top: Math.min(Math.max(gap, at.top - box.top), lowest), left };
    });
    return () => cancelAnimationFrame(frame);
  });

  function show(event: PlacedEvent) {
    panelFault = null;
    panel = { kind: "details", id: event.id };
  }

  /** The calendar a new event was last saved to, else the first writable
   *  calendar of the first account. */
  const defaultCalendar = () => defaultCalendarId(calendarChoices);

  function draftEvent(start: Date, end: Date, allDay = false) {
    if (panel?.kind === "editor" && panel.editing === null) {
      panelFault = null;
      const next = formForSlot(panel.form.calendarId, start, end, allDay);
      panel.form = {
        ...panel.form,
        allDay: next.allDay,
        startDate: next.startDate,
        startTime: next.startTime,
        endDate: next.endDate,
        endTime: next.endTime,
      };
      panel.slot = { seq: (panel.slot?.seq ?? 0) + 1, start, end, allDay };
      return;
    }
    const calendarId = defaultCalendar();
    if (!calendarId) return;
    panelFault = null;
    panel = {
      kind: "editor",
      editing: null,
      scope: null,
      form: formForSlot(calendarId, start, end, allDay),
      slot: { seq: 0, start, end, allDay },
    };
  }

  /** The new event's editor changed its draft: the placeholder follows it. */
  function followDraft(form: EventForm) {
    if (panel?.kind === "editor" && panel.editing === null) panel.form = form;
  }

  const minutesOf = (text: string): number | null => {
    const match = /^(\d{2}):(\d{2})$/u.exec(text);
    if (!match) return null;
    const [hours, minutes] = [Number(match[1]), Number(match[2])];
    return hours < 24 && minutes < 60 ? hours * 60 + minutes : null;
  };

  /** The new event being drafted, drawn on the grid while its editor is open;
   *  null for an existing event or a range the editor would refuse. */
  const placeholder = $derived.by((): Placeholder | null => {
    if (quick) {
      const { title, start, end, allDay } = quick.current;
      const id = quick.calendarId;
      const color = calendar.calendars().find((entry) => entry.id === id)?.color ?? null;
      return end.getTime() >= start.getTime() ? { title, color, start, end, allDay } : null;
    }
    if (panel?.kind !== "editor" || panel.editing !== null) return null;
    const form = inLocalTime(panel.form);
    const first = parseDayKey(form.startDate);
    const last = parseDayKey(form.endDate);
    if (!first || !last) return null;
    const color = calendar.calendars().find((entry) => entry.id === form.calendarId)?.color ?? null;
    const base = { title: form.summary.trim(), color };
    if (form.allDay) {
      const end = addDays(last, 1);
      return end.getTime() > first.getTime() ? { ...base, start: first, end, allDay: true } : null;
    }
    const from = minutesOf(form.startTime);
    const to = minutesOf(form.endTime);
    if (from === null || to === null) return null;
    const start = new Date(first.getFullYear(), first.getMonth(), first.getDate(), 0, from);
    const end = new Date(last.getFullYear(), last.getMonth(), last.getDate(), 0, to);
    return end.getTime() >= start.getTime() ? { ...base, start, end, allDay: false } : null;
  });

  /** An hour starting at the next full hour, on the day being viewed. */
  function createNow() {
    const day = startOfDay(anchor);
    const hour = Math.min(22, new Date().getHours() + 1);
    const start = new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour);
    draftEvent(start, new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour + 1));
  }

  function createOnDay(day: Date) {
    const start = new Date(day.getFullYear(), day.getMonth(), day.getDate(), 9);
    draftEvent(start, new Date(start.getTime() + 3_600_000));
  }

  const repeats = (event: PlacedEvent) => event.occurrence.recurring;

  /** A repeating event asks which events first; a single one goes straight on. */
  function ask(action: "edit" | "move" | "delete", event: PlacedEvent, start: Date | null = null) {
    if (editPolicy(event.occurrence) !== "edit") return;
    panelFault = null;
    panel = { kind: "scope", action, event, start };
  }

  function openEditor(event: PlacedEvent, scope: Scope | null) {
    panelFault = null;
    panel = { kind: "editor", editing: event, scope, form: formFromEvent(event, scope ?? "this") };
  }

  /** A new event with another one's fields (T-723), in its calendar when that
   *  takes new events, else in the usual one. Nothing is saved until Save. */
  function duplicate(event: PlacedEvent) {
    const own = writable.some((entry) => entry.id === event.occurrence.calendar_id);
    const calendarId = own ? event.occurrence.calendar_id : defaultCalendar();
    if (!calendarId) return;
    const form = formFromEvent(event, event.occurrence.recurring ? "all" : "this");
    panelFault = null;
    panel = { kind: "editor", editing: null, scope: null, form: { ...form, calendarId } };
  }

  // Backspace or Delete on an open event asks first (T-730): a repeating one
  // asks which events, a single one shows the details panel's own question.
  let confirmDelete = $state(false);
  function deleteByKey(event: PlacedEvent) {
    if (editPolicy(event.occurrence) !== "edit") return;
    if (repeats(event)) ask("delete", event);
    else confirmDelete = true;
  }

  function edit(event: PlacedEvent) {
    if (editPolicy(event.occurrence) !== "edit") return;
    if (repeats(event)) ask("edit", event);
    else openEditor(event, null);
  }

  /** One native write for an existing event: the occurrence when the scope is
   *  `this`, otherwise the event (the whole series when it repeats). */
  function write(event: PlacedEvent, scope: Scope | null, draft: CalendarEventDraftV1) {
    const { calendar_id: id, uid, recurrence_id: instance } = event.occurrence;
    return scope === "this" && instance !== null
      ? calendar.updateOccurrence(id, uid, instance, draft)
      : calendar.updateEvent(id, uid, draft);
  }

  async function transferEvent(
    from: PlacedEvent["occurrence"],
    calendarId: string,
    draft: CalendarEventDraftV1,
    keepOriginal: boolean,
  ): Promise<{ ok: true } | { ok: false; error: CalendarFault }> {
    // Moving to another calendar (T-723): the copy is written first, so a
    // failure never loses the event; then the original goes.
    if (!canMoveCalendar(from)) return { ok: false, error: "read_only" };
    const copied = await calendar.createEvent(calendarId, draft);
    if (!copied.ok) return { ok: false, error: copied.error };
    if (keepOriginal) return { ok: true };
    const removed = await calendar.deleteEvent(from.calendar_id, from.uid);
    if (!removed.ok) return { ok: false, error: removed.error };
    return { ok: true };
  }

  async function save(calendarId: string, draft: CalendarEventDraftV1) {
    const current = panel;
    if (current?.kind !== "editor") return;
    panelFault = null;
    const from = current.editing?.occurrence;
    if (current.editing && from && calendarId !== from.calendar_id) {
      if (!canMoveCalendar(from)) return;
      const moved = await transferEvent(from, calendarId, draft, false);
      if (!moved.ok) {
        panelFault = moved.error;
        return;
      }
      if (panel === current) close();
      return;
    }
    const result = current.editing
      ? await write(current.editing, current.scope, draft)
      : await calendar.createEvent(calendarId, draft);
    if (!result.ok) {
      panelFault = result.error;
      return;
    }
    if (!current.editing) {
      // The next new event starts where this one went.
      const account = calendar.calendars().find((entry) => entry.id === calendarId)?.account_id;
      if (account) rememberCalendar(account, calendarId);
    }
    if (panel === current) close();
  }

  async function remove(event: PlacedEvent, scope: Scope | null) {
    panelFault = null;
    const { calendar_id: id, uid, recurrence_id: instance } = event.occurrence;
    const result =
      scope === "this" && instance !== null
        ? await calendar.deleteOccurrence(id, uid, instance)
        : await calendar.deleteEvent(id, uid);
    if (!result.ok) {
      panelFault = result.error;
      return;
    }
    close();
  }

  async function performMove(event: PlacedEvent, start: Date, scope: Scope | null) {
    moveFault = null;
    const result = formToDraft(movedForm(event, start, scope ?? "this"));
    if (!result.ok) {
      moveFault = "invalid_input";
      return;
    }
    const saved = await write(event, scope, result.draft);
    if (!saved.ok) moveFault = saved.error;
  }

  function move(event: PlacedEvent, start: Date) {
    if (repeats(event)) ask("move", event, start);
    else void performMove(event, start, null);
  }

  function choose(scope: Scope) {
    const current = panel;
    if (current?.kind !== "scope") return;
    if (current.action === "edit") openEditor(current.event, scope);
    else if (current.action === "delete") void remove(current.event, scope);
    else if (current.start) {
      close();
      void performMove(current.event, current.start, scope);
    }
  }

  // A task made from an event, kept by event for as long as the page shows.
  let taskStates = $state<Record<string, "pending" | "done" | "exists" | "failed">>({});

  async function makeTask(event: PlacedEvent) {
    const profile = tabs.profile();
    if (
      !profile ||
      taskStates[event.id] === "pending" ||
      taskStates[event.id] === "done" ||
      taskStates[event.id] === "exists"
    )
      return;
    taskStates[event.id] = "pending";
    const input = taskInputOf(event);
    // Tasks are only loaded when one is made, and a task already linked to
    // the event (made before a reload) is not made again.
    taskStates[event.id] = await import("$domain/resources")
      .then(async ({ findLinkedTask, taskSession }) => {
        const found = await findLinkedTask(profile.id, input.context?.url ?? "", input.title);
        if (!found.ok) return "failed" as const;
        if (found.id !== null) return "exists" as const;
        const id = await taskSession(profile.id, "calendar").create(input);
        return id ? ("done" as const) : ("failed" as const);
      })
      .catch(() => "failed" as const);
  }

  // Time blocking (T-724): the open Tasks drawer hands the grid its drop.
  let dropTask = $state<((task: DraggedTask, start: Date) => void) | undefined>();

  // Another surface asked for an event: go to its day, then show it once the
  // day's events are in.
  $effect(() => {
    const link = eventOpen.pending();
    if (!link) return;
    const at = parseCalendarTime(link.at);
    if (at) calendar.setAnchor(startOfDay(at));
  });
  $effect(() => {
    const link = eventOpen.pending();
    if (!link) return;
    const id = linkId(link);
    const found = placed.find((event) => event.id === id);
    if (!found) return;
    show(found);
    eventOpen.clear();
  });

  // Another surface (Mail, T-713) asked for a new event: once a calendar can
  // take it, the editor opens on the next hour today with its words filled in.
  $effect(() => {
    const request = newEvent.pending();
    if (!request || !defaultCalendar()) return;
    newEvent.clear();
    const now = new Date();
    calendar.setAnchor(startOfDay(now));
    const hour = Math.min(22, now.getHours() + 1);
    const start = new Date(now.getFullYear(), now.getMonth(), now.getDate(), hour);
    draftEvent(start, new Date(start.getTime() + 3_600_000));
    if (panel?.kind === "editor" && panel.editing === null) {
      panel.form = { ...panel.form, summary: request.summary, description: request.description };
    }
  });

  // An outside webcal link (T-1542) opens the accounts panel on its subscribe
  // step with the address filled in; an outside file (T-1543) asks which
  // calendar takes it. The item is taken so it opens only once.
  $effect(() => {
    const item = calendarIncoming.pending();
    if (item?.kind === "subscribe") {
      panel = { kind: "accounts", feed: item.url };
      calendarIncoming.clear();
    } else if (item?.kind === "file") {
      panel = { kind: "incoming", file: item };
      calendarIncoming.clear();
    }
  });

  /** Writes the outside file only now, on the person's yes. */
  async function importIncoming(target: string): Promise<CalendarFault | null> {
    const current = panel;
    const result = await calendar.importIncoming(target);
    if (!result.ok) return result.error;
    if (panel === current) close();
    showNote(m.calendar_imported({ added: result.value.added, skipped: result.value.skipped }));
    return null;
  }

  async function join(url: string) {
    panelFault = (await calendar.openLink(url)) ? null : "unavailable";
  }

  // Right-click menu for events and empty slots (T-904).
  let contextMenu = $state<ContextMenu | null>(null);
  let contextTarget = $state<CalendarContextTarget | null>(null);
  let contextLabel = $state("");
  let contextActions = $state<MenuAction[]>([]);
  let contextEntries = $state<MenuEntry[]>([]);

  function openContext(target: CalendarContextTarget, event: MouseEvent | KeyboardEvent) {
    contextTarget = target;
    if (target.kind === "event") {
      const occ = target.event.occurrence;
      const moveTargets = canMoveCalendar(occ)
        ? writable
            .filter((entry) => entry.id !== occ.calendar_id)
            .map((entry) => ({ id: entry.id, name: entry.name }))
        : [];
      const built = eventMenu({
        editable: editPolicy(occ) === "edit",
        canCreate: writable.length > 0,
        meeting: meetingLink(occ) !== null,
        tasks: Boolean(tabs.profile()),
        moveTargets,
      });
      contextLabel = occ.summary || m.calendar_untitled();
      contextActions = built.actions;
      contextEntries = built.entries;
    } else {
      const built = slotMenu({ canCreate: writable.length > 0 });
      contextLabel = m.mode_calendar();
      contextActions = built.actions;
      contextEntries = built.entries;
    }
    contextMenu?.open(event);
  }

  async function moveOrCopy(event: PlacedEvent, calendarId: string, keepOriginal: boolean) {
    moveFault = null;
    const built = formToDraft({ ...formFromEvent(event, "all"), calendarId });
    if (!built.ok) {
      moveFault = "invalid_input";
      return;
    }
    const result = await transferEvent(event.occurrence, calendarId, built.draft, keepOriginal);
    if (!result.ok) moveFault = result.error;
  }

  function contextChose(id: string) {
    const target = contextTarget;
    if (!target) return;
    if (target.kind === "event") {
      const event = target.event;
      if (id === "open") show(event);
      else if (id === "edit") edit(event);
      else if (id === "duplicate") duplicate(event);
      else if (id === "join") {
        const link = meetingLink(event.occurrence);
        if (link) void join(link.url);
      } else if (id === "delete") {
        show(event);
        void tick().then(() => deleteByKey(event));
      } else if (id === "task") void makeTask(event);
      else if (id === "copy_title") {
        void navigator.clipboard
          ?.writeText(event.occurrence.summary || m.calendar_untitled())
          .catch(() => {});
      } else if (id.startsWith("move:")) {
        void moveOrCopy(event, id.slice(5), false);
      } else if (id.startsWith("copy:")) {
        void moveOrCopy(event, id.slice(5), true);
      }
      return;
    }
    if (id === "new") {
      if (target.allDay && view === "month") createOnDay(target.start);
      else slotClicked(target.start, target.end, target.allDay);
    } else if (id === "day") {
      go(target.start);
      calendar.setView("day");
    } else if (id === "today") {
      today();
    }
  }

  function chooseView(next: string) {
    calendar.setView(next as CalendarView);
  }

  const SHORTCUTS: Record<string, CalendarView> = {
    d: "day",
    x: "days",
    w: "week",
    m: "month",
    y: "year",
    a: "agenda",
  };

  function keydown(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    if (event.key === "Escape" && quick && !isComposing(event)) {
      event.preventDefault();
      closeQuick();
      return;
    }
    if (event.key === "Escape" && panel && !isComposing(event)) {
      event.preventDefault();
      close();
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const target = event.target as HTMLElement | null;
    // Fields keep every key. Groups that use the arrows themselves keep those.
    if (target?.closest("input, textarea, select, [contenteditable]")) return;
    const arrow = event.key.startsWith("Arrow");
    if (
      arrow &&
      target?.closest("[role='radiogroup'], [role='listbox'], [role='combobox'], .panel, .sidebar")
    )
      return;
    const key = event.key.toLowerCase();
    if (event.key === "ArrowLeft" || event.key === "ArrowUp") step(-1);
    else if (event.key === "ArrowRight" || event.key === "ArrowDown") step(1);
    else if (key === "t") today();
    else if (key === "n" || key === "j") step(1);
    else if (key === "p" || key === "k") step(-1);
    else if (event.key === "?") panel = panel?.kind === "keys" ? null : { kind: "keys" };
    else if ((event.key === "Backspace" || event.key === "Delete") && shown) deleteByKey(shown);
    else if (key === "g") goingTo = true;
    else if (key === "c" && writable.length > 0) createNow();
    else if (key in SHORTCUTS) calendar.setView(SHORTCUTS[key]!);
    else return;
    event.preventDefault();
  }

  const loading = $derived(calendar.eventState() === "loading" || calendar.busy() === "sync");
</script>

<svelte:window onkeydown={keydown} />

<section class="page" aria-label={m.mode_calendar()} bind:this={pageElement}>
  <aside class="sidebar">
    <MiniMonth {anchor} {view} {firstDay} count={dayCount} onpick={go} />
    <CalendarList
      onlook={(id) => (panel = { kind: "look", id })}
      onpassword={(account) => {
        // The accounts panel opens with this account's password field (T-779).
        calendarPasswordRequest.ask(account.id);
        panel = { kind: "accounts" };
      }}
    />
  </aside>

  <div class="main" bind:clientWidth={mainWidth}>
    <header class="toolbar" data-narrow={mainWidth < 960 || undefined}>
      <Button onclick={today}>{m.calendar_today()}</Button>
      <IconButton icon={ArrowLeft01Icon} label={m.calendar_previous()} onclick={() => step(-1)} />
      <IconButton icon={ArrowRight01Icon} label={m.calendar_next()} onclick={() => step(1)} />
      <GoToDate {anchor} bind:open={goingTo} ongo={go} />
      <CalendarTitle forms={titles} />
      <span class="status" role="status">{loading ? m.calendar_loading() : (fileNote ?? "")}</span>
      <EventSearch />
      <SegmentedControl
        label={m.calendar_views()}
        options={viewOptions}
        value={view}
        size="compact"
        onchange={chooseView}
      />
      {#if tabs.profile()}
        <IconButton
          icon={TaskDone01Icon}
          label={m.calendar_tasks()}
          active={panel?.kind === "tasks"}
          onclick={() => (panel = panel?.kind === "tasks" ? null : { kind: "tasks" })}
        />
      {/if}
      <IconButton
        icon={RefreshIcon}
        label={m.calendar_sync()}
        pending={calendar.busy() === "sync"}
        disabled={calendar.accounts().length === 0}
        onclick={() => void calendar.sync()}
      />
      <Button variant="primary" disabled={writable.length === 0} onclick={createNow}>
        <Icon icon={Add01Icon} size={14} />
        {m.calendar_new_event()}
      </Button>
      <span class="line" aria-hidden="true"></span>
    </header>

    {#if calendar.listState() === "failed"}
      <div class="banner" role="alert">
        <span>{m.calendar_load_failed()} {faultText(calendar.listFault()!)}</span>
        <Button size="compact" onclick={() => void calendar.retry()}>{m.calendar_retry()}</Button>
      </div>
    {/if}
    {#if calendar.eventState() === "failed"}
      <div class="banner" role="alert">
        <span>{m.calendar_load_failed()} {faultText(calendar.eventFault()!)}</span>
        <Button size="compact" onclick={() => void calendar.retry()}>{m.calendar_retry()}</Button>
      </div>
    {/if}
    {#if calendar.syncFailures().length > 0}
      <div class="banner" role="alert">
        {m.calendar_sync_failed({ count: calendar.syncFailures().length })}
      </div>
    {/if}
    {#if moveFault}
      <div class="banner" role="alert">{faultText(moveFault)}</div>
    {/if}
    {#if calendar.truncated()}
      <div class="banner" role="status">{m.calendar_truncated()}</div>
    {/if}
    {#if writable.length === 0 && !empty && calendar.listState() === "ready"}
      <div class="banner" role="status">{m.calendar_no_writable()}</div>
    {/if}

    <div class="view" bind:this={viewElement}>
      {#if empty}
        <EmptyState title={m.calendar_no_accounts_title()} description={m.calendar_no_accounts()}>
          {#snippet icon()}<Icon icon={Calendar01Icon} size={28} />{/snippet}
          {#snippet action()}
            <Button variant="primary" onclick={() => (panel = { kind: "accounts" })}>
              {m.calendar_accounts()}
            </Button>
          {/snippet}
        </EmptyState>
      {:else if view === "month"}
        <MonthGrid
          {days}
          month={anchor}
          events={placed}
          writable={writable.length > 0}
          selected={selectedId}
          onselect={show}
          oncreate={createOnDay}
          onmove={move}
          onopenday={(day) => {
            go(day);
            calendar.setView("day");
          }}
          oncontext={openContext}
        />
      {:else if view === "year"}
        <!-- The year, the shortcut list and a calendar's look load when first shown. -->
        <LazyView
          loader={() => import("./YearGrid.svelte")}
          loadingLabel={m.calendar_loading()}
          failureLabel={m.calendar_load_failed()}
          retryLabel={m.calendar_retry()}
        >
          {#snippet children(YearGrid)}<YearGrid
              year={anchor}
              {firstDay}
              events={placed}
              onpickday={(day: Date) => {
                go(day);
                calendar.setView("day");
              }}
              onpickmonth={(month: Date) => {
                go(month);
                calendar.setView("month");
              }}
            />{/snippet}
        </LazyView>
      {:else if view === "agenda"}
        <AgendaList
          {days}
          events={placed}
          selected={selectedId}
          onselect={show}
          oncontext={openContext}
        />
      {:else}
        <TimeGrid
          {days}
          events={placed}
          writable={writable.length > 0}
          selected={selectedId}
          {placeholder}
          onselect={show}
          oncreate={slotClicked}
          onmove={move}
          onplaceholder={(start, end) => {
            if (quick) quick.slot = { start, end, allDay: false };
            else draftEvent(start, end);
          }}
          secondZone={preferences.value("calendar.secondary_time_zone")}
          ontaskdrop={panel?.kind === "tasks" ? dropTask : undefined}
          oncontext={openContext}
        />
      {/if}
      {#if quick}
        {@const card = quick}
        <!-- Over the grid, out of its flow: the grid never moves for it. -->
        <div class="quick-layer">
          <!-- The card and its reading of dates load on the first click. -->
          <LazyView
            loader={() => import("./QuickCreate.svelte")}
            loadingLabel={m.calendar_loading()}
            failureLabel={m.calendar_load_failed()}
            retryLabel={m.calendar_retry()}
          >
            {#snippet children(QuickCreate)}<QuickCreate
                from={card.slot}
                calendarName={calendarName(card.calendarId)}
                place={quickPlace}
                pending={calendar.busy() === "save"}
                fault={quickFault}
                bind:height={quickHeight}
                onchange={(result) => {
                  if (quick) quick.current = result;
                }}
                onsave={(result) => void saveQuick(result)}
                onmore={moreQuick}
                oncancel={closeQuick}
              />{/snippet}
          </LazyView>
        </div>
      {/if}
    </div>
  </div>

  {#if open && panel}
    <div class="panel-column">
      <aside class="panel" tabindex="-1" bind:this={panelElement}>
        {#if panel.kind === "details" && shown}
          <EventDetails
            event={shown}
            calendarName={calendarName(shown.occurrence.calendar_id)}
            pending={calendar.busy() === "delete"}
            fault={panelFault}
            onedit={() => edit(shown)}
            ondelete={() => (repeats(shown) ? ask("delete", shown) : void remove(shown, null))}
            onjoin={(url) => void join(url)}
            task={taskStates[shown.id] ?? "idle"}
            ontask={() => void makeTask(shown)}
            onduplicate={writable.length > 0 ? () => duplicate(shown) : undefined}
            bind:confirming={confirmDelete}
            onclose={close}
          />
        {:else if panel.kind === "editor"}
          {#key `${panel.editing?.id ?? "new"}:${panel.scope}`}
            <EventEditor
              initial={panel.form}
              slot={panel.slot}
              editing={panel.editing !== null}
              scope={panel.scope}
              fixedTimes={panel.editing !== null &&
                panel.scope === "all" &&
                panel.editing.occurrence.recurring &&
                !panel.editing.occurrence.series_start}
              movable={panel.editing !== null && canMoveCalendar(panel.editing.occurrence)}
              calendars={editorCalendars}
              room={preferences.value("calendar.meeting_url")}
              guestsAllowed={guestsAllowed(panel.editing, panel.form.calendarId)}
              people={panel.editing?.occurrence.attendees ?? []}
              pending={calendar.busy() === "save"}
              fault={panelFault}
              onsave={(id, draft) => void save(id, draft)}
              oncancel={close}
              ondraft={followDraft}
            />
          {/key}
        {:else if panel.kind === "scope"}
          {@const scope = panel}
          <!-- Asked only for a repeating event's change, so it loads when first asked. -->
          <LazyView
            loader={() => import("./ScopeChoice.svelte")}
            loadingLabel={m.calendar_loading()}
            failureLabel={m.calendar_load_failed()}
            retryLabel={m.calendar_retry()}
          >
            {#snippet children(ScopeChoice)}<ScopeChoice
                action={scope.action}
                canThis={scope.event.occurrence.recurrence_id !== null}
                pending={calendar.busy() !== null}
                fault={panelFault}
                onchoose={choose}
                oncancel={close}
              />{/snippet}
          </LazyView>
        {:else if panel.kind === "look"}
          {#if lookEntry}
            {@const entry = lookEntry}
            {#key entry.id}<LazyView
                loader={() => import("./CalendarLook.svelte")}
                loadingLabel={m.calendar_loading()}
                failureLabel={m.calendar_load_failed()}
                retryLabel={m.calendar_retry()}
              >
                {#snippet children(CalendarLook)}<CalendarLook {entry} onclose={close} />{/snippet}
              </LazyView>{/key}
          {/if}
        {:else if panel.kind === "keys"}
          <LazyView
            loader={() => import("./CalendarKeys.svelte")}
            loadingLabel={m.calendar_loading()}
            failureLabel={m.calendar_load_failed()}
            retryLabel={m.calendar_retry()}
          >
            {#snippet children(CalendarKeys)}<CalendarKeys onclose={close} />{/snippet}
          </LazyView>
        {:else if panel.kind === "tasks"}
          {@const profile = tabs.profile()}
          {#if profile}
            <!-- Tasks load when the drawer is first opened. -->
            <LazyView
              loader={() => import("./TaskDrawer.svelte")}
              loadingLabel={m.calendar_loading()}
              failureLabel={m.calendar_load_failed()}
              retryLabel={m.calendar_retry()}
            >
              {#snippet children(TaskDrawer)}<TaskDrawer
                  profile={profile.id}
                  calendarId={defaultCalendar()}
                  events={placed}
                  {anchor}
                  bind:drop={dropTask}
                  onclose={close}
                />{/snippet}
            </LazyView>
          {/if}
        {:else if panel.kind === "incoming"}
          {@const incoming = panel}
          {#key incoming.file}<LazyView
              loader={() => import("./IncomingFile.svelte")}
              loadingLabel={m.calendar_loading()}
              failureLabel={m.calendar_load_failed()}
              retryLabel={m.calendar_retry()}
            >
              {#snippet children(IncomingFile)}<IncomingFile
                  file={incoming.file}
                  calendars={writable}
                  initial={defaultCalendar() ?? ""}
                  onimport={importIncoming}
                  onclose={close}
                />{/snippet}
            </LazyView>{/key}
        {:else if panel.kind === "accounts"}
          {@const accounts = panel}
          <!-- Account setup and its words load when it is opened. A new
               request starts it afresh, also for the same link again (T-1542). -->
          {#key accounts}<LazyView
              loader={() => import("./AccountsPanel.svelte")}
              loadingLabel={m.calendar_loading()}
              failureLabel={m.calendar_load_failed()}
              retryLabel={m.calendar_retry()}
            >
              {#snippet children(Accounts)}<Accounts
                  onclose={close}
                  feed={accounts.feed}
                />{/snippet}
            </LazyView>{/key}
        {/if}
      </aside>
    </div>
  {/if}

  <ContextMenu
    bind:this={contextMenu}
    label={contextLabel}
    actions={contextActions}
    entries={contextEntries}
    onselect={contextChose}
  />
</section>

<style>
  /* Two plain panels, as on Tasks and Notes; the window's colour shows only
     around them (T-1200). */
  .page {
    display: flex;
    gap: 8px;

    /* The shell has no gap at the bottom here; the panels end 8px above the
       window's edge, like Tasks and Notes. */
    block-size: calc(100% - 8px);
    min-block-size: 0;
    color: var(--color-text);
  }

  .sidebar {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 20px;
    inline-size: 232px;
    padding: 16px;
    overflow-y: auto;
    border-radius: var(--content-radius);
    background: var(--color-page);
  }

  .main {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-inline-size: 0;
    overflow: clip;
    border-radius: var(--content-radius);
    background: var(--color-page);
  }

  .toolbar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
  }

  /* A small window: two whole lines instead of a button left over on a third.
     First where you are and New event, below it the views and the search (T-1204). */
  .line {
    display: none;
  }

  .toolbar[data-narrow] .line {
    display: block;
    flex: 0 0 100%;
    order: 1;
    block-size: 0;
    margin-block-start: -8px;
  }

  .toolbar[data-narrow] > :global(.segmented) {
    order: 2;
  }

  .toolbar[data-narrow] > :global(.event-search) {
    flex: 1 1 120px;
    order: 3;
  }

  .status {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .banner {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    margin: 0 16px 8px;
    padding: 6px 12px;
    border-radius: var(--radius-row);
    background: var(--color-fill);
    color: var(--color-text);
    font-size: var(--text-label);
  }

  .banner[role="alert"] {
    color: var(--color-danger);
  }

  .quick-layer {
    position: absolute;
    z-index: 20;
    inset: 0;
    pointer-events: none;
  }

  .quick-layer > :global(*) {
    pointer-events: auto;
  }

  .view {
    position: relative;
    flex: 1 1 0;
    min-block-size: 0;
    overflow: hidden;
  }

  /* The column keeps its size, place and background; the details, the editor
     or another panel swaps inside it (DEC-022). It floats like the app's other
     side panels (the Ask sheet, a tool panel), as a third panel beside the other
     two with the page's own 8px between them (T-1200), with the page's corner radius, the raised surface
     and a hairline edge. The panel scrolls inside it, clipped to the corners. */
  .panel-column {
    display: flex;
    flex: none;
    flex-direction: column;
    box-sizing: border-box;
    inline-size: 320px;
    min-block-size: 0;
    overflow: clip;
    border-radius: var(--content-radius);
    background: var(--color-surface);
    box-shadow:
      var(--shine-top),
      inset 0 0 0 0.5px var(--color-border),
      var(--shadow-raised);
  }

  @media (forced-colors: active) {
    .panel-column {
      border: 1px solid CanvasText;
    }
  }

  .panel {
    flex: 1 1 0;
    min-block-size: 0;
    overflow-y: auto;
  }
</style>
