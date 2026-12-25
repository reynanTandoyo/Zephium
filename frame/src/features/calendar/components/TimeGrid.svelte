<!--
  Day and week as a time grid: all-day and multi-day events as bars above,
  timed events in hour rows with overlaps side by side. A press on an empty
  slot creates (drag to size it); a drag on an event moves it. Nothing is saved
  here: the page owns the editor and the native call.
-->
<script lang="ts" module>
  /** The new event being drafted in the editor, drawn but not yet saved. */
  export type Placeholder = {
    start: Date;
    end: Date;
    allDay: boolean;
    title: string;
    color: string | null;
  };
</script>

<script lang="ts">
  import { onMount, tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import {
    addDays,
    dayKey,
    dayNumber,
    editPolicy,
    isBanner,
    packSegments,
    sameDay,
    startOfDay,
    timedSegments,
    workingMinutes,
    readDraggedTask,
    TASK_DRAG,
    type DraggedTask,
    type PlacedEvent,
  } from "$domain/calendar";
  import { DRAG_SLOP, SNAP_MINUTES, dayUnder, snap } from "../lib/drag";
  import {
    dayOfMonth,
    eventWhen,
    hourLabel,
    kindText,
    inkFor,
    safeColor,
    timeLabel,
    titleWithKind,
    weekdayShort,
    dayTitle,
  } from "../lib/format";
  import { holidayName, isRedDay } from "../lib/holidays.svelte";
  import { formatZoneHour, zoneShortName } from "$domain/time";
  import { contextMenuTrigger } from "$shared/ui/Menu";
  import type { CalendarContextTarget } from "../lib/menus";

  let {
    days,
    events,
    writable,
    selected,
    placeholder = null,
    onselect,
    oncreate,
    onmove,
    onplaceholder,
    ontaskdrop,
    oncontext,
    secondZone = "",
  }: {
    days: readonly Date[];
    events: readonly PlacedEvent[];
    /** Some calendar accepts new events. */
    writable: boolean;
    selected: string | null;
    /** The new event open in the editor, shown until the editor closes. */
    placeholder?: Placeholder | null;
    onselect: (event: PlacedEvent) => void;
    oncreate: (start: Date, end: Date) => void;
    onmove: (event: PlacedEvent, start: Date) => void;
    /** The placeholder was moved or resized on the grid. */
    onplaceholder?: (start: Date, end: Date) => void;
    /** A task from the Tasks drawer was dropped on a slot (T-724). */
    ontaskdrop?: (task: DraggedTask, start: Date) => void;
    /** Right-click or context menu key on an event or empty slot (T-904). */
    oncontext?: (target: CalendarContextTarget, point: MouseEvent | KeyboardEvent) => void;
    /** Another IANA zone whose hours are shown beside the grid's own (T-722); empty for none. */
    secondZone?: string;
  } = $props();

  const HOUR = 48;
  const hours = Array.from({ length: 24 }, (_, hour) => hour);

  // The second zone's hour at each row of the first day shown, and both zones' short names.
  const secondHours = $derived.by(() => {
    if (!secondZone || days.length === 0) return null;
    const first = days[0]!;
    return hours.map((hour) =>
      formatZoneHour(
        new Date(first.getFullYear(), first.getMonth(), first.getDate(), hour),
        secondZone,
      ),
    );
  });
  const zoneNames = $derived.by(() => {
    if (!secondZone || days.length === 0) return null;
    const first = days[0]!;
    const at = new Date(first.getFullYear(), first.getMonth(), first.getDate(), 12);
    const own = Intl.DateTimeFormat().resolvedOptions().timeZone;
    return { second: zoneShortName(secondZone, at), own: zoneShortName(own, at) };
  });

  const banners = $derived(
    packSegments(
      events.filter((event) => isBanner(event)),
      days,
    ),
  );
  const bannerLanes = $derived(
    banners.reduce((most, segment) => Math.max(most, segment.lane + 1), 0),
  );
  const timed = $derived(days.map((day) => ({ day, segments: timedSegments(events, day) })));

  let scroller = $state<HTMLElement>();
  let columns = $state<HTMLElement>();
  let now = $state(new Date());

  onMount(() => {
    const timer = setInterval(() => (now = new Date()), 60_000);
    // Open at the start of the working day rather than the small hours.
    if (scroller) scroller.scrollTop = openingOffset();
    return () => clearInterval(timer);
  });

  const top = (minutes: number) => (minutes / 60) * HOUR;

  /** Where the grid opens: the work start of the first working day shown, or 07:00 when none is. */
  const openingOffset = () => {
    const first = days.map((day) => workingMinutes(day)).find((range) => range !== null);
    return first ? top(first.from) : 7 * HOUR;
  };

  /** The shade of one column. Free time is shaded; the working band keeps the column's background. */
  const freeShade = (day: Date) => {
    const range = workingMinutes(day);
    if (!range) return "var(--shade-free)";
    const from = top(range.from);
    const to = top(range.to);
    return `linear-gradient(to bottom, var(--shade-free) ${from}px, transparent ${from}px, transparent ${to}px, var(--shade-free) ${to}px)`;
  };
  const canMove = (event: PlacedEvent) => editPolicy(event.occurrence) === "edit";

  const minuteAt = (clientY: number) => {
    const box = columns!.getBoundingClientRect();
    return Math.min(1440, Math.max(0, snap(((clientY - box.top) / HOUR) * 60)));
  };
  const at = (day: Date, minutes: number) =>
    new Date(day.getFullYear(), day.getMonth(), day.getDate(), 0, minutes);

  // Creating: press an empty slot, drag to size it, release to open the editor.
  let creating = $state<{ index: number; from: number; to: number; moved: boolean } | null>(null);
  let anchorMinute = 0;
  let pressedAt = 0;

  function createDown(event: PointerEvent, index: number) {
    if (!writable || event.button !== 0 || (event.target as HTMLElement).closest(".event")) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    anchorMinute = minuteAt(event.clientY);
    pressedAt = event.clientY;
    creating = { index, from: anchorMinute, to: anchorMinute, moved: false };
  }
  function createMove(event: PointerEvent) {
    if (!creating) return;
    const moved = creating.moved || Math.abs(event.clientY - pressedAt) > DRAG_SLOP;
    const here = minuteAt(event.clientY);
    creating = {
      ...creating,
      moved,
      from: Math.min(anchorMinute, here),
      to: Math.max(anchorMinute, here),
    };
  }
  function createUp() {
    if (!creating) return;
    const { index, from, to, moved } = creating;
    creating = null;
    const day = days[index]!;
    // A plain click makes an hour; a drag makes what it covered, at least a step.
    const start = moved ? from : Math.min(from, 1440 - 60);
    const end = moved ? Math.max(to, from + SNAP_MINUTES) : start + 60;
    oncreate(at(day, start), at(day, Math.min(end, 1440)));
  }
  function createKey(event: KeyboardEvent) {
    if (event.key === "Escape") creating = null;
  }

  // A task dragged in from the Tasks drawer: a line marks where its block starts.
  let dropping = $state<{ index: number; minute: number } | null>(null);
  const carriesTask = (event: DragEvent) =>
    Boolean(ontaskdrop && writable && event.dataTransfer?.types.includes(TASK_DRAG));
  const dropMinute = (clientY: number) => Math.min(minuteAt(clientY), 1440 - SNAP_MINUTES);

  function taskOver(event: DragEvent, index: number) {
    if (!carriesTask(event)) return;
    event.preventDefault();
    event.dataTransfer!.dropEffect = "copy";
    const minute = dropMinute(event.clientY);
    if (dropping?.index !== index || dropping.minute !== minute) dropping = { index, minute };
  }
  function taskLeave(event: DragEvent) {
    const into = event.relatedTarget as Node | null;
    if (!into || !(event.currentTarget as HTMLElement).contains(into)) dropping = null;
  }
  function taskDrop(event: DragEvent, index: number) {
    dropping = null;
    if (!carriesTask(event)) return;
    event.preventDefault();
    const task = readDraggedTask(event.dataTransfer!.getData(TASK_DRAG));
    if (task) ontaskdrop!(task, at(days[index]!, dropMinute(event.clientY)));
  }

  // Moving: drag an event; the day comes from the column under the pointer.
  let moving = $state<{ id: string; x: number; y: number } | null>(null);
  let press: { event: PlacedEvent; day: Date; x: number; y: number; active: boolean } | null = null;
  let suppressClick = false;

  function moveDown(pointer: PointerEvent, event: PlacedEvent, day: Date) {
    if (pointer.button !== 0 || !canMove(event)) return;
    (pointer.currentTarget as HTMLElement).setPointerCapture(pointer.pointerId);
    press = { event, day, x: pointer.clientX, y: pointer.clientY, active: false };
  }
  function moveMove(pointer: PointerEvent) {
    if (!press) return;
    const dx = pointer.clientX - press.x;
    const dy = pointer.clientY - press.y;
    if (!press.active && Math.hypot(dx, dy) < DRAG_SLOP) return;
    press.active = true;
    moving = { id: press.event.id, x: dx, y: (snap((dy / HOUR) * 60) / 60) * HOUR };
  }
  function moveUp(pointer: PointerEvent) {
    const current = press;
    press = null;
    moving = null;
    if (!current?.active) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    const target = dayUnder(pointer.clientX, pointer.clientY) ?? current.day;
    const minutes = snap(((pointer.clientY - current.y) / HOUR) * 60);
    const { start } = current.event;
    const shifted = new Date(
      start.getFullYear(),
      start.getMonth(),
      start.getDate() + (dayNumber(target) - dayNumber(current.day)),
      start.getHours(),
      start.getMinutes() + minutes,
    );
    if (shifted.getTime() !== start.getTime()) onmove(current.event, shifted);
  }
  // Moving a banner: only the day changes, read from where the pointer is
  // across the banner area.
  let bannerArea = $state<HTMLElement>();
  let bannerMoving = $state<{ id: string; x: number } | null>(null);
  let bannerPress: { event: PlacedEvent; column: number; x: number; active: boolean } | null = null;

  function columnAt(clientX: number): number {
    const box = bannerArea!.getBoundingClientRect();
    const index = Math.floor(((clientX - box.left) / box.width) * days.length);
    const clamped = Math.min(days.length - 1, Math.max(0, index));
    return getComputedStyle(bannerArea!).direction === "rtl" ? days.length - 1 - clamped : clamped;
  }
  function bannerDown(pointer: PointerEvent, event: PlacedEvent) {
    if (pointer.button !== 0 || !canMove(event)) return;
    (pointer.currentTarget as HTMLElement).setPointerCapture(pointer.pointerId);
    bannerPress = { event, column: columnAt(pointer.clientX), x: pointer.clientX, active: false };
  }
  function bannerMove(pointer: PointerEvent) {
    if (!bannerPress) return;
    const dx = pointer.clientX - bannerPress.x;
    if (!bannerPress.active && Math.abs(dx) < DRAG_SLOP) return;
    bannerPress.active = true;
    bannerMoving = { id: bannerPress.event.id, x: dx };
  }
  function bannerUp(pointer: PointerEvent) {
    const current = bannerPress;
    bannerPress = null;
    bannerMoving = null;
    if (!current?.active) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    const by = columnAt(pointer.clientX) - current.column;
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

  const clockMinutes = (date: Date) => date.getHours() * 60 + date.getMinutes();

  /** Where the placeholder falls on `day`: timed parts are cut at the day's
   *  edges, an all-day placeholder covers whole days (its end is exclusive). */
  function placeholderOn(
    day: Date,
  ): { allDay: true } | { allDay: false; from: number; to: number } | null {
    if (!placeholder) return null;
    const { start, end } = placeholder;
    if (placeholder.allDay) {
      const covered = dayNumber(day) >= dayNumber(start) && dayNumber(day) < dayNumber(end);
      return covered ? { allDay: true } : null;
    }
    const startsHere = sameDay(start, day);
    if (
      !startsHere &&
      (start.getTime() > at(day, 0).getTime() || end.getTime() <= at(day, 0).getTime())
    )
      return null;
    const from = startsHere ? clockMinutes(start) : 0;
    const to = sameDay(end, day) ? clockMinutes(end) : 1440;
    return { allDay: false, from, to };
  }
  const ghosts = $derived(days.map((day) => placeholderOn(day)));

  // The placeholder can be moved and resized while it covers part of one day:
  // drag its body or its edges, or use the arrow keys on them.
  type GhostPart = "move" | "start" | "end";
  const span = $derived.by(() => {
    if (!placeholder || placeholder.allDay) return null;
    const { start, end } = placeholder;
    const endsAtMidnight = end.getTime() === at(start, 1440).getTime();
    if (!sameDay(start, end) && !endsAtMidnight) return null;
    return {
      day: startOfDay(start),
      from: clockMinutes(start),
      to: endsAtMidnight ? 1440 : clockMinutes(end),
    };
  });
  const editable = $derived(onplaceholder !== undefined && span !== null);

  let ghostPress: { part: GhostPart; x: number; y: number; active: boolean } | null = null;
  let ghostDrag = $state<{ part: GhostPart; x: number; y: number } | null>(null);

  /** The new range after `part` moved by `minutes` (and to `day` when moved). */
  function shiftedSpan(part: GhostPart, minutes: number, day: Date) {
    const current = span!;
    const length = current.to - current.from;
    if (part === "move") {
      const from = Math.min(Math.max(current.from + minutes, 0), 1440 - length);
      return { day, from, to: from + length };
    }
    if (part === "start") {
      const from = Math.min(Math.max(current.from + minutes, 0), current.to - SNAP_MINUTES);
      return { day: current.day, from, to: current.to };
    }
    const to = Math.max(Math.min(current.to + minutes, 1440), current.from + SNAP_MINUTES);
    return { day: current.day, from: current.from, to };
  }

  function commitSpan(next: { day: Date; from: number; to: number }) {
    const current = span!;
    if (
      next.from === current.from &&
      next.to === current.to &&
      dayNumber(next.day) === dayNumber(current.day)
    )
      return;
    onplaceholder?.(at(next.day, next.from), at(next.day, next.to));
  }

  const partOf = (target: EventTarget | null): GhostPart =>
    ((target as HTMLElement | null)?.closest<HTMLElement>("[data-part]")?.dataset.part as
      GhostPart | undefined) ?? "move";

  function ghostDown(pointer: PointerEvent) {
    if (pointer.button !== 0 || !editable) return;
    pointer.stopPropagation();
    (pointer.currentTarget as HTMLElement).setPointerCapture(pointer.pointerId);
    ghostPress = {
      part: partOf(pointer.target),
      x: pointer.clientX,
      y: pointer.clientY,
      active: false,
    };
  }
  function ghostMove(pointer: PointerEvent) {
    if (!ghostPress) return;
    const dx = pointer.clientX - ghostPress.x;
    const dy = pointer.clientY - ghostPress.y;
    if (!ghostPress.active && Math.hypot(dx, dy) < DRAG_SLOP) return;
    ghostPress.active = true;
    const minutes = snap((dy / HOUR) * 60);
    const next = shiftedSpan(ghostPress.part, minutes, span!.day);
    // Shown at the clamped place; the day follows the pointer when moving.
    ghostDrag = {
      part: ghostPress.part,
      x: ghostPress.part === "move" ? dx : 0,
      y: top(ghostPress.part === "end" ? next.to - span!.to : next.from - span!.from),
    };
  }
  function ghostUp(pointer: PointerEvent) {
    const press = ghostPress;
    ghostPress = null;
    ghostDrag = null;
    if (!press?.active || !span) return;
    const minutes = snap(((pointer.clientY - press.y) / HOUR) * 60);
    const day =
      press.part === "move" ? (dayUnder(pointer.clientX, pointer.clientY) ?? span.day) : span.day;
    commitSpan(shiftedSpan(press.part, minutes, day));
  }
  function ghostCancel() {
    ghostPress = null;
    ghostDrag = null;
  }

  // Keyboard: Up and Down move by a step, Left and Right by a day; on the
  // body, Shift with Up or Down resizes from the end. An edge moves itself.
  function ghostKey(event: KeyboardEvent, part: GhostPart) {
    if (!span || !event.key.startsWith("Arrow")) return;
    const vertical = event.key === "ArrowUp" || event.key === "ArrowDown";
    const step = event.key === "ArrowUp" || event.key === "ArrowLeft" ? -1 : 1;
    let next;
    if (vertical) {
      const which = part === "move" && event.shiftKey ? "end" : part;
      next = shiftedSpan(which, step * SNAP_MINUTES, span.day);
    } else if (part === "move") {
      const rtl = getComputedStyle(event.currentTarget as HTMLElement).direction === "rtl";
      next = shiftedSpan("move", 0, addDays(span.day, rtl ? -step : step));
    } else return;
    event.preventDefault();
    event.stopPropagation();
    const focusPart = part;
    commitSpan(next);
    // The block may now be drawn in another column: keep focus on the same part.
    void tick().then(() =>
      columns?.querySelector<HTMLElement>(`.placeholder [data-part="${focusPart}"]`)?.focus(),
    );
  }

  const pick = (event: PlacedEvent) => {
    if (!suppressClick) onselect(event);
  };

  const label = (event: PlacedEvent) =>
    `${titleWithKind(event.occurrence.summary || m.calendar_untitled(), event.occurrence.kind)}, ${eventWhen(event)}`;
</script>

<div class="grid" style:--days={days.length} style:--gutter={secondHours ? "104px" : undefined}>
  <div class="head">
    {#if zoneNames}
      <div class="gutter zones">
        <span class="zone" title={secondZone}>{zoneNames.second}</span>
        <span class="zone">{zoneNames.own}</span>
      </div>
    {:else}
      <div class="gutter"></div>
    {/if}
    {#each days as day (dayKey(day))}
      <div
        class="day-head"
        data-today={sameDay(day, now) || undefined}
        data-red={isRedDay(day) || undefined}
        title={holidayName(day) ?? undefined}
      >
        <span class="weekday">{weekdayShort(day)}</span>
        <span class="number">{dayOfMonth(day)}</span>
      </div>
    {/each}
  </div>

  {#if bannerLanes > 0}
    <div class="banners" style:--lanes={bannerLanes}>
      <div class="gutter"></div>
      <div class="banner-area" bind:this={bannerArea}>
        {#each days as day, index (dayKey(day))}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="banner-column"
            data-day={dayKey(day)}
            style:grid-column={index + 1}
            oncontextmenu={(event) => {
              if (!oncontext) return;
              event.preventDefault();
              oncontext({ kind: "slot", start: day, end: addDays(day, 1), allDay: true }, event);
            }}
          ></div>
        {/each}
        {#each banners as segment (segment.event.id)}
          {@const event = segment.event}
          <button
            type="button"
            class="chip"
            data-past={event.end <= now || undefined}
            data-selected={selected === event.id || undefined}
            data-movable={canMove(event) || undefined}
            data-dragging={bannerMoving?.id === event.id || undefined}
            data-continues-before={segment.continuesBefore || undefined}
            data-continues-after={segment.continuesAfter || undefined}
            style:transform={bannerMoving?.id === event.id
              ? `translateX(${bannerMoving.x}px)`
              : undefined}
            style:grid-column="{segment.column + 1} / span {segment.span}"
            style:grid-row={segment.lane + 1}
            style:--event-color={safeColor(event.occurrence.color)}
            style:--event-ink-auto={inkFor(event.occurrence.color)}
            aria-label={label(event)}
            use:contextMenuTrigger={(e) => oncontext?.({ kind: "event", event }, e)}
            onpointerdown={(pointer) => bannerDown(pointer, event)}
            onpointermove={bannerMove}
            onpointerup={bannerUp}
            onpointercancel={() => {
              bannerPress = null;
              bannerMoving = null;
            }}
            onclick={() => pick(event)}
          >
            {event.occurrence.summary || m.calendar_untitled()}
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="scroll" bind:this={scroller}>
    <div class="body">
      <div class="gutter hours" aria-hidden="true">
        {#each hours as hour (hour)}
          <div class="hour-label" style:top="{top(hour * 60)}px">
            {hour === 0 ? "" : hourLabel(hour)}
          </div>
          {#if secondHours && hour > 0}
            <div class="hour-label second" style:top="{top(hour * 60)}px">
              {secondHours[hour]}
            </div>
          {/if}
        {/each}
      </div>
      <div class="columns" bind:this={columns}>
        {#each timed as { day, segments }, index (dayKey(day))}
          <!-- Pointer-only slot creation: keyboard users have the New event button and N. -->
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <div
            class="column"
            role="group"
            aria-label={dayTitle(day)}
            data-day={dayKey(day)}
            data-today={sameDay(day, now) || undefined}
            onpointerdown={(event) => createDown(event, index)}
            onpointermove={createMove}
            onpointerup={createUp}
            onpointercancel={() => (creating = null)}
            onkeydown={createKey}
            oncontextmenu={(event) => {
              if (!oncontext || (event.target as HTMLElement).closest(".event")) return;
              event.preventDefault();
              const minute = Math.min(minuteAt(event.clientY), 1440 - 60);
              oncontext(
                { kind: "slot", start: at(day, minute), end: at(day, minute + 60), allDay: false },
                event,
              );
            }}
            ondragover={(event) => taskOver(event, index)}
            ondragleave={taskLeave}
            ondrop={(event) => taskDrop(event, index)}
          >
            <div class="free" aria-hidden="true" style:background={freeShade(day)}></div>
            {#each hours as hour (hour)}
              <div class="line" style:top="{top(hour * 60)}px"></div>
            {/each}
            {#if ghosts[index] && placeholder}
              {@const ghost = ghosts[index]}
              {#if !ghost.allDay && editable && span}
                {@const dragged = ghostDrag}
                <!-- The unsaved event: its body moves it, its edges resize it. -->
                <div
                  class="event placeholder"
                  role="group"
                  aria-label={m.calendar_new_title()}
                  data-editable
                  data-dragging={dragged || undefined}
                  style:top="{top(ghost.from) +
                    (dragged && dragged.part !== 'end' ? dragged.y : 0)}px"
                  style:height="{Math.max(
                    top(ghost.to - ghost.from) +
                      (dragged?.part === 'start'
                        ? -dragged.y
                        : dragged?.part === 'end'
                          ? dragged.y
                          : 0),
                    4,
                  )}px"
                  style:transform={dragged?.part === "move"
                    ? `translateX(${dragged.x}px)`
                    : undefined}
                  style:--event-color={safeColor(placeholder.color)}
                  onpointerdown={ghostDown}
                  onpointermove={ghostMove}
                  onpointerup={ghostUp}
                  onpointercancel={ghostCancel}
                >
                  <div
                    class="ghost-body"
                    role="slider"
                    tabindex="0"
                    data-part="move"
                    aria-label={placeholder.title || m.calendar_new_title()}
                    aria-valuemin={0}
                    aria-valuemax={1440 - (span.to - span.from)}
                    aria-valuenow={span.from}
                    aria-valuetext="{timeLabel(at(span.day, span.from))} – {timeLabel(
                      at(span.day, span.to),
                    )}"
                    onkeydown={(event) => ghostKey(event, "move")}
                  >
                    {#if placeholder.title}
                      <span class="title">{placeholder.title}</span>
                    {/if}
                  </div>
                  <div
                    class="handle start"
                    role="slider"
                    tabindex="0"
                    data-part="start"
                    aria-label={m.calendar_placeholder_start()}
                    aria-valuemin={0}
                    aria-valuemax={span.to - SNAP_MINUTES}
                    aria-valuenow={span.from}
                    aria-valuetext={timeLabel(at(span.day, span.from))}
                    onkeydown={(event) => ghostKey(event, "start")}
                  ></div>
                  <div
                    class="handle end"
                    role="slider"
                    tabindex="0"
                    data-part="end"
                    aria-label={m.calendar_placeholder_end()}
                    aria-valuemin={span.from + SNAP_MINUTES}
                    aria-valuemax={1440}
                    aria-valuenow={span.to}
                    aria-valuetext={timeLabel(at(span.day, span.to))}
                    onkeydown={(event) => ghostKey(event, "end")}
                  ></div>
                </div>
              {:else}
                <!-- The unsaved event, drawn only: it covers more than one day. -->
                <div
                  class={ghost.allDay ? "placeholder all-day" : "event placeholder"}
                  aria-hidden="true"
                  style:top={ghost.allDay ? undefined : `${top(ghost.from)}px`}
                  style:height={ghost.allDay
                    ? undefined
                    : `${Math.max(top(ghost.to - ghost.from), 4)}px`}
                  style:--event-color={safeColor(placeholder.color)}
                >
                  {#if placeholder.title}
                    <span class="title">{placeholder.title}</span>
                  {/if}
                </div>
              {/if}
            {/if}
            {#if creating && creating.index === index}
              <div
                class="slot"
                style:top="{top(creating.from)}px"
                style:height="{Math.max(top(creating.to - creating.from), 4)}px"
              ></div>
            {/if}
            {#each segments as segment (segment.event.id)}
              {@const event = segment.event}
              {@const dragged = moving?.id === event.id}
              <button
                type="button"
                class="event"
                data-kind={event.occurrence.kind ?? undefined}
                data-past={event.end <= now || undefined}
                data-selected={selected === event.id || undefined}
                data-dragging={dragged || undefined}
                data-movable={canMove(event) || undefined}
                data-continues-before={segment.continuesBefore || undefined}
                data-continues-after={segment.continuesAfter || undefined}
                style:top="{top(segment.top)}px"
                style:height="{top(segment.bottom - segment.top)}px"
                style:inset-inline-start="{(segment.column / segment.columns) * 100}%"
                style:inline-size="{(1 / segment.columns) * 100}%"
                style:--event-color={safeColor(event.occurrence.color)}
                style:--event-ink-auto={inkFor(event.occurrence.color)}
                style:transform={dragged ? `translate(${moving!.x}px, ${moving!.y}px)` : undefined}
                aria-label={label(event)}
                use:contextMenuTrigger={(e) => oncontext?.({ kind: "event", event }, e)}
                onpointerdown={(pointer) => moveDown(pointer, event, day)}
                onpointermove={moveMove}
                onpointerup={moveUp}
                onpointercancel={() => {
                  press = null;
                  moving = null;
                }}
                onclick={() => pick(event)}
              >
                <span class="title">{event.occurrence.summary || m.calendar_untitled()}</span>
                {#if segment.bottom - segment.top >= 45}
                  <span class="time">{timeLabel(event.start)}</span>
                  {@const kind = kindText(event.occurrence.kind)}
                  {#if kind}<span class="time">{kind}</span>{/if}
                {/if}
              </button>
            {/each}
            {#if dropping?.index === index}
              <div class="drop" style:top="{top(dropping.minute)}px" aria-hidden="true"></div>
            {/if}
            {#if sameDay(day, now)}
              <div class="now" style:top="{top(now.getHours() * 60 + now.getMinutes())}px"></div>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .grid {
    --gutter: 56px;

    display: flex;
    flex-direction: column;
    min-block-size: 0;
    block-size: 100%;
    color: var(--color-text);
  }

  .gutter {
    flex: none;
    inline-size: var(--gutter);
  }

  .head,
  .banners {
    display: flex;
    flex: none;
    border-block-end: 1px solid var(--color-border);
    overflow-y: hidden;
    scrollbar-gutter: stable;
  }

  .day-head {
    flex: 1 1 0;
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 6px;
    min-inline-size: 0;
    padding-block: 8px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .number {
    display: inline-grid;
    place-items: center;
    min-inline-size: 26px;
    block-size: 26px;
    border-radius: var(--radius-capsule);
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 600;
  }

  .day-head[data-today] .number {
    background: var(--color-accent);
    color: var(--color-on-accent);
  }

  .day-head[data-red] .weekday,
  .day-head[data-red]:not([data-today]) .number {
    color: var(--color-danger);
  }

  .banner-area {
    display: grid;
    flex: 1 1 0;
    grid-template-columns: repeat(var(--days), minmax(0, 1fr));
    grid-auto-rows: 22px;
    gap: 2px 0;
    min-inline-size: 0;
    padding-block: 4px;
  }

  .banner-column {
    grid-row: 1 / span var(--lanes);
    border-inline-start: 1px solid var(--color-border);
  }

  /* Solid calendar colour (like Google Calendar): the text is near-white on dark
     colours and near-black on light ones (inkFor, from the colour's luminance). */
  .chip,
  .event {
    --event-ink: var(--event-ink-auto, var(--color-text));
  }

  .chip {
    z-index: 1;
    overflow: hidden;
    margin-inline: 2px;
    padding: 0 8px;
    border: 0;
    border-inline-start: 3px solid transparent;
    border-radius: var(--radius-inset);
    background: var(--event-color);
    color: var(--event-ink);
    font: inherit;
    font-size: var(--text-caption);
    line-height: 22px;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .chip[data-movable] {
    cursor: grab;
    touch-action: none;
  }

  .chip[data-dragging] {
    z-index: 3;
    box-shadow: var(--shadow-card);
    cursor: grabbing;
    pointer-events: none;
  }

  .chip[data-continues-before] {
    margin-inline-start: 0;
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }

  .chip[data-continues-after] {
    margin-inline-end: 0;
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }

  .scroll {
    flex: 1 1 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    min-block-size: 0;
  }

  .body {
    display: flex;
    position: relative;
  }

  .hours {
    position: relative;
    block-size: calc(24 * 48px);
  }

  .hour-label {
    position: absolute;
    inset-inline-end: 8px;
    transform: translateY(-50%);
    color: var(--color-muted);
    font-size: var(--text-caption);
    white-space: nowrap;
  }

  .hour-label.second {
    inset-inline: 4px auto;
  }

  .zones {
    display: flex;
    align-items: end;
    justify-content: space-between;
    padding: 0 8px 4px 4px;
    color: var(--color-muted);
    font-size: var(--text-caption);
  }

  .zone {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .columns {
    display: flex;
    flex: 1 1 0;
    min-inline-size: 0;
  }

  .column {
    position: relative;
    flex: 1 1 0;
    min-inline-size: 0;
    block-size: calc(24 * 48px);
    border-inline-start: 1px solid var(--color-border);
    touch-action: pan-y;
    user-select: none;
  }

  /* Decorative: free time is shaded under the lines and events; the layer takes no pointer. */
  .free {
    --shade-free: color-mix(in srgb, var(--color-fill-strong) 70%, transparent);

    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .column[data-today] {
    background: color-mix(in srgb, var(--color-accent) 5%, transparent);
  }

  .line {
    position: absolute;
    inset-inline: 0;
    block-size: 0;
    border-block-start: 1px solid var(--color-border);
    pointer-events: none;
  }

  .slot {
    position: absolute;
    inset-inline: 2px;
    border-radius: var(--radius-inset);
    background: var(--color-accent-soft);
    outline: 1px solid var(--color-accent);
    pointer-events: none;
  }

  .event {
    position: absolute;
    display: flex;
    flex-direction: column;
    gap: 1px;
    overflow: hidden;
    box-sizing: border-box;
    padding: 2px 6px;
    border: 0;
    border-inline-start: 3px solid transparent;
    border-radius: var(--radius-inset);
    background: var(--event-color);
    box-shadow: 0 0 0 1px var(--color-surface);
    color: var(--event-ink);
    font: inherit;
    font-size: var(--text-caption);
    text-align: start;
    cursor: pointer;
    touch-action: none;
  }

  /* Fork (T-977): an event that has ended fades, as in Google Calendar. */

  /* The fill fades toward the page and the text stays readable (T-1200). */
  .event[data-past]:not([data-selected], [data-dragging], [data-kind]),
  .chip[data-past]:not([data-selected], [data-dragging], [data-kind]) {
    --event-ink: var(--color-text);

    background: color-mix(in srgb, var(--event-color) 35%, var(--color-page));
  }

  .event[data-movable] {
    cursor: grab;
  }

  .event[data-dragging] {
    z-index: 3;
    pointer-events: none;
    box-shadow: var(--shadow-card);
    cursor: grabbing;
  }

  /* Away: stripes between the full colour and a lighter mix of it; focus time: a
     light fill with an inner line in the calendar's colour (T-721). */
  .event[data-kind="out_of_office"] {
    background: repeating-linear-gradient(
      135deg,
      var(--event-color) 0 6px,
      color-mix(in srgb, var(--event-color) 60%, var(--color-surface)) 6px 12px
    );
  }

  .event[data-past][data-kind="out_of_office"]:not([data-selected], [data-dragging]) {
    --event-ink: var(--color-text);

    background: repeating-linear-gradient(
      135deg,
      color-mix(in srgb, var(--event-color) 35%, var(--color-page)) 0 6px,
      color-mix(in srgb, var(--event-color) 20%, var(--color-page)) 6px 12px
    );
  }

  .event[data-kind="focus_time"] {
    --event-ink: var(--color-text);

    background: color-mix(in srgb, var(--event-color) 12%, var(--color-surface));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--event-color) 55%, transparent);
  }

  .event[data-continues-before] {
    border-start-start-radius: 0;
  }

  .event[data-continues-after] {
    border-end-start-radius: 0;
  }

  /* The unsaved new event: dashed and translucent in its calendar's colour.
     The all-day one sits at the top of its day column, sticky while the hours
     scroll, so no banner row has to appear and nothing below it moves. */
  .placeholder {
    --event-ink: var(--color-text);

    z-index: 2;
    box-sizing: border-box;
    overflow: hidden;
    border: 1px dashed var(--event-color);
    border-inline-start: 3px solid var(--event-color);
    border-radius: var(--radius-inset);
    background: color-mix(in srgb, var(--event-color) 35%, transparent);
    color: var(--color-text);
    font-size: var(--text-caption);
    pointer-events: none;
  }

  .event.placeholder {
    inset-inline: 2px;
    box-shadow: none;
    cursor: default;
  }

  .event.placeholder[data-editable] {
    padding: 0;
    pointer-events: auto;
    touch-action: none;
  }

  .event.placeholder[data-dragging] {
    pointer-events: none;
    box-shadow: var(--shadow-card);
  }

  .ghost-body {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    box-sizing: border-box;
    padding: 2px 6px;
    cursor: grab;
  }

  .handle {
    position: absolute;
    inset-inline: 0;
    block-size: 6px;
    cursor: ns-resize;
  }

  .handle.start {
    inset-block-start: 0;
  }

  .handle.end {
    inset-block-end: 0;
  }

  .ghost-body:focus-visible,
  .handle:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .placeholder.all-day {
    position: sticky;
    inset-block-start: 2px;
    display: flex;
    align-items: center;
    block-size: 22px;
    margin-inline: 2px;
    padding: 0 6px;
  }

  /* A short event is half an hour (24px) tall: its title has to fit in one
     line of the largest interface size. */
  .title {
    overflow: hidden;
    line-height: 1.25;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .time {
    color: color-mix(in srgb, var(--event-ink) 80%, transparent);
  }

  .placeholder .title {
    min-inline-size: 0;
  }

  /* The ring sits just outside a solid fill, in the text colour, so it stays visible on any calendar colour. */
  .event[data-selected],
  .chip[data-selected] {
    outline: 2px solid var(--color-text);
    outline-offset: 1px;
  }

  .event:focus-visible,
  .chip:focus-visible {
    outline: 2px solid var(--color-text);
    outline-offset: 1px;
  }

  .drop {
    position: absolute;
    inset-inline: 2px;
    z-index: 3;
    block-size: 0;
    border-block-start: 2px dashed var(--color-accent);
    pointer-events: none;
  }

  .now {
    position: absolute;
    inset-inline: 0;
    z-index: 2;
    block-size: 0;
    border-block-start: 2px solid var(--color-danger);
    pointer-events: none;
  }

  .now::before {
    content: "";
    position: absolute;
    inset-inline-start: -4px;
    inset-block-start: -5px;
    inline-size: 8px;
    block-size: 8px;
    border-radius: var(--radius-capsule);
    background: var(--color-danger);
  }

  @media (forced-colors: active) {
    .event,
    .chip {
      border: 1px solid CanvasText;
    }

    .placeholder {
      border: 1px dashed CanvasText;
    }
  }
</style>
