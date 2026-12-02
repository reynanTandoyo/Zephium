<script lang="ts">
  import type { WorkCliRowV1, WorkServerCheckV1, WorkServerRowV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import { serviceKey, serviceMark } from "$domain/connections";
  import Icon from "$shared/ui/Icon";
  import * as m from "$shared/i18n/messages";

  /** A tool, or `null` while its status is being asked. */
  let {
    id,
    cli,
    server = null,
    check,
    canConnect = false,
    onconnect,
    onopenai,
  }: {
    id: "gh" | "git" | "codex" | "claude";
    cli: WorkCliRowV1 | null;
    /** `gh` only: the saved GitHub server, when there is one. */
    server?: WorkServerRowV1 | null;
    /** The last check of that server. */
    check?: WorkServerCheckV1;
    canConnect?: boolean;
    /** `gh` only: open the add-a-server form on GitHub's server. */
    onconnect?: () => void;
    /** `claude` only: open Settings > AI. */
    onopenai?: () => void;
  } = $props();

  const NAME = {
    gh: m.connections_cli_gh,
    git: m.connections_cli_git,
    codex: m.connections_cli_codex,
    claude: m.connections_cli_claude,
  } as const;
  const DOES = {
    gh: m.connections_cli_gh_desc,
    git: m.connections_cli_git_desc,
    codex: m.connections_cli_codex_desc,
    claude: m.connections_cli_claude_desc,
  } as const;
  /**
   * Work does not run command-line tools for now (the backend gate in
   * `work_connections/cli.rs` stays closed), so a tool is only ever reported as
   * found or not installed. Never claim it is signed in, connected or usable.
   */
  const status = $derived.by(() => {
    if (!cli) return m.connections_checking();
    if (cli.status === "missing") return null;
    if (id === "git") return m.connections_git_no_connection();
    if (id === "claude") return m.connections_claude_in_ai();
    return m.connections_found();
  });
  /** The GitHub server's real state, from its row and last check; never a guess. */
  const serverState = $derived.by(() => {
    if (!server) return null;
    if (!server.server.enabled) return m.connections_off();
    if (check?.outcome === "ready") return m.connections_state_connected();
    if (check?.outcome === "sign_in" || check?.outcome === "cancelled")
      return m.connections_sign_in_needed();
    if (check) return m.connections_state_unreached();
    return m.connections_state_unchecked();
  });
  const missing = $derived(cli?.status === "missing");
</script>

<div class="cli-row" data-missing={missing}>
  <span class="tile" aria-hidden="true"
    ><Icon icon={serviceMark(serviceKey(id))} size={17} strokeWidth={1.5} /></span
  >
  <div class="copy">
    <h3>{NAME[id]()}</h3>
    <p>
      {#if status}<span class="status"><span class="dot" aria-hidden="true"></span>{status}</span
        >{:else}{DOES[id]()}{/if}
    </p>
    {#if cli?.path}<p class="path" title={cli.path}>{cli.path}</p>{/if}
  </div>
  {#if id === "gh"}{#if serverState}<span class="aside" data-state={check?.outcome ?? "none"}
        >{serverState}</span
      >{:else}<Button size="compact" disabled={!canConnect} onclick={() => onconnect?.()}
        >{m.connections_connect()}</Button
      >{/if}{:else if id === "claude"}<Button size="compact" onclick={() => onopenai?.()}
      >{m.connections_open_ai()}</Button
    >{:else if missing}<span class="aside">{m.connections_missing()}</span
    >{:else if cli?.version}<span class="aside version">{cli.version}</span>{/if}
</div>

<style>
  .cli-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    min-height: var(--row-page);
    padding: 12px 18px 12px 14px;
  }

  :global(.cli-row) + .cli-row::before {
    content: "";
    position: absolute;
    inset-inline: 58px 0;
    top: 0;
    height: 1px;
    background: var(--color-border);
  }

  .tile {
    display: grid;
    flex: none;
    inline-size: 32px;
    block-size: 32px;
    border-radius: var(--radius-control);
    background: var(--color-fill);
    color: var(--color-text);
    place-items: center;
  }

  [data-missing="true"] .tile {
    color: var(--color-faint);
  }

  .copy {
    flex: 1;
    min-width: 0;
  }

  h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 19px;
    letter-spacing: -0.008em;
  }

  [data-missing="true"] h3 {
    color: var(--color-muted);
  }

  p {
    margin: 2px 0 0;
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dot {
    flex: none;
    inline-size: 6px;
    block-size: 6px;
    border-radius: var(--radius-capsule);
    background: var(--color-faint);
  }

  .aside {
    flex: none;
    color: var(--color-faint);
    font-size: var(--text-label);
  }

  .path {
    font-family: var(--font-mono);
    font-size: var(--text-caption);
  }

  .version {
    font-family: var(--font-mono);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
  }
</style>
