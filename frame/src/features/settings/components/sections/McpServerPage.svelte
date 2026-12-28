<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import {
    McpServerSession,
    type McpServerAppKindV1,
    type McpServerAppV1,
    type McpServerRightV1,
  } from "$domain/mcp-server";
  import { formatDateTime } from "$domain/time";
  import type { McpServerPastV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";

  type Area = "mail" | "calendar" | "browse";
  const FIRST_ROWS = 50;
  const ALL_ROWS = 200;
  const MAX_APPS = 10;
  const MAX_LABEL_BYTES = 64;

  const session = new McpServerSession();
  $effect(() => {
    untrack(() => void session.start());
    return () => session.stop();
  });

  const enabled = $derived(session.state?.enabled ?? false);
  const apps = $derived(session.state?.apps ?? []);

  const kinds: Record<McpServerAppKindV1, () => string> = {
    claude_code: m.settings_mcp_server_kind_claude_code,
    claude_desktop: m.settings_mcp_server_kind_claude_desktop,
    antigravity: m.settings_mcp_server_kind_antigravity,
    other: m.settings_mcp_server_kind_other,
  };
  const areas: Record<Area, () => string> = {
    mail: m.settings_mcp_server_area_mail,
    calendar: m.settings_mcp_server_area_calendar,
    browse: m.settings_mcp_server_area_browse,
  };
  const areaIds = Object.keys(areas) as Area[];
  const rights = $derived([
    { value: "off", label: m.settings_mcp_server_right_off() },
    { value: "read", label: m.settings_mcp_server_right_read() },
    { value: "change", label: m.settings_mcp_server_right_change() },
  ]);
  const pastRights = $derived([
    { value: "off", label: m.settings_mcp_server_right_off() },
    { value: "ask", label: m.settings_mcp_server_past_ask() },
    { value: "allowed", label: m.settings_mcp_server_past_allowed() },
  ]);
  const tools = new Map<string, () => string>([
    ["connect_app", m.mcp_tool_connect_app],
    ["disconnect_app", m.mcp_tool_disconnect_app],
    ["connect", m.mcp_tool_connect],
    ["tabs_list", m.mcp_tool_tabs_list],
    ["page_read", m.mcp_tool_page_read],
    ["mail_accounts", m.mcp_tool_mail_accounts],
    ["mail_folders", m.mcp_tool_mail_folders],
    ["mail_list", m.mcp_tool_mail_list],
    ["mail_search", m.mcp_tool_mail_search],
    ["mail_read", m.mcp_tool_mail_read],
    ["calendar_calendars", m.mcp_tool_calendar_calendars],
    ["calendar_list", m.mcp_tool_calendar_list],
    ["calendar_free_slots", m.mcp_tool_calendar_free_slots],
  ]);
  const toolLabel = (tool: string) => (tools.get(tool) ?? m.mcp_tool_unknown)();
  /** Connecting and disconnecting belong to no area. */
  const areaLabel = (area: string) => (area in areas ? areas[area as Area]() : "");
  /** Refusals carry their reason after a colon, such as `refused:busy`. */
  function resultLabel(result: string) {
    if (result === "ok") return m.settings_mcp_server_result_ok();
    if (result === "denied") return m.settings_mcp_server_result_denied();
    if (result === "timeout") return m.settings_mcp_server_result_timeout();
    if (result === "revoked" || result.startsWith("refused"))
      return m.settings_mcp_server_result_refused();
    return m.settings_mcp_server_result_failed();
  }

  let copyFailed = $state(false);
  const problem = $derived.by(() => {
    if (session.error === "capacity") return m.settings_mcp_server_limit();
    if (session.error === "private") return m.settings_mcp_server_private_note();
    return session.error || copyFailed ? m.settings_mcp_server_error() : "";
  });

  const setRight = (app: McpServerAppV1, area: Area, right: McpServerRightV1) =>
    void session.setRights({
      app_id: app.id,
      mail: app.mail,
      calendar: app.calendar,
      browse: app.browse,
      past: app.past,
      [area]: right,
    });

  const setPast = (app: McpServerAppV1, past: McpServerPastV1) =>
    void session.setRights({
      app_id: app.id,
      mail: app.mail,
      calendar: app.calendar,
      browse: app.browse,
      past,
    });

  // Connect: the form and the setup take turns inside one fixed box.
  let kind = $state<McpServerAppKindV1>("claude_code");
  let typed = $state<string | null>(null);
  const name = $derived(typed ?? kinds[kind]());
  const nameFits = $derived(
    !!name.trim() && new TextEncoder().encode(name.trim()).length <= MAX_LABEL_BYTES,
  );
  const setup = $derived(session.lastSnippet);
  const setupName = $derived(
    setup ? (apps.find((app) => app.id === setup.app_id)?.label ?? kinds[setup.kind]()) : "",
  );
  let setupTitle = $state<HTMLElement>();
  let connectForm = $state<HTMLFormElement>();
  let opener: HTMLElement | null = null;

  // One connection per area switched on; an area that is Off is not offered.
  let skipped = $state<Partial<Record<Area, boolean>>>({});
  const offered = (app: McpServerAppV1 | undefined) =>
    areaIds.filter((area) => !!app && app[area] !== "off" && !skipped[area]);
  const setupApp = $derived(apps.find((app) => app.id === setup?.app_id));
  // The last one stays on: with none the app would get every area at once.
  const picked = $derived(offered(setupApp));
  /** What the shown setup text was last asked for. */
  let asked = { app: "", areas: "" };
  $effect(() => {
    const id = setup?.app_id;
    const chosen = picked;
    if (!id || session.busy) return;
    const areas = chosen.join();
    if (areas === (asked.app === id ? asked.areas : "")) return;
    asked = { app: id, areas };
    untrack(() => {
      copied = null;
      void session.snippet(id, chosen);
    });
  });

  function show(app: McpServerAppV1, from: HTMLElement) {
    const areas = offered(app);
    asked = { app: app.id, areas: areas.join() };
    void showSetup(session.snippet(app.id, areas), from);
  }

  async function showSetup(request: Promise<boolean>, from: HTMLElement | null) {
    copied = null;
    if (!(await request)) return;
    opener = from;
    await tick();
    setupTitle?.focus();
  }
  function connect() {
    if (!nameFits || apps.length >= MAX_APPS) return;
    void showSetup(session.connect(kind, name.trim()), null).then(() => {
      if (session.lastSnippet) typed = null;
    });
  }
  async function closeSetup() {
    session.lastSnippet = null;
    await tick();
    if (opener?.isConnected) opener.focus();
    else connectForm?.querySelector<HTMLElement>("button, input")?.focus();
    opener = null;
  }

  let copied = $state<"command" | "config" | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(copyTimer));
  async function copy(which: "command" | "config", text: string) {
    clearTimeout(copyTimer);
    copyFailed = false;
    try {
      await navigator.clipboard.writeText(text);
      copied = which;
      copyTimer = setTimeout(() => (copied = null), 1600);
    } catch {
      copied = null;
      copyFailed = true;
    }
  }

  // Disconnect asks in the platform's own modal: Escape cancels, and focus
  // returns to the button.
  let leaving = $state.raw<McpServerAppV1 | null>(null);
  let dialog = $state<HTMLDialogElement>();
  let list = $state<HTMLElement>();
  function askDisconnect(app: McpServerAppV1) {
    leaving = app;
    dialog?.showModal();
  }
  async function disconnect() {
    const app = leaving;
    dialog?.close();
    if (!app || !(await session.disconnect(app.id))) return;
    await tick();
    // Its button left with the row.
    list?.focus();
  }

  let limit = $state(FIRST_ROWS);
  // Every announced change may have added rows.
  $effect(() => {
    if (!session.state?.enabled) return;
    const rows = limit;
    untrack(() => void session.loadActivity(rows));
  });
</script>

{#snippet copyButton(which: "command" | "config", text: string)}
  <Button size="compact" onclick={() => void copy(which, text)}>
    <span class="swap">
      <span class:gone={copied === which}>{m.settings_mcp_server_copy()}</span>
      <span class:gone={copied !== which}>{m.settings_mcp_server_copied()}</span>
    </span>
  </Button>
{/snippet}

<div class="mcp-page">
  <!-- Over the page, never a row of it (DEC-022). -->
  <div class="notice-layer">
    {#if problem}<p class="notice" role="alert">{problem}</p>{/if}
  </div>

  <SettingsGroup title={m.section_mcp_server()}>
    <SettingsRow
      title={m.settings_mcp_server_switch()}
      description={m.settings_mcp_server_switch_hint()}
    >
      <Switch
        label={m.settings_mcp_server_switch()}
        labelHidden
        checked={enabled}
        disabled={!session.state && !session.error}
        onchange={(on) => void session.setEnabled(on)}
      />
    </SettingsRow>
  </SettingsGroup>

  {#if enabled}
    <div class="under">
      <p class="live" role="status">
        {m.settings_mcp_server_live({ count: session.state?.live_sessions ?? 0 })}
      </p>
      <p>{m.settings_mcp_server_private_note()}</p>
    </div>

    <div bind:this={list} class="apps" tabindex="-1">
      {#if apps.length}
        <SettingsGroup title={m.ai_apps_group()}>
          {#each apps as app (app.id)}
            <div class="app" role="group" aria-label={app.label}>
              <div class="head">
                <div class="words">
                  <strong title={app.label}>{app.label}</strong>
                  <span
                    >{kinds[app.kind]()}&nbsp;·&nbsp;{app.last_used_at
                      ? m.settings_mcp_server_last_used({
                          when: formatDateTime(new Date(Number(app.last_used_at))),
                        })
                      : m.settings_mcp_server_never_used()}</span
                  >
                </div>
                <div class="actions">
                  <Button
                    size="compact"
                    onclick={(event) => show(app, event.currentTarget as HTMLElement)}
                    >{m.settings_mcp_server_show_setup()}</Button
                  >
                  <Button size="compact" variant="ghost" onclick={() => askDisconnect(app)}
                    >{m.settings_mcp_server_disconnect()}</Button
                  >
                </div>
              </div>
              {#each areaIds as area (area)}
                <div class="right">
                  <span aria-hidden="true">{areas[area]()}</span>
                  <!-- Read from Rust's answer only, so a refusal moves nothing. -->
                  <SegmentedControl
                    label={`${app.label}: ${areas[area]()}`}
                    size="compact"
                    options={rights}
                    bind:value={
                      () => app[area], (right) => setRight(app, area, right as McpServerRightV1)
                    }
                  />
                </div>
              {/each}
              <!-- Always in place: while Tabs and pages is Off it is only disabled. -->
              <div class="right">
                <span aria-hidden="true">{m.settings_mcp_server_past()}</span>
                <SegmentedControl
                  label={`${app.label}: ${m.settings_mcp_server_past()}`}
                  size="compact"
                  disabled={app.browse === "off"}
                  options={pastRights}
                  bind:value={() => app.past, (past) => setPast(app, past as McpServerPastV1)}
                />
              </div>
            </div>
          {/each}
        </SettingsGroup>
      {/if}
      <div class="under" class:alone={!apps.length}>
        <p>{m.settings_mcp_server_mail_notice()}</p>
        <p>{m.settings_mcp_server_outward_note()}</p>
      </div>
    </div>

    <SettingsGroup
      title={m.settings_mcp_server_connect()}
      description={m.settings_mcp_server_limit()}
    >
      <div class="connect scrolls" data-setup-area>
        {#if setup}
          <section class="setup" aria-labelledby="mcp-setup-title">
            <header>
              <h3 id="mcp-setup-title" bind:this={setupTitle} tabindex="-1">
                {m.settings_mcp_server_setup_title({ app: setupName })}
              </h3>
              <Button size="compact" variant="ghost" onclick={() => void closeSetup()}
                >{m.panel_close()}</Button
              >
            </header>
            <p class="hint">{m.settings_mcp_server_setup_areas()}</p>
            <div class="areas">
              {#each areaIds as area (area)}
                <div class="area">
                  <span aria-hidden="true">{areas[area]()}</span>
                  <Switch
                    label={areas[area]()}
                    labelHidden
                    checked={picked.includes(area)}
                    disabled={!setupApp || setupApp[area] === "off" || picked.join() === area}
                    onchange={(on) => (skipped[area] = !on)}
                  />
                </div>
              {/each}
            </div>
            {#if setup.command_line}
              <div class="step">
                <p>{m.settings_mcp_server_setup_command()}</p>
                {@render copyButton("command", setup.command_line)}
              </div>
              <pre><code>{setup.command_line}</code></pre>
            {/if}
            {#if setup.config_json}
              <div class="step">
                <p>{m.settings_mcp_server_setup_file({ place: setup.config_place })}</p>
                {@render copyButton("config", setup.config_json)}
              </div>
              <pre><code>{setup.config_json}</code></pre>
            {/if}
            <div class="step">
              <p>{m.settings_mcp_server_setup_restart({ app: setupName })}</p>
              {#if setup.can_set_up}<Button
                  size="compact"
                  variant="primary"
                  onclick={() => void session.setUp(setup.app_id, picked)}
                  >{m.settings_mcp_server_set_up()}</Button
                >{/if}
            </div>
          </section>
        {:else}
          <form
            bind:this={connectForm}
            onsubmit={(event) => {
              event.preventDefault();
              connect();
            }}
          >
            <Select
              label={m.settings_mcp_server_connect()}
              labelHidden
              steady
              options={Object.entries(kinds).map(([value, label]) => ({ value, label: label() }))}
              value={kind}
              onchange={(value) => (kind = value as McpServerAppKindV1)}
            />
            <Field
              label={m.settings_mcp_server_name()}
              autocomplete="off"
              spellcheck="false"
              maxlength={MAX_LABEL_BYTES}
              bind:value={() => name, (value) => (typed = value)}
            />
            <Button
              type="submit"
              variant="primary"
              disabled={!nameFits || apps.length >= MAX_APPS || session.busy}
              >{m.settings_mcp_server_connect()}</Button
            >
          </form>
        {/if}
      </div>
    </SettingsGroup>
    <span class="sr-only" aria-live="polite">{copied ? m.settings_mcp_server_copied() : ""}</span>

    <SettingsGroup title={m.settings_mcp_server_activity()}>
      <div class="activity scrolls">
        {#if session.activity.length}
          <ul>
            {#each session.activity as row (row.id)}
              <li>
                <time datetime={new Date(Number(row.at)).toISOString()}
                  >{formatDateTime(new Date(Number(row.at)))}</time
                >
                <span class="what">
                  <strong>{toolLabel(row.tool)}</strong>
                  <span
                    >{row.app_label}{#if areaLabel(row.area)}&nbsp;·&nbsp;{areaLabel(
                        row.area,
                      )}{/if}</span
                  >
                </span>
                <span class="result">{resultLabel(row.result)}</span>
                <!-- Kept in every row, so Undo moves nothing (DEC-022). -->
                <span class="undo" class:gone={!row.can_undo}>
                  <Button
                    size="compact"
                    variant="ghost"
                    disabled={!row.can_undo || session.busy}
                    onclick={() => void session.undo(row.id)}>{m.settings_mcp_server_undo()}</Button
                  >
                </span>
              </li>
            {/each}
          </ul>
        {:else}<p class="empty">{m.settings_mcp_server_activity_empty()}</p>{/if}
      </div>
      <footer class="activity-actions">
        <Button
          size="compact"
          variant="ghost"
          disabled={limit >= ALL_ROWS || session.activity.length < limit}
          onclick={() => (limit = ALL_ROWS)}>{m.settings_mcp_server_activity_more()}</Button
        >
        <Button
          size="compact"
          variant="ghost"
          disabled={!session.activity.length}
          onclick={() => void session.clearActivity()}
          >{m.settings_mcp_server_activity_clear()}</Button
        >
      </footer>
    </SettingsGroup>

    <div class="stop">
      <p id="mcp-stop-hint">{m.settings_mcp_server_stop_all_hint()}</p>
      <Button
        variant="danger"
        aria-describedby="mcp-stop-hint"
        onclick={() => void session.stopAll()}>{m.settings_mcp_server_stop_all()}</Button
      >
    </div>
  {/if}

  <dialog
    bind:this={dialog}
    class="confirm settings-modal"
    aria-labelledby="mcp-disconnect-title"
    onclose={() => (leaving = null)}
    onclick={(event) => {
      if (event.target === dialog) dialog?.close();
    }}
  >
    <h2 id="mcp-disconnect-title">
      {m.settings_mcp_server_disconnect_confirm({ app: leaving?.label ?? "" })}
    </h2>
    <footer>
      <Button onclick={() => dialog?.close()}>{m.action_cancel()}</Button>
      <Button variant="danger" onclick={() => void disconnect()}
        >{m.settings_mcp_server_disconnect()}</Button
      >
    </footer>
  </dialog>
</div>

<style>
  .notice-layer {
    position: sticky;
    z-index: 2;
    inset-block-start: 12px;
    block-size: 0;
  }

  .notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: var(--radius-card);
    background: var(--color-raised);
    box-shadow: var(--shadow-overlay);
    color: var(--color-danger);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  /* Helper text that belongs to the card above it. */
  .under {
    margin: -26px 16px 34px;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .under.alone {
    margin-block-start: 0;
  }

  p {
    margin: 0;
  }

  .live {
    color: var(--color-text);
    font-weight: 500;
  }

  .apps {
    outline: none;
  }

  .app {
    position: relative;
    display: grid;
    gap: 8px;
    padding: 14px 18px;
  }

  .app + .app::before {
    content: "";
    position: absolute;
    inset-block-start: 0;
    inset-inline: 16px 0;
    block-size: 1px;
    background: var(--color-border);
  }

  .head,
  .right,
  .step,
  .setup header,
  .stop {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
    min-inline-size: 0;
  }

  .words {
    display: grid;
    flex: 1 1 200px;
    gap: 1px;
    min-inline-size: 0;
  }

  .words strong {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 1.4;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .words span,
  .right > span {
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .actions,
  .activity-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  /* One height for the form and the setup, so opening one moves nothing. */
  .connect {
    box-sizing: border-box;
    block-size: 340px;
    padding: 16px 18px;
    overflow-y: auto;
  }

  form {
    display: grid;
    gap: 16px;
    justify-items: start;
  }

  form :global(.ui-field) {
    inline-size: min(100%, 320px);
  }

  .setup {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }

  h3 {
    flex: 1 1 200px;
    min-inline-size: 0;
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 600;
    line-height: 1.4;
    outline: none;
    overflow-wrap: anywhere;
  }

  .step p {
    flex: 1 1 200px;
    min-inline-size: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .hint,
  .area {
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .areas {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 24px;
  }

  .area {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  pre {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--color-field);
    color: var(--color-text);
    font-family: var(--font-mono);
    font-size: var(--text-label);
    line-height: 1.5;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    /* stylelint-disable-next-line property-no-vendor-prefix */
    -webkit-user-select: text;
    user-select: text;
  }

  /* Both words share one cell, so the button keeps its width. */
  .swap {
    display: grid;
  }

  .swap > span {
    grid-area: 1 / 1;
  }

  .gone {
    visibility: hidden;
  }

  .activity {
    block-size: 320px;
    overflow-y: auto;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 14px;
    padding: 9px 18px;
    font-size: var(--text-label);
    line-height: 1.5;
  }

  li + li {
    border-block-start: 1px solid var(--color-border);
  }

  time,
  .result,
  .what span,
  .empty {
    color: var(--color-muted);
  }

  time {
    flex: none;
    font-variant-numeric: tabular-nums;
  }

  .what {
    display: grid;
    flex: 1;
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }

  .what strong {
    color: var(--color-text);
    font-weight: 500;
  }

  .result {
    max-inline-size: 30%;
    text-align: end;
  }

  .undo {
    flex: none;
  }

  .empty {
    padding: 16px 18px;
    font-size: var(--text-body);
    line-height: 1.5;
  }

  .activity-actions {
    justify-content: flex-end;
    padding: 8px 12px;
    border-block-start: 1px solid var(--color-border);
  }

  .stop {
    padding-inline: 16px;
  }

  .stop p {
    flex: 1 1 200px;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .confirm {
    box-sizing: border-box;
    inline-size: min(480px, calc(100vw - 48px));
    margin: auto;
    padding: 26px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-card);
    background: var(--color-raised);
    box-shadow: var(--shadow-overlay);
    color: var(--color-text);
  }

  .confirm[open] {
    animation: interface-fade var(--motion-base) var(--ease-out);
  }

  .confirm h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 550;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .confirm footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-block-start: 28px;
  }

  @media (prefers-reduced-motion: reduce) {
    .confirm[open] {
      animation: none;
    }
  }

  @media (forced-colors: active) {
    .notice,
    .confirm {
      border: 1px solid CanvasText;
    }
  }
</style>
