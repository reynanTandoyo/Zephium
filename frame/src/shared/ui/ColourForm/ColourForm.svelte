<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import ColorWell from "$shared/ui/ColorWell";
  import Field from "$shared/ui/Field";

  type Refusal = "invalid" | "duplicate" | "full" | "failed";

  let {
    hex: initialHex = "#3b6fd4",
    name: initialName = "",
    nameOnly = false,
    submitLabel,
    onsubmit,
    oncancel,
  }: {
    hex?: string;
    name?: string;
    /** Rename: the colour itself stays as it is. */
    nameOnly?: boolean;
    submitLabel: string;
    /** Saves; a refusal comes back as a code the form says in words. */
    onsubmit: (hex: string, name: string) => Promise<Refusal | null>;
    oncancel: () => void;
  } = $props();

  // The form edits its own copy; the props only seed it.
  // svelte-ignore state_referenced_locally
  let hex = $state(initialHex);
  // svelte-ignore state_referenced_locally
  let name = $state(initialName);
  let pending = $state(false);
  let refusal = $state<Refusal | null>(null);
  let root = $state<HTMLFormElement>();

  const refusalText = {
    invalid: m.colours_error_invalid,
    duplicate: m.colours_error_duplicate,
    full: m.colours_error_full,
    failed: m.colours_error_failed,
  } as const;

  onMount(() =>
    root?.querySelector<HTMLInputElement>('input[type="text"][maxlength="40"]')?.focus(),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (pending) return;
    pending = true;
    refusal = null;
    try {
      refusal = await onsubmit(hex, name.trim());
    } catch {
      refusal = "failed";
    } finally {
      pending = false;
    }
  }
</script>

<form bind:this={root} class="colour-form" onsubmit={submit}>
  {#if !nameOnly}
    <ColorWell
      label={m.colours_form_colour()}
      hexLabel={m.colours_form_colour_hex()}
      invalidLabel={m.colours_form_colour_invalid()}
      value={hex}
      onchange={(next) => (hex = next)}
    />
  {/if}
  <Field label={m.colours_form_name()} bind:value={name} maxlength={40} />
  {#if refusal}<p class="refusal" role="alert">{refusalText[refusal]()}</p>{/if}
  <div class="actions">
    <Button type="submit" variant="primary" {pending}>{submitLabel}</Button>
    <Button variant="ghost" onclick={oncancel}>{m.colours_form_cancel()}</Button>
  </div>
</form>

<style>
  .colour-form {
    display: grid;
    gap: 8px;
    justify-items: start;
    min-inline-size: 0;
  }

  .colour-form > :global(.ui-field) {
    inline-size: 100%;
  }

  .refusal {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
