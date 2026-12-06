<script lang="ts">
  import { onMount, tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";

  let {
    onconfirm,
    oncancel,
  }: {
    /** Called only after both steps and the ticked box. Nothing is stored here. */
    onconfirm: () => void;
    /** Called by Cancel and by Escape, at either step. */
    oncancel: () => void;
  } = $props();

  // Both steps sit in one grid cell, so the box is as tall as the taller of
  // them from the start and Continue changes only what is inside it.
  let step = $state<1 | 2>(1);
  let understood = $state(false);
  let cancelFirst: HTMLButtonElement | undefined = $state();
  let cancelSecond: HTMLButtonElement | undefined = $state();

  // The first focus is Cancel: the safe answer, never Continue or Turn on.
  onMount(() => cancelFirst?.focus());

  async function next() {
    step = 2;
    await tick();
    cancelSecond?.focus();
  }

  function confirm() {
    if (step === 2 && understood) onconfirm();
  }

  /** Escape cancels at either step; it does not also close the page around it. */
  function escape(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    oncancel();
  }
</script>

<section class="auto-send" aria-label={m.ask2_autosend_title()}>
  <div class="stage">
    <div class="step" class:active={step === 1} inert={step !== 1}>
      <h4>{m.ask2_autosend_title()}</h4>
      <p>{m.ask2_autosend_warn()}</p>
      <div class="actions">
        <Button
          variant="ghost"
          size="compact"
          bind:ref={cancelFirst}
          onclick={() => oncancel()}
          onkeydown={escape}>{m.ask2_autosend_cancel()}</Button
        >
        <Button variant="primary" size="compact" onclick={next} onkeydown={escape}
          >{m.ask2_autosend_continue()}</Button
        >
      </div>
    </div>
    <div class="step" class:active={step === 2} inert={step !== 2}>
      <h4>{m.ask2_autosend_step2()}</h4>
      <label class="understand">
        <input type="checkbox" bind:checked={understood} onkeydown={escape} />
        <span>{m.ask2_autosend_understand()}</span>
      </label>
      <div class="actions">
        <Button
          variant="ghost"
          size="compact"
          bind:ref={cancelSecond}
          onclick={() => oncancel()}
          onkeydown={escape}>{m.ask2_autosend_cancel()}</Button
        >
        <Button
          variant="primary"
          size="compact"
          disabled={!understood}
          onclick={confirm}
          onkeydown={escape}>{m.ask2_autosend_confirm()}</Button
        >
      </div>
    </div>
  </div>
</section>

<style>
  .auto-send {
    box-sizing: border-box;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--color-field);
    color: var(--color-label-primary);
  }

  .stage {
    display: grid;
  }

  /* Visibility switches at once (a visibility transition would keep the new
     step hidden for its first frame, so focus could not land on it); only the
     opacity of the content fades. */
  .step {
    grid-area: 1 / 1;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-inline-size: 0;
    visibility: hidden;
    opacity: 0;
    transition: opacity var(--motion-fast) var(--ease-out);
  }

  .step.active {
    visibility: visible;
    opacity: 1;
  }

  h4 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.35;
    overflow-wrap: anywhere;
    text-wrap: pretty;
  }

  p {
    margin: 0;
    color: var(--color-muted);
    font-size: 13px;
    line-height: 18px;
    overflow-wrap: anywhere;
    text-wrap: pretty;
  }

  .understand {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    min-inline-size: 0;
    font-size: 13px;
    line-height: 18px;
  }

  .understand span {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }

  .understand input {
    margin-block-start: 3px;
    accent-color: var(--color-accent);
  }

  .actions {
    display: flex;
    flex-wrap: nowrap;
    justify-content: flex-end;
    gap: 8px;
    min-inline-size: 0;
  }

  .actions :global(button) {
    min-inline-size: 0;
    max-inline-size: 50%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
