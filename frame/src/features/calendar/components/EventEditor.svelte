<!--
  Create or change an event. The form holds a local draft; saving is a native
  call the page makes and settles, so a failure stays here with its reason and
  nothing is shown as saved until the backend says so. A repeating event is
  edited with a scope chosen beforehand: `this` leaves the repeat rule alone.
-->
<script lang="ts" module>
  // The repeat fields load apart from the Calendar page (bundle budget), and
  // start loading with this module, so they are ready before an editor shows
  // and nothing below them moves when they appear (DEC-022).
  const loadRecurrenceFields = () => import("./RecurrenceFields.svelte");
  void loadRecurrenceFields().catch(() => {});
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import DateField from "$shared/ui/DateField";
  import Field from "$shared/ui/Field";
  import TimeField from "$shared/ui/TimeField";
  import { dateFieldProps, timeFieldProps } from "$domain/time";
  import IconButton from "$shared/ui/IconButton";
  import Select from "$shared/ui/Select";
  import LazyView from "$shared/ui/LazyView";
  import Switch from "$shared/ui/Switch";
  import TextArea from "$shared/ui/TextArea";
  import {
    formForSlot,
    formToDraft,
    moveStart,
    type EventForm,
    type EventKind,
    type Scope,
  } from "$domain/calendar";
  import type { CalendarFault } from "$domain/calendar";
  import type {
    CalendarEventDraftV1,
    CalendarLocationSuggestionV1,
    CalendarPersonV1,
  } from "$shared/ipc/bindings";
  import { commands } from "$shared/ipc/bindings";
  import { faultText, reminderLabel, safeColor } from "../lib/format";
  import { TIME_ZONES, zoneLabel } from "$shared/lib/time-zones";

  let {
    initial,
    slot,
    editing,
    scope,
    fixedTimes = false,
    movable = false,
    calendars,
    room = "",
    guestsAllowed = false,
    people = [],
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
    /** An existing event may move to another calendar (T-723). */
    movable?: boolean;
    calendars: readonly {
      id: string;
      name: string;
      accountLabel?: string;
      color?: string | null;
      oneReminder?: boolean;
      /** The video call the account can make for a new event (T-729). */
      call?: "meet" | "teams" | null;
    }[];
    /** The person's own meeting room, added to the notes on request; empty for none. */
    room?: string;
    /** Guests may be invited or changed here: a new event, or one the
     *  person organizes (T-718). */
    guestsAllowed?: boolean;
    /** The guests the event has, with their replies. */
    people?: readonly CalendarPersonV1[];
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
  // Ask the account for a Meet or Teams call when the new event is saved.
  let addCall = $state(false);
  const callKind = $derived(
    editing ? null : (calendars.find((entry) => entry.id === form.calendarId)?.call ?? null),
  );
  const roomAdded = $derived(room !== "" && form.description.includes(room));

  function addRoom() {
    const notes = form.description.trimEnd();
    form.description = notes === "" ? room : `${notes}\n\n${room}`;
  }
  let suggestions = $state<CalendarLocationSuggestionV1[]>([]);
  let locationOpen = $state(false);
  let locationSeq = 0;
  let locationTimer: ReturnType<typeof setTimeout> | null = null;
  // svelte-ignore state_referenced_locally
  let appliedSeq = slot?.seq ?? 0;

  function searchLocations(query: string) {
    if (locationTimer) clearTimeout(locationTimer);
    const trimmed = query.trim();
    if (trimmed.length < 2) {
      suggestions = [];
      locationOpen = false;
      return;
    }
    const seq = ++locationSeq;
    locationTimer = setTimeout(async () => {
      try {
        const res = await commands.calendarSearchLocations(trimmed);
        if (seq !== locationSeq) return;
        if (res.status === "ok" && res.data.length > 0) {
          suggestions = res.data;
          locationOpen = true;
        } else {
          suggestions = [];
          locationOpen = false;
        }
      } catch {
        if (seq === locationSeq) {
          suggestions = [];
          locationOpen = false;
        }
      }
    }, 250);
  }

  function pickLocation(item: CalendarLocationSuggestionV1) {
    locationSeq += 1;
    if (locationTimer) clearTimeout(locationTimer);
    form.location = item.label;
    suggestions = [];
    locationOpen = false;
  }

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
      form.wallZone,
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

  // The zone the times are written in (T-722): this computer's, or one picked.
  const ownZone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const zoneOptions = $derived([
    { value: "", label: m.calendar_zone_own({ zone: zoneLabel(ownZone) }) },
    ...[
      ...TIME_ZONES,
      ...(form.wallZone && !(TIME_ZONES as readonly string[]).includes(form.wallZone)
        ? [form.wallZone]
        : []),
    ].map((zone) => ({ value: zone, label: zoneLabel(zone) })),
  ]);

  // Away and focus events (T-721). Microsoft has no focus time, and Google
  // keeps the type an event was made with.
  const account = $derived(calendars.find((entry) => entry.id === form.calendarId)?.call ?? null);
  const kindFixed = $derived(editing && account === "meet");
  const kindOptions = $derived(
    (["default", "out_of_office", "focus_time"] as const)
      .filter((kind) => kind !== "focus_time" || account !== "teams")
      .map((kind) => ({
        value: kind,
        label:
          kind === "default"
            ? m.calendar_kind_default()
            : kind === "out_of_office"
              ? m.calendar_kind_out_of_office()
              : m.calendar_kind_focus_time(),
      })),
  );
  // A kind the chosen calendar cannot keep goes back to an ordinary event.
  const kindShown = $derived(
    kindOptions.some((option) => option.value === (form.kind ?? "default"))
      ? (form.kind ?? "default")
      : "default",
  );

  /** Google keeps at most five reminders; Microsoft one (T-725). */
  const MAX_REMINDERS = 5;
  const oneReminder = $derived(
    calendars.find((entry) => entry.id === form.calendarId)?.oneReminder === true,
  );

  /** The choices of a further reminder: the usual times, and its own when it is another. */
  function choicesFor(minutes: number) {
    const usual = [0, 5, 10, 15, 30, 60, 1440];
    const all = usual.includes(minutes) ? usual : [...usual, minutes].sort((a, b) => a - b);
    return all.map((value) => ({ value: String(value), label: reminderLabel(value) }));
  }

  /** Adds the first usual time not taken yet. */
  function addReminder() {
    const taken = new Set([Number(form.reminder), ...form.moreReminders]);
    const next = [10, 30, 60, 1440, 5, 15, 0].find((minutes) => !taken.has(minutes));
    if (next !== undefined) form.moreReminders.push(next);
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (pending) return;
    const result = formToDraft(
      form.kind === undefined ? form : { ...form, kind: kindShown as EventKind },
    );
    if (!result.ok) {
      invalid = result.error;
      return;
    }
    invalid = null;
    onsave(
      form.calendarId,
      addCall && callKind ? { ...result.draft, online_meeting: true } : result.draft,
    );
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

  <section class="group">
    <Field
      label={m.calendar_field_title()}
      bind:value={form.summary}
      autocomplete="off"
      maxlength={1000}
    />

    {#if (!editing || movable) && calendars.length > 1}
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
  </section>

  <section class="group">
    <div class="option">
      <Switch
        label={m.calendar_all_day()}
        checked={form.allDay}
        disabled={fixedTimes}
        onchange={(checked) => (form.allDay = checked)}
      />
    </div>

    <div class="pair">
      <DateField
        label={m.calendar_field_start_date()}
        {...dateFieldProps()}
        value={form.startDate}
        onchange={(date) => (form = moveStart(form, { date }))}
        disabled={fixedTimes}
        required
      />
      {#if !form.allDay}
        <TimeField
          label={m.calendar_field_start_time()}
          {...timeFieldProps()}
          value={form.startTime}
          onchange={(time) => (form = moveStart(form, { time }))}
          disabled={fixedTimes}
          required
        />
      {/if}
    </div>
    <div class="pair">
      <DateField
        label={m.calendar_field_end_date()}
        {...dateFieldProps()}
        bind:value={form.endDate}
        disabled={fixedTimes}
        required
        error={invalid === "range" ? m.calendar_error_range() : undefined}
      />
      {#if !form.allDay}
        <TimeField
          label={m.calendar_field_end_time()}
          {...timeFieldProps()}
          bind:value={form.endTime}
          disabled={fixedTimes}
          required
        />
      {/if}
    </div>
    {#if !form.allDay && !fixedTimes}
      <Select
        label={m.calendar_field_time_zone()}
        options={zoneOptions}
        value={form.wallZone ?? ""}
        onchange={(value) => {
          form.wallZone = value || null;
          if (value) form.zone = value;
        }}
      />
    {/if}
  </section>

  <section class="group">
    <div
      class="location-wrap"
      onfocusout={(e) => {
        const next = e.relatedTarget as Node | null;
        if (!next || !e.currentTarget.contains(next)) locationOpen = false;
      }}
    >
      <Field
        label={m.calendar_field_location()}
        bind:value={form.location}
        autocomplete="off"
        oninput={() => searchLocations(form.location)}
        onfocus={() => {
          if (suggestions.length > 0) locationOpen = true;
        }}
        onkeydown={(e) => {
          if (e.key === "Escape") locationOpen = false;
        }}
      />
      {#if locationOpen && suggestions.length > 0}
        <div class="location-menu" role="listbox" aria-label={m.calendar_field_location()}>
          {#each suggestions as item (item.label)}
            <button
              type="button"
              class="location-option"
              role="option"
              aria-selected={form.location === item.label}
              onpointerdown={(e) => {
                e.preventDefault();
                pickLocation(item);
              }}
            >
              <span class="loc-name">{item.name}</span>
              <span class="loc-label">{item.label}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
    {#if callKind || (room && !roomAdded)}
      <div class="call" role="group" aria-label={m.calendar_call_link()}>
        {#if callKind}
          <div class="option">
            <Switch
              label={callKind === "meet" ? m.calendar_call_meet() : m.calendar_call_teams()}
              checked={addCall}
              onchange={(checked) => (addCall = checked)}
            />
          </div>
        {/if}
        {#if room && !roomAdded && !(addCall && callKind)}
          <Button size="compact" onclick={addRoom}>{m.calendar_call_room()}</Button>
        {/if}
        {#if addCall && callKind}<p class="hint">{m.calendar_call_after_save()}</p>{/if}
      </div>
    {/if}
    <TextArea label={m.calendar_field_notes()} bind:value={form.description} />

    {#if scope === "this"}
      <p class="hint">{m.calendar_scope_this_hint()}</p>
    {:else if fixedTimes}
      <p class="hint">{m.calendar_series_times_fixed()}</p>
    {:else}
      <LazyView
        loader={loadRecurrenceFields}
        loadingLabel={m.calendar_loading()}
        failureLabel={m.calendar_load_failed()}
        retryLabel={m.calendar_retry()}
      >
        {#snippet children(RecurrenceFields)}<RecurrenceFields
            bind:recurrence={form.recurrence}
            error={invalid === "recurrence" ? m.calendar_error_recurrence() : undefined}
          />{/snippet}
      </LazyView>
      {#if scope === "all"}
        <p class="hint">{m.calendar_apply_all()}</p>
      {/if}
    {/if}
    <Select
      label={m.calendar_field_kind()}
      options={kindOptions}
      value={kindShown}
      disabled={kindFixed}
      onchange={(value) => (form.kind = value as EventKind)}
    />
    {#if kindFixed}<p class="hint">{m.calendar_kind_fixed()}</p>{/if}
    <Select
      label={m.calendar_field_reminder()}
      options={reminderOptions}
      bind:value={form.reminder}
    />
    {#each form.moreReminders as minutes, index (index)}
      <div class="reminder">
        <Select
          label={`${m.calendar_field_reminder()} ${index + 2}`}
          labelHidden
          options={choicesFor(minutes)}
          value={String(minutes)}
          onchange={(value) => (form.moreReminders[index] = Number(value))}
        />
        <IconButton
          icon={Cancel01Icon}
          label={m.calendar_reminder_remove()}
          size={14}
          buttonSize={28}
          onclick={() => form.moreReminders.splice(index, 1)}
        />
      </div>
    {/each}
    {#if form.reminder !== "" && !oneReminder && form.moreReminders.length < MAX_REMINDERS - 1}
      <div class="add-reminder">
        <Button size="compact" variant="ghost" onclick={addReminder}
          >{m.calendar_reminder_add()}</Button
        >
      </div>
    {/if}
    {#if oneReminder}
      <p class="hint">{m.calendar_microsoft_one_reminder()}</p>
    {/if}
  </section>

  {#if guestsAllowed && scope !== "this"}
    <section class="group">
      <!-- Guests load when an event that can have them is edited. -->
      <LazyView
        loader={() => import("./GuestsField.svelte")}
        loadingLabel={m.calendar_loading()}
        failureLabel={m.calendar_load_failed()}
        retryLabel={m.calendar_retry()}
      >
        {#snippet children(GuestsField)}<GuestsField
            bind:guests={
              () => form.guests ?? [],
              (next: string[]) => {
                form.guests = next;
                form.guestsEdited = true;
              }
            }
            {people}
          />{/snippet}
      </LazyView>
    </section>
  {/if}

  <!-- The foot stays at the panel's bottom edge while the fields scroll, so
       Save, Cancel and a refused save's reason are never cut off (T-1198). -->
  <div class="foot">
    {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}

    <div class="actions">
      <Button type="submit" variant="primary" {pending}>
        {pending ? m.calendar_saving() : m.calendar_save()}
      </Button>
      <Button disabled={pending} onclick={oncancel}>{m.calendar_cancel()}</Button>
    </div>
  </div>
</form>

<style>
  /* The same frame as the event's details (EventDetails): 16px from the
     panel's edges on every side, and a title row as wide as the cards, so the
     title starts on the cards' edge and the close button ends on it. */
  .editor {
    display: grid;
    align-content: start;
    gap: 10px;
    padding: 16px 16px 0;
    color: var(--color-text);
  }

  /* A field reached by keyboard scrolls clear of the foot. */
  .editor :global(:focus) {
    scroll-margin-block-end: 72px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;

    /* The title row carries no rule: the base layer draws every border solid. */
    border: none;
    min-block-size: 28px;
  }

  /* A switch is labelled at the size and weight of every field label here,
     not at body size. (`.copy` is the Switch's own label box; naming it keeps
     this rule above the Switch's body-size one.) */
  .option :global(.copy > label) {
    font-size: var(--text-label);
    font-weight: 500;
  }

  .group {
    display: grid;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-card);
    background: var(--color-fill);
    border: 1px solid var(--color-border);
  }

  .location-wrap {
    position: relative;
  }

  .location-menu {
    position: absolute;
    inset-inline: 0;
    inset-block-start: calc(100% + 4px);
    z-index: 30;
    display: grid;
    max-block-size: 200px;
    overflow-y: auto;
    padding: 4px;
    border-radius: var(--radius-card);
    background: var(--color-float);
    border: 1px solid var(--color-border);
    box-shadow: var(--shadow-menu);
  }

  .location-option {
    display: grid;
    gap: 1px;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .location-option:hover {
    background: var(--color-hover);
  }

  .loc-name {
    font-size: var(--text-label);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .loc-label {
    font-size: var(--text-micro);
    color: var(--color-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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

  .reminder {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
  }

  .add-reminder {
    display: flex;
  }

  .call {
    display: grid;
    justify-items: start;
    gap: 6px;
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

  .foot {
    position: sticky;
    inset-block-end: 0;
    z-index: 1;
    display: grid;
    gap: 8px;
    margin-inline: -16px;
    padding: 10px 16px 16px;
    background: var(--color-surface);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
