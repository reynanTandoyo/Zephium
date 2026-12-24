<script lang="ts">
  import { onMount } from "svelte";
  import * as attention from "$session/attention.svelte";
  import * as m from "$shared/i18n/messages";
  import type { McpServerApprovalV1 } from "$shared/ipc/bindings";
  import { actionText } from "../lib/wording";

  /** The line that stays while an outside AI app waits for an answer. The card
   *  itself floats over the page and closes on any outside click, without an
   *  answer; this brings it back. It is drawn in the shell's zero-height
   *  notice layer, so it moves nothing (DEC-022). */
  let {
    approval,
    onreview,
    onpresence,
  }: {
    /** The first request waiting. */
    approval: McpServerApprovalV1;
    /** Opens the card again. */
    onreview: () => void;
    /** Told when the line is on screen and when it is gone. */
    onpresence?: (shown: boolean) => void;
  } = $props();

  let text = $derived(
    m.mcp_approval_notice({ app: approval.app_label, action: actionText(approval.label) }),
  );

  // A hidden column comes out while the question waits.
  $effect(() => attention.hold());

  onMount(() => {
    onpresence?.(true);
    return () => onpresence?.(false);
  });
</script>

<div class="approval-notice" data-mcp-approval-notice>
  <p role="status" title={text}>{text}</p>
  <button type="button" onclick={onreview}>{m.mcp_approval_review()}</button>
</div>

<style>
  .approval-notice {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 6px 6px 12px;
    border-radius: var(--radius-row);
    background: var(--color-card);
    box-shadow: var(--row-rim);
  }

  p {
    flex: 1;
    min-inline-size: 0;
    margin: 0;
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-caption);
    line-height: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button {
    flex: none;
    block-size: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-caption);
    font-weight: 500;
    cursor: default;
  }

  button:hover {
    background: var(--row-hover);
  }

  button:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }
</style>
