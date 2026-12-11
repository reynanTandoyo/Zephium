<!--
  A date field that writes and reads dates in the person's chosen format
  (T-738) rather than the WebView's own locale, as `<input type="date">`
  would. The value is a day key (`YYYY-MM-DD`) or empty. Typing a whole date
  changes the value at once; anything else is settled when the field is left
  (a date that cannot be read goes back to the last good one). The button at
  its end opens a small month to pick from; the month floats over what is
  below, so nothing around the field moves (DEC-022).
-->
<script lang="ts">
  import Calendar03Icon from "@hugeicons/core-free-icons/Calendar03Icon";
  import ArrowLeft01Icon from "@hugeicons/core-free-icons/ArrowLeft01Icon";
  import ArrowRight01Icon from "@hugeicons/core-free-icons/ArrowRight01Icon";
  import * as m from "$shared/i18n/messages";
  import Icon from "../Icon/Icon.svelte";

  let {
    label,
    labelHidden = false,
    value = $bindable(""),
    onchange,
    format,
    parse,
    placeholder,
    firstDay = 1,
    locale,
    hint,
    error,
    disabled = false,
    required = false,
    class: className = "",
    inputRef = $bindable(),
    onkeydown,
  }: {
    label: string;
    labelHidden?: boolean;
    /** The day key, `YYYY-MM-DD`, or empty. */
    value?: string;
    /** Called with each new day key the person settles on. */
    onchange?: (value: string) => void;
    /** Writes a day key as the person reads it. */
    format: (key: string) => string;
    /** Reads typed text as a day key; `null` when it is not a day. */
    parse: (text: string) => string | null;
    /** What the empty field shows, such as `DD.MM.YYYY`. */
    placeholder: string;
    /** The first column of the month, counted from Sunday as 0. */
    firstDay?: number;
    /** The language of the month and weekday names. */
    locale?: string;
    hint?: string;
    error?: string;
    disabled?: boolean;
    required?: boolean;
    class?: string;
    inputRef?: HTMLInputElement;
    onkeydown?: (event: KeyboardEvent) => void;
  } = $props();

  const uid = $props.id();
  let text = $state("");
  let editing = $state(false);
  let open = $state(false);
  let shown = $state(new Date());

  // The text follows the value except while the person is typing.
  $effect(() => {
    const next = format(value);
    if (!editing) text = next;
  });

  const unreadable = $derived(text.trim() !== "" && parse(text) === null);

  /** A whole date: three groups of digits, the year written out. */
  const whole = (typed: string) => {
    const parts = typed
      .trim()
      .split(/[^0-9]+/u)
      .filter(Boolean);
    return parts.length === 3 && parts.some((part) => part.length === 4);
  };

  function settle(next: string) {
    if (next === value) return;
    value = next;
    onchange?.(next);
  }

  function typed(event: Event & { currentTarget: HTMLInputElement }) {
    editing = true;
    text = event.currentTarget.value;
    const key = parse(text);
    if (key && whole(text)) settle(key);
  }

  function leave() {
    editing = false;
    const trimmed = text.trim();
    if (trimmed === "" && !required) settle("");
    else {
      const key = parse(trimmed);
      if (key) settle(key);
    }
    text = format(value);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.isComposing) leave();
    onkeydown?.(event);
  }

  const dayKeyOf = (day: Date) =>
    `${String(day.getFullYear()).padStart(4, "0")}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;

  function dateOf(key: string): Date | null {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/u.exec(key);
    return match ? new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3])) : null;
  }

  function toggle() {
    if (open) {
      open = false;
      return;
    }
    const at = dateOf(value) ?? new Date();
    shown = new Date(at.getFullYear(), at.getMonth(), 1);
    open = true;
  }

  const step = (months: number) =>
    (shown = new Date(shown.getFullYear(), shown.getMonth() + months, 1));

  /** Six weeks from the week that holds the first of the shown month. */
  const grid = $derived.by(() => {
    const first = new Date(shown.getFullYear(), shown.getMonth(), 1);
    const back = (first.getDay() - (firstDay % 7) + 7) % 7;
    return Array.from(
      { length: 42 },
      (_, index) => new Date(first.getFullYear(), first.getMonth(), 1 - back + index),
    );
  });
  const monthName = $derived(
    new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(shown),
  );
  const weekday = $derived(new Intl.DateTimeFormat(locale, { weekday: "short" }));
  const dayName = $derived(new Intl.DateTimeFormat(locale, { dateStyle: "full" }));
  const todayKey = dayKeyOf(new Date());

  function pick(day: Date) {
    editing = false;
    settle(dayKeyOf(day));
    text = format(value);
    open = false;
    inputRef?.focus();
  }

  /** Focus that leaves the field and its month closes the month. */
  function closeOutside(box: HTMLElement) {
    const focusout = (event: FocusEvent) => {
      const next = event.relatedTarget as Node | null;
      if (!next || !box.contains(next)) open = false;
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !open) return;
      event.preventDefault();
      event.stopPropagation();
      open = false;
      inputRef?.focus();
    };
    box.addEventListener("focusout", focusout);
    box.addEventListener("keydown", escape);
    return {
      destroy: () => {
        box.removeEventListener("focusout", focusout);
        box.removeEventListener("keydown", escape);
      },
    };
  }
</script>

<div class={["ui-field", "date-field", className]} use:closeOutside>
  <label for={uid} class:sr-only={labelHidden}>{label}</label>
  <div class="wrap">
    <input
      bind:this={inputRef}
      id={uid}
      class="ui-input"
      type="text"
      inputmode="numeric"
      autocomplete="off"
      spellcheck="false"
      value={text}
      {placeholder}
      {disabled}
      {required}
      aria-invalid={error || unreadable ? true : undefined}
      aria-describedby={error || hint ? `${uid}-help` : undefined}
      oninput={typed}
      onblur={leave}
      onkeydown={keydown}
    />
    <button
      type="button"
      class="pick"
      aria-label={m.field_pick_date()}
      aria-haspopup="dialog"
      aria-expanded={open}
      {disabled}
      onclick={toggle}
    >
      <Icon icon={Calendar03Icon} size={15} />
    </button>
  </div>
  {#if open}
    <div class="month" role="dialog" aria-label={m.field_pick_date()}>
      <header>
        <span class="title">{monthName}</span>
        <button
          type="button"
          class="nav"
          aria-label={m.field_previous_month()}
          onclick={() => step(-1)}
        >
          <Icon icon={ArrowLeft01Icon} size={14} />
        </button>
        <button type="button" class="nav" aria-label={m.field_next_month()} onclick={() => step(1)}>
          <Icon icon={ArrowRight01Icon} size={14} />
        </button>
      </header>
      <div class="days">
        {#each grid.slice(0, 7) as day (day.getDay())}
          <span class="weekday" aria-hidden="true">{weekday.format(day).slice(0, 2)}</span>
        {/each}
        {#each grid as day (dayKeyOf(day))}
          <button
            type="button"
            class="day"
            aria-label={dayName.format(day)}
            aria-pressed={dayKeyOf(day) === value}
            aria-current={dayKeyOf(day) === todayKey ? "date" : undefined}
            data-outside={day.getMonth() !== shown.getMonth() || undefined}
            onclick={() => pick(day)}
          >
            {day.getDate()}
          </button>
        {/each}
      </div>
    </div>
  {/if}
  {#if error || hint}<p id={`${uid}-help`} class="ui-help" data-error={!!error}>
      {error || hint}
    </p>{/if}
</div>

<style>
  .date-field {
    position: relative;
    display: grid;
    gap: 6px;
    min-width: 0;
  }

  label {
    font-size: var(--text-label);
    font-weight: 500;
    color: var(--color-muted);
  }

  .wrap {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .ui-input {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    min-height: var(--field-height);
    padding: 0 36px 0 var(--control-inset);
    border: 0;
    border-radius: var(--radius-field);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    line-height: normal;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      box-shadow var(--motion-instant) var(--ease-smooth);
  }

  .ui-input::placeholder {
    color: var(--color-faint);
  }

  .ui-input:focus {
    outline: none;
    background: var(--color-field-hover);
    box-shadow: var(--shadow-field-focus);
  }

  .ui-input:disabled {
    opacity: 0.5;
  }

  .ui-input:hover:not(:disabled, :focus) {
    background: var(--color-field-hover);
  }

  .ui-input[aria-invalid="true"] {
    box-shadow: inset 0 0 0 1px var(--color-danger);
  }

  .pick,
  .nav,
  .day {
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    cursor: pointer;
    transition:
      color var(--motion-instant) var(--ease-smooth),
      background-color var(--motion-instant) var(--ease-smooth);
  }

  .pick {
    position: absolute;
    inset-inline-end: 4px;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-control);
  }

  .pick:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .nav {
    width: 24px;
    height: 24px;
    border-radius: var(--radius-control);
  }

  .day {
    height: 28px;
    border-radius: var(--radius-control);
    color: var(--color-text);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
  }

  .pick:focus-visible,
  .nav:focus-visible,
  .day:focus-visible {
    outline: none;
    box-shadow: var(--shadow-focus);
  }

  .pick:hover:not(:disabled),
  .nav:hover,
  .day:hover {
    color: var(--color-text);
    background: var(--color-hover);
  }

  .month {
    position: absolute;
    z-index: 40;
    inset-block-start: calc(100% + 4px);
    inset-inline-start: 0;
    box-sizing: border-box;
    width: 236px;
    padding: 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  header {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-block-end: 4px;
  }

  .title {
    flex: 1;
    font-size: var(--text-label);
    font-weight: 600;
    color: var(--color-text);
  }

  .days {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 2px;
  }

  .weekday {
    font-size: var(--text-caption, 11px);
    text-align: center;
    color: var(--color-faint);
  }

  .day[data-outside] {
    color: var(--color-faint);
  }

  .day[aria-current="date"] {
    font-weight: 600;
    color: var(--color-accent);
  }

  .day[aria-pressed="true"] {
    background: var(--color-accent);
    color: var(--color-on-accent, white);
  }

  .ui-help {
    margin: 0;
    font-size: var(--text-label);
    line-height: 1.6;
    color: var(--color-muted);
  }

  .ui-help[data-error="true"] {
    color: var(--color-danger);
  }

  @media (prefers-reduced-motion: reduce) {
    .ui-input,
    .pick,
    .nav,
    .day {
      transition: none;
    }
  }

  @media (forced-colors: active) {
    .ui-input {
      border: 1px solid ButtonText;
      box-shadow: none;
    }

    .ui-input[aria-invalid="true"] {
      outline: 2px dashed ButtonText;
    }

    .day[aria-pressed="true"] {
      outline: 2px solid Highlight;
    }
  }
</style>
