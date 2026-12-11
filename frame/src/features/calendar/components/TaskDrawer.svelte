<!--
  Open tasks beside the calendar (T-724). A task dragged onto a time slot gets
  a block of its own length there; the button on each row does the same at
  the next free hour, for keyboards. Once the new event is listed, the task
  takes its time and a link to it. The drawer hands the grid its drop while
  it shows, so none of this loads until it is opened.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { CalendarAdd01Icon, Cancel01Icon } from "@hugeicons/core-free-icons";
  import { taskSession, type TaskRow } from "$domain/resources";
  import { dateLocale, timeOptions } from "$domain/time";
  import {
    blockMinutes,
    calendar,
    formForSlot,
    formToDraft,
    sameDay,
    timeBlockOf,
    TASK_DRAG,
    type CalendarFault,
    type DraggedTask,
    type PlacedEvent,
  } from "$domain/calendar";
  import * as m from "$shared/i18n/messages";
  import IconButton from "$shared/ui/IconButton";
  import { faultText } from "../lib/format";

  let {
    profile,
    calendarId,
    events,
    anchor,
    drop = $bindable(),
    onclose,
  }: {
    profile: string;
    /** Where new blocks go: the usual calendar, null when none takes events. */
    calendarId: string | null;
    /** The events the page shows, where a new block is looked for. */
    events: readonly PlacedEvent[];
    /** The first day the page shows. */
    anchor: Date;
    /** What a drop on the grid calls while the drawer shows. */
    drop?: (task: DraggedTask, start: Date) => void;
    onclose: () => void;
  } = $props();

  const writable = $derived(calendarId !== null);

  // The drawer owns the session's lifetime while it shows.
  let session = $state.raw(untrack(() => taskSession(profile, "calendar")));
  $effect(() => {
    const owner = profile;
    return untrack(() => {
      const current = taskSession(owner, "calendar");
      session = current;
      void current.start();
      return () => current.stop();
    });
  });

  $effect(() => {
    drop = (task, start) => void block(task, start);
    return () => (drop = undefined);
  });

  type Pending = {
    taskId: string;
    title: string;
    calendarId: string;
    uid: string;
    minutes: number;
  };
  let waiting = $state<Pending[]>([]);
  let busy = $state(false);
  let fault = $state<CalendarFault | null>(null);

  async function block(task: DraggedTask, start: Date) {
    const target = calendarId;
    if (!target || busy) return;
    const minutes = blockMinutes(task.duration);
    const end = new Date(start.getTime() + minutes * 60_000);
    const draft = formToDraft({ ...formForSlot(target, start, end), summary: task.title });
    fault = null;
    if (!draft.ok) {
      fault = "invalid_input";
      return;
    }
    busy = true;
    const created = await calendar.createEvent(target, draft.draft);
    busy = false;
    if (!created.ok) {
      fault = created.error;
      return;
    }
    const { calendar_id, uid } = created.value;
    waiting = [
      ...waiting,
      { taskId: task.id, title: task.title, calendarId: calendar_id, uid, minutes },
    ];
  }

  /** The keyboard way: the next full hour today, else 09:00 on the day shown. */
  function schedule(task: DraggedTask) {
    const now = new Date();
    const start = sameDay(anchor, now)
      ? new Date(now.getFullYear(), now.getMonth(), now.getDate(), Math.min(23, now.getHours() + 1))
      : new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate(), 9);
    void block(task, start);
  }

  // A block is linked once its event is listed, so the link names the event
  // exactly as the views do.
  $effect(() => {
    const ready = waiting.flatMap((entry) => {
      const event = events.find(
        (item) =>
          item.occurrence.uid === entry.uid && item.occurrence.calendar_id === entry.calendarId,
      );
      return event ? [{ entry, event }] : [];
    });
    if (ready.length === 0) return;
    untrack(() => {
      waiting = waiting.filter((entry) => !ready.some((done) => done.entry === entry));
      for (const { entry, event } of ready) {
        void session
          .timeBlock(entry.taskId, timeBlockOf(event, entry.minutes, entry.title))
          .then((linked) => {
            if (!linked) fault = "unavailable";
          });
      }
    });
  });

  const open = $derived(session.rows.filter((row) => row.status !== "done" && !row.pending));

  const carried = (row: TaskRow): DraggedTask => ({
    id: row.id,
    title: row.title,
    duration: row.duration,
  });

  function drag(event: DragEvent, row: TaskRow) {
    if (!event.dataTransfer) return;
    event.dataTransfer.effectAllowed = "copy";
    event.dataTransfer.setData(TASK_DRAG, JSON.stringify(carried(row)));
    event.dataTransfer.setData("text/plain", row.title);
  }

  const planned = (row: TaskRow): string | null => {
    if (!row.dueDate) return null;
    const [year, month, day] = row.dueDate.split("-").map(Number);
    const [hour, minute] = (row.dueTime ?? "").split(":").map(Number);
    const date = new Date(year!, month! - 1, day!, hour ?? 0, minute ?? 0);
    if (Number.isNaN(date.getTime())) return null;
    const options: Intl.DateTimeFormatOptions = row.dueTime
      ? {
          weekday: "short",
          day: "numeric",
          month: "short",
          hour: "numeric",
          minute: "2-digit",
          ...timeOptions(),
        }
      : { weekday: "short", day: "numeric", month: "short" };
    return date.toLocaleString(dateLocale(), options);
  };
</script>

<section class="drawer" aria-label={m.calendar_tasks()}>
  <header>
    <h2>{m.calendar_tasks()}</h2>
    <IconButton icon={Cancel01Icon} label={m.calendar_close()} onclick={onclose} />
  </header>
  <p class="hint">{writable ? m.calendar_tasks_hint() : m.calendar_no_writable()}</p>
  {#if fault}<p class="note" role="alert">{faultText(fault)}</p>{/if}
  {#if session.failure && open.length === 0}
    <p class="note" role="alert">{m.calendar_tasks_failed()}</p>
  {:else if open.length === 0}
    <p class="note" role="status">
      {session.loading ? m.calendar_loading() : m.calendar_tasks_empty()}
    </p>
  {:else}
    <ul>
      {#each open as row (row.id)}
        {@const when = planned(row)}
        <li draggable={writable} data-task-id={row.id} ondragstart={(event) => drag(event, row)}>
          <span class="text">
            <span class="title">{row.title}</span>
            {#if when}<span class="when">{m.calendar_tasks_planned({ when })}</span>{/if}
          </span>
          <IconButton
            icon={CalendarAdd01Icon}
            label={m.calendar_tasks_schedule({ title: row.title })}
            size={14}
            disabled={!writable}
            pending={busy}
            onclick={() => schedule(carried(row))}
          />
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .drawer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-block-size: 0;
    padding: 12px 16px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
  }

  .hint,
  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 4px 6px 8px;
    border-radius: var(--radius-row);
  }

  li[draggable="true"] {
    cursor: grab;
  }

  li:hover {
    background: var(--color-fill-hover);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-inline-size: 0;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .when {
    color: var(--color-muted);
    font-size: var(--text-caption);
  }
</style>
