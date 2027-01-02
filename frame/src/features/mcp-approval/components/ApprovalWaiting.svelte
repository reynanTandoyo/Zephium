<script lang="ts">
  import Alert02Icon from "@hugeicons/core-free-icons/Alert02Icon";
  import * as m from "$shared/i18n/messages";
  import type { McpServerApprovalV1 } from "$shared/ipc/bindings";
  import Icon from "$shared/ui/Icon";
  import { actionText } from "../lib/wording";

  /** The sign that an outside AI app waits for an answer, where the sidebar has
   *  no tab list for the notice (Mail, Calendar, Settings, the icon rail). It
   *  opens the card again. */
  let {
    approval,
    count,
    onreview,
    compact = false,
  }: {
    /** The first request waiting. */
    approval: McpServerApprovalV1;
    /** How many wait. */
    count: number;
    /** Opens the card again. */
    onreview: () => void;
    compact?: boolean;
  } = $props();

  let text = $derived(
    m.mcp_approval_notice({ app: approval.app_label, action: actionText(approval.label) }),
  );
</script>

<!-- A slot with no height, above the sign of the connected apps (DEC-022). -->
<div class="approval-waiting-slot" data-compact={compact || undefined}>
  <button
    type="button"
    class="approval-waiting"
    title={text}
    aria-label={text}
    onclick={onreview}
    data-mcp-approval-waiting
  >
    <Icon icon={Alert02Icon} size={14} />
    <span>{count}</span>
  </button>
</div>

<style>
  .approval-waiting-slot {
    position: relative;
    z-index: 15;
    flex: none;
    height: 0;
  }

  .approval-waiting {
    position: absolute;
    inset-block-end: 22px;
    inset-inline-end: var(--sidebar-inset);
    display: flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    border: 1px solid var(--color-accent);
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
    color: var(--color-on-accent);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    cursor: default;
  }

  .approval-waiting:focus-visible {
    outline: 1.5px solid var(--color-text);
    outline-offset: 1px;
  }

  .approval-waiting-slot[data-compact] .approval-waiting {
    inset-inline: 0;
    margin-inline: auto;
    width: max-content;
  }
</style>
