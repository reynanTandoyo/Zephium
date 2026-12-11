<!--
  Go to a date (T-720): a toolbar button whose small card takes a date and
  moves the view there. The card floats under the button, so the toolbar
  keeps its size (DEC-022). Escape or a click elsewhere closes it.
-->
<script lang="ts">
  import { tick } from "svelte";
  import Calendar03Icon from "@hugeicons/core-free-icons/Calendar03Icon";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import DateField from "$shared/ui/DateField";
  import IconButton from "$shared/ui/IconButton";
  import { dayKey, parseDayKey } from "$domain/calendar";
  import { dateFieldProps } from "$domain/time";

  let {
    anchor,
    ongo,
    open = $bindable(false),
  }: {
    anchor: Date;
    ongo: (day: Date) => void;
    open?: boolean;
  } = $props();

  let value = $state("");
  let field = $state<HTMLInputElement | undefined>();

  $effect(() => {
    if (!open) return;
    value = dayKey(anchor);
    void tick().then(() => field?.focus());
  });

  function go(event?: Event) {
    event?.preventDefault();
    const day = parseDayKey(value);
    if (!day) return;
    open = false;
    ongo(day);
  }

  /** Focus that leaves the button and its card closes the card. */
  function closeOutside(box: HTMLElement) {
    const focusout = (event: FocusEvent) => {
      const next = event.relatedTarget as Node | null;
      if (next && !box.contains(next)) open = false;
    };
    box.addEventListener("focusout", focusout);
    return { destroy: () => box.removeEventListener("focusout", focusout) };
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    open = false;
  }
</script>

<span class="go-to" use:closeOutside>
  <IconButton
    icon={Calendar03Icon}
    label={m.calendar_go_to_date()}
    active={open}
    onclick={() => (open = !open)}
  />
  {#if open}
    <div class="card" role="dialog" aria-label={m.calendar_go_to_date()}>
      <form class="row" onsubmit={go}>
        <DateField
          label={m.calendar_go_to_date_label()}
          labelHidden
          {...dateFieldProps()}
          bind:inputRef={field}
          bind:value
          required
          onkeydown={keydown}
        />
        <Button size="compact" variant="primary" type="submit" disabled={!parseDayKey(value)}>
          {m.calendar_go_to_date_go()}
        </Button>
      </form>
    </div>
  {/if}
</span>

<style>
  .go-to {
    position: relative;
    display: inline-flex;
  }

  .row {
    display: flex;
    align-items: end;
    gap: 8px;
  }

  .card {
    position: absolute;
    z-index: 30;
    inset-block-start: calc(100% + 4px);
    inset-inline-start: 0;
    box-sizing: border-box;
    padding: 10px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  .row :global(.date-field) {
    inline-size: 148px;
  }
</style>
