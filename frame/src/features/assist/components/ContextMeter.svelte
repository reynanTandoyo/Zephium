<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { isComposing } from "$shared/lib/keyboard";
  import { formatCompactTokens } from "$shared/lib/tokens";
  import IconButton from "$shared/ui/IconButton";
  import ArrowShrink02Icon from "@hugeicons/core-free-icons/ArrowShrink02Icon";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { faultView } from "../lib/faults";

  let {
    session,
    onfault,
  }: {
    session: AssistSession;
    /** What a compaction that did not happen says, or null to clear it. */
    onfault?: (message: string | null) => void;
  } = $props();

  const popoverId = $props.id();
  const RADIUS = 7;
  const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

  // The numbers are Rust's; the frame only formats them and takes the percent.
  const context = $derived(session.context);
  const known = $derived(context.limit_tokens > 0);
  const percent = $derived(
    known ? Math.min(100, Math.round((context.used_tokens / context.limit_tokens) * 100)) : 0,
  );
  const dashOffset = $derived(CIRCUMFERENCE * (1 - percent / 100));
  const used = $derived(formatCompactTokens(context.used_tokens));
  const limit = $derived(formatCompactTokens(context.limit_tokens));
  const free = $derived(
    known ? formatCompactTokens(Math.max(0, context.limit_tokens - context.used_tokens)) : "—",
  );
  const numbers = $derived(
    !known
      ? ""
      : context.estimate
        ? m.ask2_context_estimate({ used, limit, percent: String(percent) })
        : m.ask2_context_used({ used, limit, percent: String(percent) }),
  );
  const line = $derived(
    context.compacting
      ? m.ask2_compacting()
      : context.checkpoint
        ? m.ask2_compacted_note()
        : numbers,
  );
  const blocked = $derived(
    session.busy || context.compacting || session.conversation.messages.length === 0,
  );

  let open = $state(false);
  let root = $state<HTMLElement>();

  /*
   * The limit Rust sends is the compaction point: the setting, at most 85% of
   * the model's window. The popup names it and the model's whole window apart,
   * so the point is not read as the model's limit (T-774). The window comes
   * from the model list; 0 when unknown, and then only the point is shown.
   */
  const modelId = $derived(session.status?.model?.id ?? null);
  let modelWindow = $state(0);
  $effect(() => {
    const id = modelId;
    // Asked again as the popup opens and closes, so a corrected window shows.
    void open;
    let current = true;
    void session.modelWindow(id).then((tokens) => {
      if (current) modelWindow = tokens;
    });
    return () => {
      current = false;
    };
  });
  const size = $derived(formatCompactTokens(modelWindow));
  const headline = $derived(
    !known
      ? "—"
      : context.estimate
        ? m.ask2_context_pop_used_about({ used })
        : m.ask2_context_pop_used({ used }),
  );

  $effect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (root && event.target instanceof Node && !root.contains(event.target)) {
        open = false;
      }
    };
    // Escape closes the popup and goes no further: the panel's own Escape
    // (AssistPanel) closes the panel only on a second press (T-783).
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || isComposing(event)) return;
      event.preventDefault();
      event.stopPropagation();
      open = false;
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  });

  async function compact() {
    if (blocked) return;
    onfault?.(null);
    const answer = await session.compact();
    if (!answer.ok)
      onfault?.(
        answer.fault?.reason === "invalid"
          ? m.ask2_compact_nothing()
          : answer.fault
            ? faultView(answer.fault).message
            : m.ask2_compact_failed(),
      );
  }
</script>

<div class="meter" bind:this={root}>
  <button
    type="button"
    class="ring-btn"
    aria-label={m.ask2_context_label()}
    aria-expanded={open}
    aria-controls={open ? popoverId : undefined}
    title={line || m.ask2_context_label()}
    onclick={() => (open = !open)}
  >
    <span
      class="gauge"
      role="progressbar"
      aria-label={m.ask2_context_label()}
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={percent}
      aria-valuetext={line || undefined}
    >
      <svg class="dial" viewBox="0 0 20 20" aria-hidden="true">
        <circle class="track" cx="10" cy="10" r={RADIUS} />
        <circle
          class="progress"
          cx="10"
          cy="10"
          r={RADIUS}
          stroke-dasharray={CIRCUMFERENCE}
          stroke-dashoffset={dashOffset}
          transform="rotate(-90 10 10)"
        />
      </svg>
    </span>
  </button>

  <span title={m.ask2_compact_hint()}>
    <IconButton
      icon={ArrowShrink02Icon}
      label={m.ask2_compact()}
      size={14}
      buttonSize={26}
      disabled={blocked}
      onclick={() => void compact()}
    />
  </span>

  {#if open}
    <div id={popoverId} class="popover" role="dialog" aria-label={m.ask2_context_label()}>
      <div class="pop-head">{m.ask2_context_label()}</div>
      <div class="pop-summary">
        <span class="pop-pct">{percent}%</span>
        <span class="pop-of">{headline}</span>
      </div>
      <div class="bar-track" aria-hidden="true">
        <div class="bar-fill" style:inline-size="{percent}%"></div>
      </div>
      {#if known}
        <div class="pop-rows">
          <div class="pop-row">
            <span class="pop-dot used" aria-hidden="true"></span>
            <span class="pop-key">{context.estimate ? "~" : ""}{m.ask2_context_row_used()}</span>
            <span class="pop-val">{used}</span>
          </div>
          <div class="pop-row">
            <span class="pop-dot free" aria-hidden="true"></span>
            <span class="pop-key">{m.ask2_context_row_free()}</span>
            <span class="pop-val">{free}</span>
          </div>
        </div>
      {/if}
      {#if known || modelWindow > 0}
        <div class="pop-limits">
          {#if known}
            <p class="pop-limit" data-limit="compaction">{m.ask2_context_compacts_at({ limit })}</p>
          {/if}
          {#if modelWindow > 0}
            <p class="pop-limit" data-limit="window">{m.ask2_context_model_window({ size })}</p>
          {/if}
        </div>
      {/if}
      {#if context.compacting || context.checkpoint}
        <p class="pop-note">{context.compacting ? m.ask2_compacting() : m.ask2_compacted_note()}</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* A fixed slot: the ring and Compact never shrink, however long the model,
     effort and mode words beside them are (T-758). The bar's free space sits
     before it, so it stays beside the model chip. */
  .meter {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    margin-inline-start: auto;
    block-size: 28px;
  }

  .meter > * {
    flex: none;
  }

  /* The control is the circle: its corner, hover fill and focus ring all follow
     the 999px radius, and nothing at rest, on hover, open or after a click draws
     an outline or a shadow around it. */
  .ring-btn {
    display: inline-grid;
    place-items: center;
    inline-size: 26px;
    block-size: 26px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    appearance: none;
    outline: none;
    box-shadow: none;
    background: transparent;
    color: var(--color-muted);
    cursor: pointer;
  }

  .ring-btn:hover {
    background: var(--color-fill);
    color: var(--color-text);
  }

  /* Keyboard focus only (DEC-049). The ring is inset, so it takes no space
     and never reaches the Compact button beside it. */
  .ring-btn:focus-visible {
    outline: none;
    box-shadow: inset 0 0 0 2px var(--color-ring);
  }

  /* Forced colours drop box-shadow, so the focus ring is an outline there. An
     outline follows the circle's radius as well. */
  @media (forced-colors: active) {
    .ring-btn:focus-visible {
      outline: 2px solid Highlight;
      outline-offset: 1px;
    }
  }

  .gauge {
    display: inline-grid;
    place-items: center;
    inline-size: 18px;
    block-size: 18px;
  }

  /* Not `ring`: Tailwind's `ring` utility would draw a 1px box-shadow square
     around the svg (T-676). */
  .dial {
    inline-size: 18px;
    block-size: 18px;
  }

  .track,
  .progress {
    fill: none;
    stroke-width: 2.25;
  }

  .track {
    stroke: var(--color-fill);
  }

  .progress {
    stroke: currentcolor;
    stroke-linecap: round;
    transition: stroke-dashoffset var(--motion-base) var(--ease-out);
  }

  /* Placed against the composer (Composer.svelte), not the ring: above it and
     flush with its right edge, so the popover never leaves the panel however
     far left the ring sits in the bar (DEC-048). */
  .popover {
    position: absolute;
    inset-block-end: calc(100% + 6px);
    inset-inline-end: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 8px;
    inline-size: 220px;
    padding: 10px 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
    color: var(--color-text);
  }

  .pop-head {
    color: var(--color-faint);
    font-size: var(--text-label);
    line-height: 1.2;
  }

  .pop-summary {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-size: var(--text-body);
  }

  .pop-pct {
    font-weight: 600;
  }

  .pop-of {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .bar-track {
    block-size: 4px;
    border-radius: 2px;
    background: var(--color-fill);
    overflow: hidden;
  }

  .bar-fill {
    block-size: 100%;
    border-radius: inherit;
    background: var(--color-muted);
    transition: inline-size var(--motion-base) var(--ease-out);
  }

  .pop-rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-label);
  }

  .pop-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .pop-dot {
    inline-size: 6px;
    block-size: 6px;
    border-radius: 999px;
    flex: none;
  }

  .pop-dot.used {
    background: var(--color-muted);
  }

  .pop-dot.free {
    background: var(--color-fill);
  }

  .pop-key {
    color: var(--color-text);
  }

  .pop-val {
    margin-inline-start: auto;
    color: var(--color-muted);
  }

  .pop-limits {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pop-limit {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.3;
  }

  .pop-note {
    margin: 0;
    color: var(--color-faint);
    font-size: var(--text-label);
    line-height: 1.3;
  }

  @media (prefers-reduced-motion: reduce) {
    .progress,
    .bar-fill {
      transition: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .progress,
  :global(:root[data-reduce-motion="true"]) .bar-fill {
    transition: none;
  }
</style>
