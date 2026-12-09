<!--
  The repeat rule of an event or series: how often, which weekdays, when it
  ends. A rule the form cannot express is shown as it is and kept untouched.
-->
<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { getLocale } from "$shared/i18n/runtime";
  import Field from "$shared/ui/Field";
  import Select from "$shared/ui/Select";
  import { maxDaysInMonth, WEEKDAYS, type RecurrenceForm } from "$domain/calendar";
  import { weekdayShort } from "../lib/format";

  let {
    recurrence = $bindable(),
    error,
  }: {
    recurrence: RecurrenceForm;
    error?: string;
  } = $props();

  const uid = $props.id();

  const freqOptions = $derived([
    { value: "none", label: m.calendar_repeat_none() },
    { value: "daily", label: m.calendar_repeat_daily() },
    { value: "weekdays", label: "Every weekday (Mon–Fri)" },
    { value: "weekly", label: m.calendar_repeat_weekly() },
    { value: "monthly", label: m.calendar_repeat_monthly() },
    { value: "yearly", label: m.calendar_repeat_yearly() },
  ]);
  const selectValue = $derived(
    recurrence.freq === "weekly" &&
      recurrence.interval === "1" &&
      recurrence.byDay.length === 5 &&
      ["MO", "TU", "WE", "TH", "FR"].every((d) => recurrence.byDay.includes(d))
      ? "weekdays"
      : recurrence.freq,
  );
  const endsOptions = $derived([
    { value: "never", label: m.calendar_ends_never() },
    { value: "count", label: m.calendar_ends_count() },
    { value: "until", label: m.calendar_ends_until() },
  ]);
  const ordinalOptions = $derived([
    { value: "1", label: m.calendar_ordinal_first() },
    { value: "2", label: m.calendar_ordinal_second() },
    { value: "3", label: m.calendar_ordinal_third() },
    { value: "4", label: m.calendar_ordinal_fourth() },
    { value: "5", label: m.calendar_ordinal_fifth() },
    { value: "-1", label: m.calendar_ordinal_last() },
  ]);
  const weekdayOptions = $derived.by(() => {
    const format = new Intl.DateTimeFormat(getLocale(), { weekday: "long" });
    return WEEKDAYS.map((day, index) => ({
      value: day,
      label: format.format(new Date(2026, 0, 5 + index)),
    }));
  });
  const monthOptions = $derived.by(() => {
    const format = new Intl.DateTimeFormat(getLocale(), { month: "long" });
    return Array.from({ length: 12 }, (_, index) => ({
      value: String(index + 1),
      label: format.format(new Date(2026, index, 1)),
    }));
  });
  const yearlyMaxDay = $derived(
    recurrence.yearMonth ? maxDaysInMonth(Number(recurrence.yearMonth)) : 31,
  );
  const validDay = (value: string, max: number) => {
    const trimmed = value.trim();
    const n = Number(trimmed);
    return trimmed !== "" && Number.isInteger(n) && n >= 1 && n <= max;
  };
  const dayInvalid = $derived(
    (recurrence.freq === "monthly" &&
      recurrence.monthMode === "day" &&
      recurrence.monthDay.trim() !== "" &&
      !validDay(recurrence.monthDay, 31)) ||
      (recurrence.freq === "yearly" &&
        (recurrence.yearMonth.trim() !== "" || recurrence.yearDay.trim() !== "") &&
        !validDay(recurrence.yearDay, yearlyMaxDay)),
  );
  const unit = $derived(
    recurrence.freq === "daily"
      ? m.calendar_unit_days()
      : recurrence.freq === "weekly"
        ? m.calendar_unit_weeks()
        : recurrence.freq === "monthly"
          ? m.calendar_unit_months()
          : m.calendar_unit_years(),
  );
  // 2026-01-05 is a Monday: the names come from the interface language.
  const dayName = (index: number) => weekdayShort(new Date(2026, 0, 5 + index));

  function setFreq(value: string) {
    if (value === "weekdays") {
      recurrence.freq = "weekly";
      recurrence.interval = "1";
      recurrence.byDay = ["MO", "TU", "WE", "TH", "FR"];
      return;
    }
    const next = value as RecurrenceForm["freq"];
    recurrence.freq = next;
    if (next === "monthly" && recurrence.monthMode === "day" && recurrence.monthDay === "") {
      recurrence.monthDay = "1";
    } else if (next === "yearly") {
      if (recurrence.yearMonth === "") recurrence.yearMonth = "1";
      if (recurrence.yearDay === "") recurrence.yearDay = "1";
    }
  }

  function setMonthMode(mode: "day" | "weekday" | "last_day") {
    recurrence.monthMode = mode;
    if (mode === "day" && recurrence.monthDay === "") {
      recurrence.monthDay = "1";
    }
  }

  function toggle(day: string, on: boolean) {
    recurrence.byDay = on
      ? WEEKDAYS.filter((entry) => entry === day || recurrence.byDay.includes(entry))
      : recurrence.byDay.filter((entry) => entry !== day);
  }
</script>

{#if recurrence.freq === "custom"}
  <div class="custom">
    <span class="label">{m.calendar_field_repeat()}</span>
    <p>{m.calendar_repeat_custom()}</p>
    {#if recurrence.rrule}<code>{recurrence.rrule}</code>{/if}
  </div>
{:else}
  <Select
    label={m.calendar_field_repeat()}
    options={freqOptions}
    value={selectValue}
    onchange={setFreq}
  />
  {#if recurrence.freq !== "none"}
    <div class="every">
      <Field
        label={m.calendar_field_interval()}
        type="number"
        min="1"
        max="1000"
        inputmode="numeric"
        value={recurrence.interval}
        oninput={(event) => (recurrence.interval = event.currentTarget.value)}
      />
      <span class="unit">{unit}</span>
    </div>
    {#if recurrence.freq === "weekly"}
      <fieldset class="days">
        <legend>{m.calendar_repeat_on()}</legend>
        {#each WEEKDAYS as day, index (day)}
          <label>
            <input
              type="checkbox"
              checked={recurrence.byDay.includes(day)}
              onchange={(event) => toggle(day, event.currentTarget.checked)}
            />
            <span>{dayName(index)}</span>
          </label>
        {/each}
      </fieldset>
    {:else if recurrence.freq === "monthly"}
      <fieldset class="days">
        <legend>{m.calendar_repeat_on()}</legend>
        <label>
          <input
            type="radio"
            name={`${uid}-month-mode`}
            value="day"
            checked={recurrence.monthMode === "day"}
            onchange={() => setMonthMode("day")}
          />
          <span>{m.calendar_repeat_monthly_on_day()}</span>
        </label>
        <label>
          <input
            type="radio"
            name={`${uid}-month-mode`}
            value="last_day"
            checked={recurrence.monthMode === "last_day"}
            onchange={() => setMonthMode("last_day")}
          />
          <span>Last day of month</span>
        </label>
        <label>
          <input
            type="radio"
            name={`${uid}-month-mode`}
            value="weekday"
            checked={recurrence.monthMode === "weekday"}
            onchange={() => setMonthMode("weekday")}
          />
          <span>{m.calendar_repeat_monthly_on_weekday()}</span>
        </label>
      </fieldset>
      {#if recurrence.monthMode === "day"}
        <Field
          label={m.calendar_field_month_day()}
          type="number"
          min="1"
          max="31"
          inputmode="numeric"
          value={recurrence.monthDay}
          oninput={(event) => (recurrence.monthDay = event.currentTarget.value)}
        />
      {:else if recurrence.monthMode === "weekday"}
        <div class="pair">
          <Select
            label={m.calendar_field_ordinal()}
            options={ordinalOptions}
            value={recurrence.monthNth}
            onchange={(value) => (recurrence.monthNth = value)}
          />
          <Select
            label={m.calendar_field_weekday()}
            options={weekdayOptions}
            value={recurrence.monthWeekday}
            onchange={(value) => (recurrence.monthWeekday = value)}
          />
        </div>
      {/if}
    {:else if recurrence.freq === "yearly"}
      <div class="pair">
        <Select
          label={m.calendar_field_month()}
          options={monthOptions}
          value={recurrence.yearMonth}
          onchange={(value) => (recurrence.yearMonth = value)}
        />
        <Field
          label={m.calendar_field_month_day()}
          type="number"
          min="1"
          max={yearlyMaxDay}
          inputmode="numeric"
          value={recurrence.yearDay}
          oninput={(event) => (recurrence.yearDay = event.currentTarget.value)}
        />
      </div>
    {/if}
    <Select
      label={m.calendar_field_ends()}
      options={endsOptions}
      value={recurrence.ends}
      onchange={(value) => (recurrence.ends = value as RecurrenceForm["ends"])}
    />
    {#if recurrence.ends === "count"}
      <Field
        label={m.calendar_field_count()}
        type="number"
        min="1"
        max="1000"
        inputmode="numeric"
        value={recurrence.count}
        oninput={(event) => (recurrence.count = event.currentTarget.value)}
      />
    {:else if recurrence.ends === "until"}
      <Field label={m.calendar_field_until()} type="date" bind:value={recurrence.until} />
    {/if}
    {#if error || dayInvalid}<p class="error" role="alert">
        {error ?? m.calendar_error_recurrence()}
      </p>{/if}
  {/if}
{/if}

<style>
  .custom {
    display: grid;
    gap: 4px;
  }

  .label {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .custom p {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  code {
    overflow-wrap: anywhere;
    padding: 4px 8px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    font-family: var(--font-mono);
    font-size: var(--text-caption);
  }

  .every {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .every :global(.ui-field) {
    flex: 0 0 96px;
  }

  .unit {
    padding-block-end: 8px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .days {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
    margin-block-end: 4px;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .days label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-label);
  }

  .days input {
    margin: 0;
    accent-color: var(--color-accent);
  }

  .days input:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }
</style>
