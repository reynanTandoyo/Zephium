<!--
  Month as rows of weeks. Every event is a bar across the days it covers, packed
  into lanes; a day with more bars than fit says how many are hidden. Press an
  empty day to create an event there; drag a bar onto another day to move it.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import {
    addDays,
    dayKey,
    dayNumber,
    editPolicy,
    isWorkingDay,
    packSegments,
    sameDay,
    type PlacedEvent,
  } from "$domain/calendar";
  import { contextMenuTrigger } from "$shared/ui/Menu";
  import type { CalendarContextTarget } from "../lib/menus";
  import { DRAG_SLOP, dayUnder } from "../lib/drag";
  import {
    dayOfMonth,
    dayTitle,
    eventWhen,
    inkFor,
    safeColor,
    timeLabel,
    titleWithKind,
    weekdayShort,
  } from "../lib/format";
  import { holidayName, isRedDay } from "../lib/holidays.svelte";

  let {
    days,
    month,
    events,
    writable,
    selected,
    onselect,
    oncreate,
    onmove,
    onopenday,
    oncontext,
  }: {
    days: readonly Date[];
    /** Any date in the month shown; days outside it are dimmed. */
    month: Date;
    events: readonly PlacedEvent[];
    writable: boolean;
    selected: string | null;
    onselect: (event: PlacedEvent) => void;
    /** An empty day was pressed: a whole-day slot. */
    oncreate: (day: Date) => void;
    onmove: (event: PlacedEvent, start: Date) => void;
    onopenday: (day: Date) => void;
    /** Right-click or context menu key on an event bar or empty day cell (T-905). */
    oncontext?: (target: CalendarContextTarget, point: MouseEvent | KeyboardEvent) => void;
  } = $props();

  /** Heights of a week's parts in px; the style below uses the same numbers. */
  const HEAD = 26;
  const LANE = 20;
  /** Bars a day has room for, below its number. */
  let weeksHeight = $state(0);
  const rows = $derived(
    weeksHeight === 0
      ? 3
      : Math.max(1, Math.floor((weeksHeight / (days.length / 7) - 1 - HEAD) / LANE)),
  );
  let now = $state(new Date());
  onMount(() => {
    const timer = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(timer);
  });
  const weeks = $derived(
    Array.from({ length: days.length / 7 }, (_, index) => {
      const row = days.slice(index * 7, index * 7 + 7);
      const segments = packSegments(events, row);
      const over = (segment: (typeof segments)[number], column: number) =>
        segment.column <= column && column < segment.column + segment.span;
      // A day with more bars than rows gives its last row to "n more".
      const full = row.map((_, column) =>
        segments.some((segment) => segment.lane >= rows && over(segment, column)),
      );
      const last = Math.max(1, rows - 1);
      const shown = (segment: (typeof segments)[number]) =>
        segment.lane < last ||
        (segment.lane < rows && !full.some((is, column) => is && over(segment, column)));
      const hidden = row.map(
        (_, column) =>
          segments.filter((segment) => over(segment, column) && !shown(segment)).length,
      );
      return { row, segments: segments.filter(shown), hidden };
    }),
  );

  let moving = $state<{ id: string; x: number; y: number } | null>(null);
  let press: { event: PlacedEvent; day: Date; x: number; y: number; active: boolean } | null = null;
  let suppressClick = false;

  const canMove = (event: PlacedEvent) => editPolicy(event.occurrence) === "edit";

  /** The day of the week row a press landed on, so a bar spanning several
   *  days moves by how far it was dragged, not from its first day. */
  function dayPressed(pointer: PointerEvent, row: readonly Date[]): Date {
    const week = (pointer.currentTarget as HTMLElement).parentElement!;
    const box = week.getBoundingClientRect();
    const index = Math.min(
      6,
      Math.max(0, Math.floor(((pointer.clientX - box.left) / box.width) * 7)),
    );
    return row[getComputedStyle(week).direction === "rtl" ? 6 - index : index]!;
  }

  function down(pointer: PointerEvent, event: PlacedEvent, row: readonly Date[]) {
    if (pointer.button !== 0 || !canMove(event)) return;
    const day = dayPressed(pointer, row);
    (pointer.currentTarget as HTMLElement).setPointerCapture(pointer.pointerId);
    press = { event, day, x: pointer.clientX, y: pointer.clientY, active: false };
  }
  function drag(pointer: PointerEvent) {
    if (!press) return;
    const dx = pointer.clientX - press.x;
    const dy = pointer.clientY - press.y;
    if (!press.active && Math.hypot(dx, dy) < DRAG_SLOP) return;
    press.active = true;
    moving = { id: press.event.id, x: dx, y: dy };
  }
  function up(pointer: PointerEvent) {
    const current = press;
    press = null;
    moving = null;
    if (!current?.active) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    const target = dayUnder(pointer.clientX, pointer.clientY);
    if (!target) return;
    const by = dayNumber(target) - dayNumber(current.day);
    if (by === 0) return;
    const { start } = current.event;
    onmove(
      current.event,
      new Date(
        start.getFullYear(),
        start.getMonth(),
        start.getDate() + by,
        start.getHours(),
        start.getMinutes(),
      ),
    );
  }
  const pick = (event: PlacedEvent) => {
    if (!suppressClick) onselect(event);
  };
</script>

<div class="month">
  <div class="weekdays" aria-hidden="true">
    {#each days.slice(0, 7) as day (dayKey(day))}
      <div data-sunday={day.getDay() === 0 || undefined}>{weekdayShort(day)}</div>
    {/each}
  </div>
  <div
    class="weeks"
    bind:clientHeight={weeksHeight}
    style:--month-head="{HEAD}px"
    style:--month-lane="{LANE}px"
    style:--month-rows={rows}
  >
    {#each weeks as week (dayKey(week.row[0]!))}
      <div class="week">
        {#each week.row as day, column (dayKey(day))}
          <!-- Pointer-only day creation: keyboard users have the New event button and N. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
          <div
            class="cell"
            role="group"
            aria-label={dayTitle(day)}
            data-day={dayKey(day)}
            data-outside={day.getMonth() !== month.getMonth() || undefined}
            data-today={sameDay(day, now) || undefined}
            data-free={!isWorkingDay(day) || undefined}
            style:grid-column={column + 1}
            onclick={(event) => {
              if (writable && event.target === event.currentTarget) oncreate(day);
            }}
            oncontextmenu={(event) => {
              if (!oncontext || (event.target as HTMLElement).closest(".bar, .number, .more"))
                return;
              event.preventDefault();
              oncontext({ kind: "slot", start: day, end: addDays(day, 1), allDay: true }, event);
            }}
          >
            <button
              type="button"
              class="number"
              data-red={isRedDay(day) || undefined}
              title={holidayName(day) ?? undefined}
              aria-label={dayTitle(day)}
              onclick={() => onopenday(day)}>{dayOfMonth(day)}</button
            >
            {#if week.hidden[column]! > 0}
              <button type="button" class="more" onclick={() => onopenday(day)}>
                {m.calendar_more({ count: week.hidden[column]! })}
              </button>
            {/if}
          </div>
        {/each}
        {#each week.segments as segment (segment.event.id)}
          {@const event = segment.event}
          {@const dragged = moving?.id === event.id}
          <button
            type="button"
            class="bar"
            data-kind={event.occurrence.kind ?? undefined}
            data-past={event.end <= now || undefined}
            data-selected={selected === event.id || undefined}
            data-timed={!event.allDay || undefined}
            data-dragging={dragged || undefined}
            data-continues-before={segment.continuesBefore || undefined}
            data-continues-after={segment.continuesAfter || undefined}
            style:grid-column="{segment.column + 1} / span {segment.span}"
            style:grid-row={segment.lane + 2}
            style:--event-color={safeColor(event.occurrence.color)}
            style:--event-ink-auto={inkFor(event.occurrence.color)}
            style:transform={dragged ? `translate(${moving!.x}px, ${moving!.y}px)` : undefined}
            aria-label="{titleWithKind(
              event.occurrence.summary || m.calendar_untitled(),
              event.occurrence.kind,
            )}, {eventWhen(event)}"
            use:contextMenuTrigger={(e) => oncontext?.({ kind: "event", event }, e)}
            onpointerdown={(pointer) => down(pointer, event, week.row)}
            onpointermove={drag}
            onpointerup={up}
            onpointercancel={() => {
              press = null;
              moving = null;
            }}
            onclick={() => pick(event)}
          >
            {#if !event.allDay && !segment.continuesBefore}<span class="time"
                >{timeLabel(event.start)}</span
              >{/if}
            {event.occurrence.summary || m.calendar_untitled()}
          </button>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .month {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    min-block-size: 0;
    color: var(--color-text);
  }

  .weekdays {
    display: grid;
    flex: none;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    border-block-end: 1px solid var(--color-border);
    color: var(--color-muted);
    font-size: var(--text-label);
    text-align: center;
  }

  .weekdays > div {
    padding-block: 8px;
  }

  .weeks {
    display: grid;
    flex: 1 1 0;
    grid-auto-rows: minmax(0, 1fr);
    min-block-size: 0;
  }

  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    grid-template-rows: var(--month-head) repeat(var(--month-rows), var(--month-lane)) 1fr;
    min-block-size: 0;
    overflow: hidden;
    border-block-end: 1px solid var(--color-border);
  }

  .cell {
    grid-row: 1 / -1;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    min-inline-size: 0;
    padding: 2px 4px;
    border-inline-start: 1px solid var(--color-border);
  }

  /* Non-working days are dimmed; the cell keeps its size. */
  .cell[data-free] {
    background: color-mix(in srgb, var(--color-fill-strong) 30%, transparent);
  }

  .number {
    display: inline-grid;
    place-items: center;
    min-inline-size: 22px;
    block-size: 22px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    cursor: pointer;
  }

  .weekdays > [data-sunday],
  .number[data-red] {
    color: var(--color-danger);
  }

  .number:focus-visible {
    outline: 2px solid var(--color-ring);
  }

  .cell[data-outside] .number {
    color: var(--color-faint);
  }

  .cell[data-today] .number {
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-weight: 600;
  }

  .more {
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-caption);
    cursor: pointer;
  }

  /* Fork (T-977): an event that has ended fades, as in Google Calendar. */

  /* The fill fades toward the page and the text stays readable (T-1200). */
  .bar[data-past]:not([data-selected], [data-dragging], [data-timed], [data-kind]) {
    --event-ink: var(--color-text);

    background: color-mix(in srgb, var(--event-color) 35%, var(--color-page));
  }

  .bar[data-past][data-timed]:not([data-selected], [data-dragging]) {
    color: var(--color-muted);
  }

  /* Solid calendar colour (like Google Calendar): the text is near-white on dark
     colours and near-black on light ones (inkFor, from the colour's luminance). */
  .bar {
    --ink-auto: var(--event-ink-auto, var(--color-text));
    --event-ink: var(--ink-auto);

    z-index: 1;
    overflow: hidden;
    margin: 0 2px 2px;
    padding: 0 6px;
    border: 0;
    border-inline-start: 3px solid transparent;
    border-radius: var(--radius-inset);
    background: var(--event-color);
    color: var(--event-ink);
    font: inherit;
    font-size: var(--text-caption);
    line-height: 18px;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
    touch-action: none;
  }

  /* Timed events are a dot and plain text on the day, not a filled bar. */
  .bar[data-timed] {
    --event-ink: var(--color-text);

    background: transparent;
    border-inline-start-color: transparent;
  }

  .bar[data-timed]::before {
    content: "";
    display: inline-block;
    inline-size: 6px;
    block-size: 6px;
    margin-inline-end: 4px;
    border-radius: var(--radius-capsule);
    background: var(--event-color);
    vertical-align: middle;
  }

  .time {
    margin-inline-end: 4px;
    color: color-mix(in srgb, var(--event-ink) 80%, transparent);
  }

  .bar[data-continues-before] {
    margin-inline-start: 0;
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }

  .bar[data-continues-after] {
    margin-inline-end: 0;
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }

  .bar[data-dragging] {
    z-index: 3;
    pointer-events: none;
    box-shadow: var(--shadow-card);
  }

  .bar[data-timed][data-dragging] {
    background: var(--color-card);
  }

  /* Away: stripes between the full colour and a lighter mix of it; focus time: a
     light fill with an inner line in the calendar's colour (T-721). */
  .bar[data-kind="out_of_office"] {
    --event-ink: var(--ink-auto);

    background: repeating-linear-gradient(
      135deg,
      var(--event-color) 0 6px,
      color-mix(in srgb, var(--event-color) 60%, var(--color-surface)) 6px 12px
    );
  }

  .bar[data-past][data-kind="out_of_office"]:not([data-selected], [data-dragging]) {
    --event-ink: var(--color-text);

    background: repeating-linear-gradient(
      135deg,
      color-mix(in srgb, var(--event-color) 35%, var(--color-page)) 0 6px,
      color-mix(in srgb, var(--event-color) 20%, var(--color-page)) 6px 12px
    );
  }

  .bar[data-kind="focus_time"] {
    --event-ink: var(--color-text);

    background: color-mix(in srgb, var(--event-color) 12%, var(--color-surface));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--event-color) 55%, transparent);
  }

  /* The ring sits just outside a solid fill, in the text colour, so it stays visible on any calendar colour. */
  .bar[data-selected],
  .bar:focus-visible {
    outline: 2px solid var(--color-text);
    outline-offset: 1px;
  }

  .more:focus-visible {
    outline: 2px solid var(--color-ring);
  }

  @media (forced-colors: active) {
    .bar {
      border: 1px solid CanvasText;
    }
  }
</style>
