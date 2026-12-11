<!--
  A time field that writes and reads times in the person's chosen 12- or
  24-hour format (T-738) rather than the WebView's own locale, as
  `<input type="time">` would. The value is `HH:MM` (24-hour) or empty.
  Typing a time changes the value at once; the arrow keys move it by 15
  minutes; the button at its end lists the half hours to pick from. The list
  floats over what is below, so nothing around the field moves (DEC-022).
-->
<script lang="ts">
  import { tick } from "svelte";
  import Clock01Icon from "@hugeicons/core-free-icons/Clock01Icon";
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
    hint,
    error,
    disabled = false,
    required = false,
    class: className = "",
  }: {
    label: string;
    labelHidden?: boolean;
    /** `HH:MM`, 24-hour, or empty. */
    value?: string;
    /** Called with each new time the person settles on. */
    onchange?: (value: string) => void;
    /** Writes an `HH:MM` value as the person reads it. */
    format: (value: string) => string;
    /** Reads typed text as `HH:MM`; `null` when it is not a time. */
    parse: (text: string) => string | null;
    /** What the empty field shows, such as `HH:MM`. */
    placeholder: string;
    hint?: string;
    error?: string;
    disabled?: boolean;
    required?: boolean;
    class?: string;
  } = $props();

  const uid = $props.id();
  let text = $state("");
  let editing = $state(false);
  let open = $state(false);
  let input = $state<HTMLInputElement | undefined>();
  let list = $state<HTMLElement | undefined>();

  $effect(() => {
    const next = format(value);
    if (!editing) text = next;
  });

  const unreadable = $derived(text.trim() !== "" && parse(text) === null);
  const pad = (n: number) => String(n).padStart(2, "0");
  const slots = Array.from(
    { length: 48 },
    (_, step) => `${pad(Math.floor(step / 2))}:${step % 2 ? "30" : "00"}`,
  );

  function settle(next: string) {
    if (next === value) return;
    value = next;
    onchange?.(next);
  }

  function typed(event: Event & { currentTarget: HTMLInputElement }) {
    editing = true;
    text = event.currentTarget.value;
    const parsed = parse(text);
    // `9` alone could still become `9:30`; a time with minutes is whole.
    if (parsed && /\d{2}\D*$|[ap]\.?m?\.?$/iu.test(text.trim()) && text.trim().length > 2)
      settle(parsed);
  }

  function leave() {
    editing = false;
    const trimmed = text.trim();
    if (trimmed === "" && !required) settle("");
    else {
      const parsed = parse(trimmed);
      if (parsed) settle(parsed);
    }
    text = format(value);
  }

  function minutesOf(time: string): number | null {
    const match = /^(\d{2}):(\d{2})$/u.exec(time);
    return match ? Number(match[1]) * 60 + Number(match[2]) : null;
  }

  function keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Enter") {
      leave();
      return;
    }
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    const now = minutesOf(parse(text) ?? value) ?? 9 * 60;
    const moved = (now + (event.key === "ArrowUp" ? 15 : -15) + 24 * 60) % (24 * 60);
    editing = false;
    settle(`${pad(Math.floor(moved / 60))}:${pad(moved % 60)}`);
    text = format(value);
  }

  async function toggle() {
    open = !open;
    if (!open) return;
    await tick();
    // The half hour at or before the value is in view.
    const at = minutesOf(value);
    const index = at === null ? 18 : Math.floor(at / 30);
    list?.children[index]?.scrollIntoView({ block: "center" });
  }

  function pick(slot: string) {
    editing = false;
    settle(slot);
    text = format(value);
    open = false;
    input?.focus();
  }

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
      input?.focus();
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

<div class={["ui-field", "time-field", className]} use:closeOutside>
  <label for={uid} class:sr-only={labelHidden}>{label}</label>
  <div class="wrap">
    <input
      bind:this={input}
      id={uid}
      class="ui-input"
      type="text"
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
      aria-label={m.field_pick_time()}
      aria-haspopup="listbox"
      aria-expanded={open}
      {disabled}
      onclick={toggle}
    >
      <Icon icon={Clock01Icon} size={15} />
    </button>
  </div>
  {#if open}
    <div class="list" role="listbox" aria-label={m.field_pick_time()} bind:this={list}>
      {#each slots as slot (slot)}
        <button
          type="button"
          class="slot"
          role="option"
          aria-selected={slot === value}
          onclick={() => pick(slot)}>{format(slot)}</button
        >
      {/each}
    </div>
  {/if}
  {#if error || hint}<p id={`${uid}-help`} class="ui-help" data-error={!!error}>
      {error || hint}
    </p>{/if}
</div>

<style>
  .time-field {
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
  .slot {
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    cursor: pointer;
    transition:
      color var(--motion-instant) var(--ease-smooth),
      background-color var(--motion-instant) var(--ease-smooth);
  }

  .pick {
    position: absolute;
    inset-inline-end: 4px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-control);
    color: var(--color-muted);
  }

  .pick:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .slot {
    height: 28px;
    padding-inline: 8px;
    border-radius: var(--radius-control);
    color: var(--color-text);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    text-align: start;
  }

  .pick:focus-visible,
  .slot:focus-visible {
    outline: none;
    box-shadow: var(--shadow-focus);
  }

  .pick:hover:not(:disabled),
  .slot:hover {
    color: var(--color-text);
    background: var(--color-hover);
  }

  .list {
    position: absolute;
    z-index: 40;
    inset-block-start: calc(100% + 4px);
    inset-inline-start: 0;
    box-sizing: border-box;
    display: grid;
    width: 100%;
    min-width: 120px;
    max-height: 224px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  .slot[aria-selected="true"] {
    font-weight: 600;
    color: var(--color-accent);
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
    .slot {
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

    .slot[aria-selected="true"] {
      outline: 2px solid Highlight;
    }
  }
</style>
