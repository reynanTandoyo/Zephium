<script lang="ts">
  import { onMount } from "svelte";
  import { McpApprovals } from "$domain/mcp-server";
  import * as m from "$shared/i18n/messages";
  import { commands, type McpServerAreaV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import { actionInTitle, rowName, rowValue } from "../lib/wording";

  // A card that appears where the person is working must not take a click or a
  // key meant for the page as an answer.
  const SETTLE_MS = 500;

  /** The question of an outside AI app (T-1078), drawn by the float window.
   *  Everything it shows comes from Rust as plain text; Rust also owns the
   *  deadline. Closing the card is no answer. */
  let {
    onclose,
  }: {
    /** Asked once nothing waits any more. */
    onclose: () => void;
  } = $props();

  const approvals = new McpApprovals();
  let denyButton = $state<HTMLButtonElement>();
  let loaded = $state(false);
  /** The request whose answer, or Stop, did not reach Rust. */
  let failedId = $state<string | null>(null);
  let shownAt = performance.now();

  let current = $derived(approvals.current);
  let currentId = $derived(current?.id ?? null);
  let failed = $derived(currentId !== null && failedId === currentId);

  // An email is recognised by the labels Rust sends; its header reads in this
  // order. Everything else stays in the list below it.
  const HEADER = ["From", "To", "Cc", "Subject"];
  let rows = $derived(current?.rows ?? []);
  let email = $derived(
    ["From", "To", "Subject"].every((label) => rows.some((row) => row.label === label)),
  );
  let header = $derived(
    email
      ? HEADER.flatMap((label) => rows.filter((row) => row.label === label)).filter(
          // An email without copies has no empty Cc line.
          (row) => row.label !== "Cc" || row.value !== "",
        )
      : [],
  );
  let others = $derived(email ? rows.filter((row) => !HEADER.includes(row.label)) : rows);

  function areaName(area: McpServerAreaV1) {
    if (area === "mail") return m.settings_mcp_server_area_mail();
    if (area === "calendar") return m.settings_mcp_server_area_calendar();
    return m.settings_mcp_server_area_browse();
  }

  onMount(() => {
    let mounted = true;
    const ready = () => {
      if (mounted) loaded = true;
    };
    void approvals.start().then(ready, ready);
    return () => {
      mounted = false;
      approvals.stop();
    };
  });

  // Each request starts over: Deny has the focus and the buttons settle again.
  $effect(() => {
    if (currentId === null) return;
    shownAt = performance.now();
    denyButton?.focus({ preventScroll: true });
  });

  $effect(() => {
    if (loaded && currentId === null) onclose();
  });

  const settling = () => performance.now() - shownAt < SETTLE_MS;

  async function answer(approve: boolean) {
    const id = currentId;
    if (id === null || approvals.deciding !== null || settling()) return;
    failedId = null;
    if (!(await approvals.decide(id, approve))) failedId = id;
  }

  async function stopAll() {
    const id = currentId;
    if (id === null || settling()) return;
    failedId = null;
    try {
      await commands.mcpServerStopAll();
    } catch {
      failedId = id;
    }
  }

  // Escape is Deny. It is left to the window, which closes the card, only when
  // there is nothing to deny or the answer did not get through.
  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || currentId === null || failed) return;
    event.preventDefault();
    if (!event.repeat) void answer(false);
  }
</script>

<!-- The window is shown after the card was drawn and measured, so the half
     second counts from the moment it takes the focus. -->
<svelte:window onkeydowncapture={onKeydown} onfocus={() => (shownAt = performance.now())} />

{#if current}
  <div
    class="approval-card"
    role="alertdialog"
    aria-labelledby="mcp-approval-title"
    aria-describedby="mcp-approval-area mcp-approval-email mcp-approval-rows"
    aria-busy={approvals.deciding !== null || undefined}
  >
    {#key current.id}
      <div class="content">
        <h1 id="mcp-approval-title">
          {m.mcp_approval_title({ app: current.app_label, action: actionInTitle(current.label) })}
        </h1>
        <p id="mcp-approval-area" class="quiet">
          {m.mcp_approval_area({ area: areaName(current.area) })}
        </p>
        {#if email}
          <dl id="mcp-approval-email" data-mcp-approval-email>
            {#each header as row, index (index)}
              <dt>{rowName(row.label)}</dt>
              <dd dir="auto" class:subject={row.label === "Subject"}>{row.value}</dd>
            {/each}
          </dl>
        {/if}
        <dl id="mcp-approval-rows">
          {#each others as row, index (index)}
            <dt>{rowName(row.label)}</dt>
            <dd dir="auto">{rowValue(row.label, row.value)}</dd>
          {/each}
        </dl>
        {#if current.body !== null}
          <p id="mcp-approval-body-label" class="quiet">{m.mcp_approval_body_label()}</p>
          <div class="body" dir="auto" data-mcp-approval-body>{current.body}</div>
        {/if}
      </div>
    {/key}
    <!-- One slot for the time, the queue and a failure: nothing moves. -->
    <div class="status quiet">
      {#if failed}
        <span role="alert" class="failure">{m.settings_mcp_server_error()}</span>
      {:else}
        <span>{m.mcp_approval_time_left({ seconds: approvals.secondsLeft })}</span>
        {#if approvals.waiting > 1}
          <span>{m.mcp_approval_more({ count: approvals.waiting - 1 })}</span>
        {/if}
      {/if}
    </div>
    <footer>
      <button type="button" class="stop" onclick={() => void stopAll()}>
        {m.mcp_approval_stop_all()}
      </button>
      <Button bind:ref={denyButton} variant="secondary" onclick={() => void answer(false)}>
        {m.mcp_approval_deny()}
      </Button>
      <Button variant="primary" onclick={() => void answer(true)}>
        {m.mcp_approval_approve()}
      </Button>
    </footer>
  </div>
{/if}

<style>
  .approval-card {
    box-sizing: border-box;
    display: grid;
    gap: 12px;
    inline-size: 100%;
    padding: 16px;
    color: var(--color-text);
  }

  /* The float window is at most 720px high: a long question scrolls here, so
     the buttons are always in view. */
  .content {
    display: grid;
    gap: 8px;
    min-inline-size: 0;
    max-block-size: 540px;
    overflow-y: auto;
    animation: arrive var(--motion-base) var(--ease-out) backwards;
  }

  h1,
  p,
  dl,
  dd {
    margin: 0;
  }

  h1 {
    font-size: var(--text-body);
    font-weight: 600;
    line-height: 20px;
    overflow-wrap: anywhere;
  }

  .quiet {
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 16px;
  }

  dl {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    gap: 4px 12px;
    font-size: var(--text-caption);
    line-height: 16px;
  }

  dl:empty {
    display: none;
  }

  dt {
    color: var(--color-muted);
    overflow-wrap: anywhere;
  }

  dd {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .subject {
    font-weight: 600;
  }

  .body {
    box-sizing: border-box;
    max-block-size: 240px;
    padding: 8px 10px;
    overflow-y: auto;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-row);
    background: var(--color-fill);
    font-size: var(--text-caption);
    line-height: 18px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .status {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    min-block-size: 16px;
    font-variant-numeric: tabular-nums;
  }

  .failure {
    color: var(--color-danger);
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .stop {
    min-inline-size: 0;
    margin-inline-end: auto;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-caption);
    text-align: start;
    text-decoration: underline;
    cursor: default;
  }

  .stop:hover {
    color: var(--color-text);
  }

  .stop:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  @keyframes arrive {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .content {
      animation: none;
    }
  }
</style>
