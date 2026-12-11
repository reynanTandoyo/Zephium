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
  import IconButton from "$shared/ui/IconButton";
  import { dayKey, parseDayKey } from "$domain/calendar";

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
  const uid = $props.id();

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
        <label for={`${uid}-day`}>{m.calendar_go_to_date_label()}</label>
        <input
          bind:this={field}
          bind:value
          id={`${uid}-day`}
          class="ui-input"
          type="date"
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

  label {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
