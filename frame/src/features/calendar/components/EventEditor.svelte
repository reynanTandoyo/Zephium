<!--
  Create or change an event. The form holds a local draft; saving is a native
  call the page makes and settles, so a failure stays here with its reason and
  nothing is shown as saved until the backend says so. A repeating event is
  edited with a scope chosen beforehand: `this` leaves the repeat rule alone.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import Select from "$shared/ui/Select";
  import RecurrenceFields from "./RecurrenceFields.svelte";
  import Switch from "$shared/ui/Switch";
  import TextArea from "$shared/ui/TextArea";
  import { formForSlot, formToDraft, type EventForm, type Scope } from "$domain/calendar";
  import type { CalendarFault } from "$domain/calendar";
  import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
  import { faultText, reminderLabel, safeColor } from "../lib/format";

  let {
    initial,
    slot,
    editing,
    scope,
    fixedTimes = false,
    calendars,
    pending,
    fault,
    onsave,
    oncancel,
    ondraft,
  }: {
    initial: EventForm;
    /** Updated slot from a click or drag on the grid while creating a new event. */
    slot?: { seq: number; start: Date; end: Date; allDay: boolean };
    /** An existing event is being changed, not a new one made. */
    editing: boolean;
    /** Which events a repeating event's change applies to; null when it does not repeat. */
    scope: Scope | null;
    /** True when the series's times and repeat rule cannot be changed here. */
    fixedTimes?: boolean;
    calendars: readonly {
      id: string;
      name: string;
      accountLabel?: string;
      color?: string | null;
      oneReminder?: boolean;
    }[];
    pending: boolean;
    fault: CalendarFault | null;
    onsave: (calendar: string, draft: CalendarEventDraftV1) => void;
    oncancel: () => void;
    /** The draft as it is now, after its title, calendar, times or all-day
     *  changed; at most once per frame. */
    ondraft?: (form: EventForm) => void;
  } = $props();

  // The draft is the person's to change; `initial` only seeds it.
  // svelte-ignore state_referenced_locally
  let form = $state<EventForm>({ ...initial });
  let invalid = $state<"range" | "reminder" | "recurrence" | null>(null);
  // svelte-ignore state_referenced_locally
  let appliedSeq = slot?.seq ?? 0;

  $effect(() => {
    if (!slot || slot.seq === appliedSeq) return;
    appliedSeq = slot.seq;
    const next = formForSlot(form.calendarId, slot.start, slot.end, slot.allDay);
    form.startDate = next.startDate;
    form.startTime = next.startTime;
    form.endDate = next.endDate;
    form.endTime = next.endTime;
    form.allDay = next.allDay;
  });

  // Tell the page what the draft looks like, so the grid can draw it.
  $effect(() => {
    if (!ondraft) return;
    void [
      form.summary,
      form.calendarId,
      form.allDay,
      form.startDate,
      form.startTime,
      form.endDate,
      form.endTime,
    ];
    const report = ondraft;
    const frame = requestAnimationFrame(() => report(untrack(() => $state.snapshot(form))));
    return () => cancelAnimationFrame(frame);
  });

  const reminderOptions = $derived([
    { value: "", label: m.calendar_reminder_none() },
    ...[0, 5, 10, 15, 30, 60, 1440].map((minutes) => ({
      value: String(minutes),
      label: reminderLabel(minutes),
    })),
  ]);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (pending) return;
    const result = formToDraft(form);
    if (!result.ok) {
      invalid = result.error;
      return;
    }
    invalid = null;
    onsave(form.calendarId, result.draft);
  }
</script>

<form
  class="editor"
  onsubmit={submit}
  aria-label={editing ? m.calendar_edit_title() : m.calendar_new_title()}
>
  <header>
    <h2>{editing ? m.calendar_edit_title() : m.calendar_new_title()}</h2>
    <IconButton
      icon={Cancel01Icon}
      label={m.calendar_cancel()}
      size={14}
      buttonSize={28}
      onclick={oncancel}
    />
  </header>

  <Field
    label={m.calendar_field_title()}
    bind:value={form.summary}
    autocomplete="off"
    maxlength={1000}
  />

  {#if !editing && calendars.length > 1}
    <Select
      label={m.calendar_field_calendar()}
      options={calendars.map((entry) => ({
        value: entry.id,
        label: entry.name,
        group: entry.accountLabel,
      }))}
      bind:value={form.calendarId}
    >
      {#snippet lead(id)}
        {@const entry = calendars.find((item) => item.id === id)}
        <span class="cal-dot" style:background={safeColor(entry?.color ?? null)}></span>
      {/snippet}
    </Select>
  {/if}

  <Switch
    label={m.calendar_all_day()}
    checked={form.allDay}
    disabled={fixedTimes}
    onchange={(checked) => (form.allDay = checked)}
  />

  <div class="pair">
    <Field
      label={m.calendar_field_start_date()}
      type="date"
      bind:value={form.startDate}
      disabled={fixedTimes}
      required
    />
    {#if !form.allDay}
      <Field
        label={m.calendar_field_start_time()}
        type="time"
        bind:value={form.startTime}
        disabled={fixedTimes}
        required
      />
    {/if}
  </div>
  <div class="pair">
    <Field
      label={m.calendar_field_end_date()}
      type="date"
      bind:value={form.endDate}
      disabled={fixedTimes}
      required
      error={invalid === "range" ? m.calendar_error_range() : undefined}
    />
    {#if !form.allDay}
      <Field
        label={m.calendar_field_end_time()}
        type="time"
        bind:value={form.endTime}
        disabled={fixedTimes}
        required
      />
    {/if}
  </div>

  <Field label={m.calendar_field_location()} bind:value={form.location} autocomplete="off" />
  <TextArea label={m.calendar_field_notes()} bind:value={form.description} />

  {#if scope === "this"}
    <p class="hint">{m.calendar_scope_this_hint()}</p>
  {:else if fixedTimes}
    <p class="hint">{m.calendar_series_times_fixed()}</p>
  {:else}
    <RecurrenceFields
      bind:recurrence={form.recurrence}
      error={invalid === "recurrence" ? m.calendar_error_recurrence() : undefined}
    />
    {#if scope === "all"}
      <p class="hint">{m.calendar_apply_all()}</p>
    {/if}
  {/if}
  <Select
    label={m.calendar_field_reminder()}
    options={reminderOptions}
    bind:value={form.reminder}
  />
  {#if calendars.find((entry) => entry.id === form.calendarId)?.oneReminder}
    <p class="hint">{m.calendar_microsoft_one_reminder()}</p>
  {/if}

  {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}

  <div class="actions">
    <Button type="submit" variant="primary" {pending}>
      {pending ? m.calendar_saving() : m.calendar_save()}
    </Button>
    <Button disabled={pending} onclick={oncancel}>{m.calendar_cancel()}</Button>
  </div>
</form>

<style>
  .editor {
    display: grid;
    align-content: start;
    gap: 12px;
    padding: 16px;
    color: var(--color-text);
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
  }

  .cal-dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
  }

  .hint {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
