<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { getLocale } from "$shared/i18n/runtime";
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

  // The numbers are Rust's; the frame only formats them and takes the percent.
  const context = $derived(session.context);
  const known = $derived(context.limit_tokens > 0);
  const percent = $derived(
    known ? Math.min(100, Math.round((context.used_tokens / context.limit_tokens) * 100)) : 0,
  );
  const format = $derived(new Intl.NumberFormat(getLocale(), { notation: "standard" }));
  const used = $derived(format.format(context.used_tokens));
  const limit = $derived(format.format(context.limit_tokens));
  const numbers = $derived(
    !known
      ? ""
      : context.estimate
        ? m.ask2_context_estimate({ used, limit, percent: String(percent) })
        : m.ask2_context_used({ used, limit, percent: String(percent) }),
  );
  /**
   * One line, always in the same slot: what is happening, a quiet note about a
   * checkpoint, or the numbers. A checkpoint keeps the numbers in the tooltip.
   */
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

<div class="meter">
  <div class="body">
    <span
      class="gauge"
      role="progressbar"
      aria-label={m.ask2_context_label()}
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={percent}
      aria-valuetext={line || undefined}
    >
      <span class="fill" style:inline-size="{percent}%"></span>
    </span>
    <span class="line" title={numbers || undefined}>{line}</span>
  </div>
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
</div>

<style>
  /* Fixed height and a stable slot: the words change, the box does not. */
  .meter {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: 1 1 0;
    min-inline-size: 0;
    block-size: 28px;
  }

  .body {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    min-inline-size: 0;
  }

  .line {
    display: block;
    block-size: 14px;
    overflow: hidden;
    color: var(--color-faint);
    font-size: var(--text-label);
    line-height: 14px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .gauge {
    display: block;
    block-size: 3px;
    border-radius: 2px;
    background: var(--color-fill);
    overflow: hidden;
  }

  .fill {
    display: block;
    block-size: 100%;
    border-radius: inherit;
    background: var(--color-muted);
    transition: inline-size var(--motion-base) var(--ease-out);
  }

  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .fill {
    transition: none;
  }
</style>
