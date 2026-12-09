<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";
  import * as m from "$shared/i18n/messages";

  let {
    label,
    labelHidden = false,
    hint,
    error,
    value = $bindable(""),
    size = "regular",
    type = "text",
    class: className = "",
    ...rest
  }: Omit<HTMLInputAttributes, "value" | "size"> & {
    label: string;
    labelHidden?: boolean;
    hint?: string;
    error?: string;
    value?: string;
    /** Large stands beside a large button, as in a sign-in form. */
    size?: "regular" | "large";
  } = $props();
  const uid = $props.id();
  let revealed = $state(false);
  const isPassword = $derived(type === "password");
  const inputType = $derived(isPassword && revealed ? "text" : type);
</script>

<div class={["ui-field", className]}>
  <label for={uid} class:sr-only={labelHidden}>{label}</label>
  <div class="ui-input-wrap" data-has-toggle={isPassword ? "true" : undefined}>
    <input
      {...rest}
      type={inputType}
      id={uid}
      bind:value
      aria-invalid={error ? true : undefined}
      aria-describedby={error || hint ? `${uid}-help` : undefined}
      class="ui-input"
      data-size={size === "large" ? "large" : undefined}
    />
    {#if isPassword}
      <button
        type="button"
        class="ui-password-toggle"
        aria-label={revealed ? m.field_hide_password() : m.field_show_password()}
        aria-pressed={revealed}
        disabled={rest.disabled}
        onclick={() => (revealed = !revealed)}
      >
        {#if revealed}
          <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none">
            <path
              d="M2.2 2.2 13.8 13.8M6.5 6.6a2 2 0 0 0 2.9 2.9M4.2 4.3C2.8 5.2 1.8 6.6 1.5 8c.9 2.7 3.5 4.5 6.5 4.5 1.3 0 2.5-.3 3.5-.9M6.3 3.7c.5-.1 1.1-.2 1.7-.2 3 0 5.6 1.8 6.5 4.5-.3 1-.9 1.9-1.7 2.6"
              stroke="currentColor"
              stroke-width="1.35"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        {:else}
          <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none">
            <path
              d="M1.5 8C2.4 5.3 5 3.5 8 3.5s5.6 1.8 6.5 4.5C13.6 10.7 11 12.5 8 12.5S2.4 10.7 1.5 8Z"
              stroke="currentColor"
              stroke-width="1.35"
              stroke-linejoin="round"
            />
            <circle cx="8" cy="8" r="2" stroke="currentColor" stroke-width="1.35" />
          </svg>
        {/if}
      </button>
    {/if}
  </div>
  {#if error || hint}<p id={`${uid}-help`} class="ui-help" data-error={!!error}>
      {error || hint}
    </p>{/if}
</div>

<style>
  /* A field is fill at rest and fill plus a ring while editing: the ring is
     what says the caret is in here, so it cannot also be the thing that says
     the field exists. */
  .ui-field {
    display: grid;
    gap: 6px;
    min-width: 0;
  }

  label {
    font-size: var(--text-label);
    font-weight: 500;
    color: var(--color-muted);
  }

  .ui-input-wrap {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .ui-password-toggle {
    position: absolute;
    inset-inline-end: 4px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    cursor: pointer;
    transition:
      color var(--motion-instant) var(--ease-smooth),
      background-color var(--motion-instant) var(--ease-smooth);
  }

  .ui-password-toggle:focus-visible {
    outline: none;
    box-shadow: var(--shadow-focus);
  }

  .ui-password-toggle:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .ui-password-toggle:hover:not(:disabled) {
    color: var(--color-text);
    background: var(--color-hover);
  }

  .ui-input {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    min-height: var(--field-height);
    padding: 0 var(--control-inset);
    border: 0;
    border-radius: var(--radius-field);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    line-height: 16px;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      box-shadow var(--motion-instant) var(--ease-smooth);
  }

  .ui-input[data-size="large"] {
    min-height: var(--control-large);
    padding: 0 16px;
    border-radius: var(--radius-control-large);
    font-size: var(--text-body);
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

  .ui-input-wrap[data-has-toggle="true"] .ui-input {
    padding-inline-end: 36px;
  }

  .ui-help {
    display: block;
    margin: 0;
    font-size: var(--text-label);
    line-height: 1.6;
    color: var(--color-muted);
  }

  .ui-help[data-error="true"] {
    color: var(--color-danger);
  }

  @media (forced-colors: active) {
    .ui-input {
      border: 1px solid ButtonText;
      box-shadow: none;
    }

    .ui-input[aria-invalid="true"] {
      outline: 2px dashed ButtonText;
    }
  }
</style>
