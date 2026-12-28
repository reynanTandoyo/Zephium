<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { commands } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import type {
    PageAssistBlockV1,
    PageAssistDecisionV1,
    PageAssistRiskV1,
    PageAssistToolSourceV1,
    PageAssistToolStateV1,
  } from "$shared/ipc/bindings";
  import type { AssistSession } from "../../lib/assist-session.svelte";
  import { loadToolNames, reasonText, toolName } from "../../lib/tool-text.svelte";
  import "../assist.css";

  let {
    block,
    reply,
    index,
    inert,
    session,
  }: {
    block: Extract<PageAssistBlockV1, { kind: "tool" }>;
    /** The reply and the block's place in it: a decision names both. */
    reply: number;
    index: number;
    /** The reply is not waiting on the person: the buttons stay, disabled. */
    inert: boolean;
    session: AssistSession;
  } = $props();

  // Every text comes from a table keyed by the closed Rust enums, so a new
  // source or risk is a type error here until it has a name.
  const SOURCE: Record<PageAssistToolSourceV1, () => string> = {
    browser: m.ask2_source_browser,
    pdf: m.ask2_source_pdf,
    mail: m.ask2_source_mail,
    calendar: m.ask2_source_calendar,
    notes: m.ask2_source_notes,
    tasks: m.ask2_source_tasks,
    bookmarks: m.ask2_source_bookmarks,
    history: m.ask2_source_history,
    downloads: m.ask2_source_downloads,
    settings: m.ask2_source_settings,
    sandbox: m.ask2_source_sandbox,
  };
  const RISK: Partial<Record<PageAssistRiskV1, () => string>> = {
    change: m.ask2_risk_change,
    destructive: m.ask2_risk_destructive,
    outward: m.ask2_risk_outward,
  };
  const STATE: Partial<Record<PageAssistToolStateV1, () => string>> = {
    running: m.ask2_tool_running,
    done: m.ask2_tool_done,
    declined: m.ask2_tool_declined,
    refused: m.ask2_tool_refused,
    failed: m.ask_tool_failed,
  };
  /** The rows of an email preview, by the English keys Rust sends. */
  const SEND_ROWS: Record<string, () => string> = {
    From: m.ask2_send_from,
    To: m.ask2_send_to,
    Cc: m.ask2_send_cc,
    Subject: m.ask2_send_subject,
    Attachments: m.ask2_send_attachments,
  };

  const sendCard = $derived(block.tool.name === "mail_send");
  const asking = $derived(block.tool.state === "asking");
  /** Rust names an undo record in a row of its own, which is never shown. */
  const undoId = $derived(block.tool.rows.find((row) => row.label === "undo_id")?.value);
  const rows = $derived(block.tool.rows.filter((row) => row.label !== "undo_id"));
  // A failed or stopped call that changed something names an undo record too.
  const canUndo = $derived(
    (block.tool.state === "done" || block.tool.state === "failed") && undoId !== undefined,
  );
  void loadToolNames();
  const heading = $derived(sendCard ? m.ask2_send_title() : toolName(block.tool.name));
  const tag = $derived(RISK[block.tool.risk]?.() ?? null);
  const word = $derived(STATE[block.tool.state]?.() ?? null);
  /** Why a failed call did not work; only a failed card says so. */
  const reason = $derived(block.tool.state === "failed" ? reasonText(block.tool.reason) : null);

  function rowLabel(label: string): string {
    const word = sendCard && Object.hasOwn(SEND_ROWS, label) ? SEND_ROWS[label] : undefined;
    return word ? word() : label;
  }
  function rowValue(value: string): string {
    return sendCard && value === "None" ? m.ask2_send_none() : value;
  }

  // One click sends one decision. The buttons stay off until Rust's next state
  // for this block; only a decision that never reached Rust brings them back.
  // A yes that came too late is answered with a new card in the same state
  // (T-1448), so the effect follows the card itself, not only its state.
  let answered = $state(false);
  let askedAgain = $state(false);
  let notSent = $state(false);
  let undoing = $state(false);
  let undone = $state(false);
  $effect(() => {
    const { state } = block.tool;
    askedAgain = untrack(() => answered) && state === "asking";
    answered = false;
    notSent = false;
    undoing = false;
    undone = false;
  });

  async function undoChange() {
    if (undoing || undone || inert || !canUndo || undoId === undefined) return;
    undoing = true;
    notSent = false;
    const ok = await commands
      .assistUndoChange(session.space ?? "", session.conversation.id, undoId)
      .catch(() => false);
    undoing = false;
    if (ok) {
      undone = true;
    } else {
      notSent = true;
    }
  }

  async function decide(decision: PageAssistDecisionV1) {
    if (answered || inert || !asking) return;
    answered = true;
    notSent = false;
    const delivered = await session.decide(reply, index, decision);
    if (!delivered) {
      answered = false;
      notSent = true;
    }
  }
</script>

<section
  class="assist-card tool"
  aria-label={heading}
  data-state={block.tool.state}
  data-risk={block.tool.risk}
>
  <header class="head">
    <span class="source">{SOURCE[block.tool.source]()}</span>
    {#if tag}<span class="tag">{tag}</span>{/if}
  </header>
  <h4 class="title">{heading}</h4>
  {#if sendCard}<p class="note">{m.ask2_send_note()}</p>{/if}
  {#if rows.length > 0}
    <dl class="rows">
      {#each rows as row, n (n)}
        <div class="row">
          <dt title={rowLabel(row.label)}>{rowLabel(row.label)}</dt>
          <dd title={rowValue(row.value)}>{rowValue(row.value)}</dd>
        </div>
      {/each}
    </dl>
  {/if}
  {#if block.tool.body !== null}
    <!-- A read-only text area: plain text, focusable, scrollable from the keyboard. -->
    <textarea class="body" readonly aria-label={heading} value={block.tool.body}></textarea>
  {/if}
  <div class="state">
    {#if asking}
      <div class="assist-actions">
        <Button
          variant="ghost"
          size="compact"
          disabled={answered || inert}
          onclick={() => void decide("decline")}
          >{sendCard ? m.ask2_send_cancel() : m.ask2_tool_decline()}</Button
        >
        <Button
          variant="primary"
          size="compact"
          disabled={answered || inert}
          onclick={() => void decide("approve")}
          >{sendCard ? m.ask2_send_button() : m.ask2_tool_allow()}</Button
        >
      </div>
    {:else}
      <div class="outcome">
        <p class="word" data-state={block.tool.state}>{word}</p>
        {#if reason}<p class="reason" title={reason}>{reason}</p>{/if}
      </div>
      {#if canUndo}
        <Button
          variant="ghost"
          size="compact"
          data-tool-undo
          disabled={undoing || undone || inert}
          onclick={() => void undoChange()}
        >
          {undone ? m.ask2_tool_undone() : m.ask2_tool_undo()}
        </Button>
      {/if}
    {/if}
  </div>
  <div class="notice-slot">
    {#if notSent}<p class="notice" role="alert">{m.assist_decision_failed()}</p>
    {:else if askedAgain}<p class="notice" role="status">{m.ask2_tool_again()}</p>{/if}
  </div>
</section>

<style>
  .tool {
    box-sizing: border-box;
    inline-size: 100%;
    min-inline-size: 0;
    max-inline-size: 100%;
    gap: 8px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
    font-size: 12px;
    line-height: 16px;
  }

  .source {
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag {
    flex: none;
    max-inline-size: 60%;
    overflow: hidden;
    padding: 0 6px;
    border-radius: var(--radius-capsule);
    background: var(--color-field);
    color: var(--color-label-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tool[data-risk="destructive"] .tag,
  .tool[data-risk="outward"] .tag {
    color: var(--color-warning);
  }

  .title {
    overflow-wrap: anywhere;
  }

  .note {
    color: var(--color-faint);
    font-size: 12.5px;
    line-height: 17px;
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    min-inline-size: 0;
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 30%) minmax(0, 1fr);
    gap: 10px;
    min-inline-size: 0;
    font-size: 13px;
    line-height: 18px;
  }

  .row dt {
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row dd {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    min-inline-size: 0;
    margin: 0;
    overflow: hidden;
    color: var(--color-label-primary);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    unicode-bidi: plaintext;
  }

  /* The body is plain text: never HTML, never a link. Long bodies scroll here
     inside a fixed maximum height. */
  .body {
    box-sizing: border-box;
    inline-size: 100%;
    min-block-size: 0;
    max-block-size: 180px;
    min-inline-size: 0;
    margin: 0;
    padding: 8px 10px;
    overflow: auto;
    resize: none;
    field-sizing: content;
    border: 1px solid var(--color-separator);
    border-radius: var(--radius-inset);
    background: var(--color-field);
    color: var(--color-label-primary);
    font: inherit;
    font-size: 13px;
    line-height: 18px;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  /* A fixed row: the buttons, the word and the rest share one height, so a
     state change never moves what is below the card. The height holds the word
     and, after a failed call, its reason on the line under it. */
  .state {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-block-size: 36px;
    min-inline-size: 0;
  }

  .outcome {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
  }

  /* The two answers stay on one line: a long label ellipsizes, the row never wraps. */
  .state :global(.assist-actions) {
    flex-wrap: nowrap;
    min-inline-size: 0;
    max-inline-size: 100%;
  }

  .state :global(button) {
    min-inline-size: 0;
    max-inline-size: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .word {
    margin: 0;
    min-inline-size: 0;
    color: var(--color-muted);
    font-size: 13px;
    line-height: 18px;
  }

  .word[data-state="done"] {
    color: var(--color-label-primary);
  }

  .word[data-state="failed"],
  .word[data-state="refused"] {
    color: var(--color-warning);
  }

  /* One line, cut with an ellipsis: the full reason is in the title. */
  .reason {
    overflow: hidden;
    margin: 0;
    min-inline-size: 0;
    color: var(--color-muted);
    font-size: 12px;
    line-height: 17px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Zero height: a failed delivery floats over the block below and never grows the card. */
  .notice-slot {
    position: relative;
    block-size: 0;
  }

  .notice {
    position: absolute;
    inset-block-start: 2px;
    inset-inline-start: 0;
    z-index: 2;
    box-sizing: border-box;
    max-inline-size: 100%;
    margin: 0;
    padding: 6px 10px;
    border-radius: var(--radius-control);
    background: var(--color-surface, canvas);
    box-shadow: var(--shadow-tile);
    color: var(--color-warning);
    font-size: 13px;
    line-height: 18px;
  }
</style>
