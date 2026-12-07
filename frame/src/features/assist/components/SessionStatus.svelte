<script lang="ts">
  import type { AssistSessionFaultReasonV1, AssistSessionStateV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import type { AssistSession } from "../lib/assist-session.svelte";

  let { session }: { session: AssistSession } = $props();

  const current = $derived(session.sessionState);
  const active = $derived(
    session.busy ||
      current.state === "working" ||
      current.state === "connecting" ||
      current.state === "waiting",
  );

  function reasonLabel(reason: AssistSessionFaultReasonV1): string {
    switch (reason) {
      case "not_installed":
        return m.ask2_session_reason_not_installed();
      case "sign_in_needed":
        return m.ask2_session_reason_sign_in_needed();
      case "rate_limited":
        return m.ask2_session_reason_rate_limited();
      case "timed_out":
        return m.ask2_session_reason_timed_out();
      case "process_exited":
        return m.ask2_session_reason_process_exited();
      case "protocol_error":
        return m.ask2_session_reason_protocol_error();
      case "cancelled":
        return m.ask2_session_reason_cancelled();
    }
  }

  function stateLabel(state: AssistSessionStateV1): string {
    switch (state.state) {
      case "connecting":
        return m.ask2_session_connecting();
      case "ready":
        return m.ask2_session_ready();
      case "working":
        return m.ask2_session_working();
      case "waiting":
        return m.ask2_session_waiting();
      case "failed":
        return m.ask2_session_failed({ reason: reasonLabel(state.reason) });
      case "stopped":
        return m.ask2_session_stopped();
    }
  }
</script>

<div
  class="session-status"
  data-session-status
  data-state={current.state}
  role="status"
  aria-live="polite"
>
  <span class="state-dot" aria-hidden="true"></span>
  <span class="state-text">{stateLabel(current)}</span>
  <span class="state-actions">
    {#if current.state === "failed"}
      <button
        type="button"
        class="status-action"
        data-session-retry
        onclick={() => void session.retrySession()}
      >
        {m.ask2_session_retry()}
      </button>
    {:else if active}
      <button
        type="button"
        class="status-action status-stop"
        data-session-global-stop
        onclick={() => void session.globalStop()}
      >
        {m.ask2_session_global_stop()}
      </button>
    {/if}
  </span>
</div>

<style>
  .session-status {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    block-size: 28px;
    min-block-size: 28px;
    padding-inline: 12px;
    overflow: hidden;
    font-size: var(--text-caption);
    line-height: 1;
    color: var(--color-ink-2);
    border-block-end: 1px solid var(--color-hairline);
  }

  .state-dot {
    flex: none;
    inline-size: 6px;
    block-size: 6px;
    border-radius: 999px;
    background: var(--color-ink-3);
  }

  .session-status[data-state="ready"] .state-dot {
    background: var(--color-accent);
  }

  .session-status[data-state="working"] .state-dot,
  .session-status[data-state="connecting"] .state-dot {
    background: var(--color-accent);
  }

  .session-status[data-state="waiting"] .state-dot {
    background: var(--color-warning);
  }

  .session-status[data-state="failed"] .state-dot {
    background: var(--color-danger);
  }

  .state-text {
    flex: 1 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state-actions {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    min-inline-size: 0;
    block-size: 20px;
  }

  .status-action {
    display: inline-flex;
    align-items: center;
    block-size: 20px;
    padding-inline: 8px;
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-inset);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-caption);
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
  }

  .status-stop {
    color: var(--color-danger);
  }
</style>
