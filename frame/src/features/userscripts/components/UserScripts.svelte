<script lang="ts">
  import { tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { tabs } from "$domain/tabs";
  import { fitsIpcLimit } from "$shared/ipc/payload-limit";
  import {
    commands,
    type UserscriptProblemV1,
    type UserscriptViewV1,
    type UserscriptsV1,
  } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import Switch from "$shared/ui/Switch";
  import TextArea from "$shared/ui/TextArea";
  import Add01Icon from "@hugeicons/core-free-icons/Add01Icon";
  import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
  import PencilEdit02Icon from "@hugeicons/core-free-icons/PencilEdit02Icon";
  import Upload01Icon from "@hugeicons/core-free-icons/Upload01Icon";

  /** What a new script starts as: the header says where it runs. */
  const TEMPLATE =
    "// ==UserScript==\n// @name        My script\n// @match       https://example.com/*\n// ==/UserScript==\n\n";

  const profile = $derived(tabs.profile());
  let scripts = $state.raw<UserscriptViewV1[] | null>(null);
  let problem = $state<UserscriptProblemV1 | null>(null);
  let busy = $state(false);
  /** The script open below the list: its id, or null for a new one. */
  let open = $state<{ id: string | null; text: string } | null>(null);
  let editor = $state<HTMLElement>();

  const PROBLEMS: Record<UserscriptProblemV1, () => string> = {
    cancelled: () => "",
    unavailable: m.userscripts_problem_unavailable,
    busy: m.userscripts_problem_busy,
    too_many: m.userscripts_problem_too_many,
    too_large: m.userscripts_problem_too_large,
    not_text: m.userscripts_problem_not_text,
    missing_header: m.userscripts_problem_missing_header,
    missing_footer: m.userscripts_problem_missing_footer,
    missing_name: m.userscripts_problem_missing_name,
    missing_matches: m.userscripts_problem_missing_matches,
    invalid_matches: m.userscripts_problem_invalid_matches,
    invalid_metadata: m.userscripts_problem_invalid_metadata,
  };

  $effect(() => {
    const id = profile && profile.kind !== "incognito" ? profile.id : null;
    if (!id) return;
    let live = true;
    commands.userscriptsList(id).then(
      (view) => {
        if (!live) return;
        scripts = view.scripts;
        problem = view.problem;
      },
      () => {
        if (live) problem = "unavailable";
      },
    );
    return () => {
      live = false;
    };
  });

  /** Runs a change and shows the list it answers with. True when it took. */
  async function change(action: (profile: string) => Promise<UserscriptsV1>): Promise<boolean> {
    if (busy || !profile) return false;
    busy = true;
    try {
      const view = await action(profile.id);
      // A failed answer can carry no list at all: keep the one on screen.
      if (view.problem === null || view.scripts.length > 0 || scripts === null)
        scripts = view.scripts;
      problem = view.problem === "cancelled" ? null : view.problem;
      return view.problem === null;
    } catch {
      problem = "unavailable";
      return false;
    } finally {
      busy = false;
    }
  }

  async function reveal() {
    await tick();
    editor?.scrollIntoView({ block: "nearest" });
    editor?.querySelector<HTMLTextAreaElement>("textarea")?.focus();
  }
  async function create() {
    open = { id: null, text: TEMPLATE };
    problem = null;
    await reveal();
  }
  async function edit(script: UserscriptViewV1) {
    if (open?.id === script.id) {
      open = null;
      return;
    }
    if (!profile) return;
    const text = await commands.userscriptsSource(profile.id, script.id).catch(() => null);
    if (text == null) {
      problem = "unavailable";
      return;
    }
    open = { id: script.id, text };
    problem = null;
    await reveal();
  }
  async function save() {
    if (!open) return;
    const { id, text } = open;
    // The host drops a command body over 64 KiB and the save would never
    // settle (T-1142): refuse it at once and keep the editor open.
    if (!profile || !fitsIpcLimit({ profile: profile.id, id, source: text })) {
      problem = "too_large";
      return;
    }
    if (await change((owner) => commands.userscriptsSave(owner, id, text))) open = null;
  }
  async function remove(script: UserscriptViewV1) {
    if (await change((owner) => commands.userscriptsDelete(owner, script.id))) {
      if (open?.id === script.id) open = null;
    }
  }

  const detail = (script: UserscriptViewV1) => {
    const parts = [script.matches.join(", ")];
    if (!script.runs) parts.push(m.userscripts_never_runs());
    if (script.at_start) parts.push(m.userscripts_at_start());
    if (script.unsupported_grants.length)
      parts.push(m.userscripts_unsupported({ names: script.unsupported_grants.join(", ") }));
    return parts.filter(Boolean).join(" · ");
  };
</script>

{#if profile && profile.kind !== "incognito" && (scripts !== null || problem !== null)}
  <SettingsGroup title={m.userscripts_title()} description={m.userscripts_help()}>
    {#if scripts && scripts.length === 0}<p class="empty">{m.userscripts_empty()}</p>{/if}
    {#each scripts ?? [] as script (script.id)}
      <div class="row" class:off={!script.enabled}>
        <span class="words">
          <strong
            >{script.name}{#if script.version}<span class="tag">{script.version}</span>{/if}</strong
          >
          <span>{detail(script)}</span>
        </span>
        <Switch
          label={m.userscripts_toggle({ name: script.name })}
          labelHidden
          checked={script.enabled}
          disabled={busy}
          onchange={(enabled) =>
            void change((owner) => commands.userscriptsEnable(owner, script.id, enabled))}
        />
        <IconButton
          icon={PencilEdit02Icon}
          size={14}
          buttonSize={26}
          label={m.userscripts_edit({ name: script.name })}
          disabled={busy}
          onclick={() => void edit(script)}
        />
        <IconButton
          icon={Delete02Icon}
          size={14}
          buttonSize={26}
          label={m.userscripts_remove({ name: script.name })}
          disabled={busy}
          onclick={() => void remove(script)}
        />
      </div>
    {/each}
    <div class="actions">
      <button type="button" class="add" disabled={busy} onclick={() => void create()}>
        <span class="mark" aria-hidden="true"><Icon icon={Add01Icon} size={15} /></span>
        <span>{m.userscripts_add()}</span>
      </button>
      <button
        type="button"
        class="add"
        disabled={busy}
        onclick={() => void change((owner) => commands.userscriptsImport(owner))}
      >
        <span class="mark" aria-hidden="true"><Icon icon={Upload01Icon} size={15} /></span>
        <span>{m.userscripts_import()}</span>
      </button>
    </div>
  </SettingsGroup>
  <p class="note" class:shown={!!problem && problem !== "cancelled"} role="alert">
    {problem ? PROBLEMS[problem]() : ""}
  </p>

  {#if open}
    <section class="editor" bind:this={editor} aria-label={m.userscripts_editor()}>
      <h2>{open.id ? m.userscripts_editing() : m.userscripts_new()}</h2>
      <div class="sheet">
        <TextArea
          label={m.userscripts_source()}
          labelHidden
          rows={16}
          spellcheck={false}
          autocomplete="off"
          wrap="off"
          class="code"
          bind:value={open.text}
        />
        <footer>
          <Button variant="ghost" onclick={() => (open = null)}>{m.userscripts_cancel()}</Button>
          <Button
            variant="primary"
            pending={busy}
            disabled={!open.text.trim()}
            onclick={() => void save()}>{m.userscripts_save()}</Button
          >
        </footer>
      </div>
    </section>
  {/if}
{/if}

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    min-block-size: var(--row-page);
    padding: 10px 12px 10px 18px;
  }

  .row + .row::before,
  .actions::before {
    content: "";
    position: absolute;
    inset-inline: 18px 0;
    inset-block-start: 0;
    block-size: 1px;
    background: var(--color-border);
  }

  .words {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-inline-size: 0;
  }

  strong {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 19px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag {
    margin-inline-start: 8px;
    color: var(--color-faint);
    font-size: var(--text-caption);
    font-weight: 400;
  }

  .words > span {
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .off strong,
  .off .words > span {
    color: var(--color-faint);
  }

  .actions {
    position: relative;
    display: flex;
    align-items: center;
  }

  .add {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-block-size: 48px;
    padding: 10px 18px;
    border: 0;
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-page-title);
    text-align: start;
    cursor: default;
  }

  .add:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .add:hover:not(:disabled) {
    color: var(--color-text);
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 20px;
    block-size: 20px;
  }

  .empty {
    margin: 0;
    padding: 16px 18px 12px;
    color: var(--color-muted);
    font-size: var(--text-body);
    line-height: 1.5;
  }

  /* The note keeps its line, so a message appearing moves nothing. */
  .note {
    min-block-size: 1.5em;
    margin: -26px 16px 28px;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
    opacity: 0;
  }

  .note.shown {
    opacity: 1;
  }

  .editor {
    margin-block: 0 34px;
    scroll-margin-block: 24px;
  }

  h2 {
    margin: 0 16px 10px;
    color: var(--color-text);
    font-size: 15px;
    font-weight: 600;
    line-height: 20px;
    letter-spacing: -0.012em;
  }

  .sheet {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px;
    border-radius: var(--radius-card);
    background: var(--color-surface);
  }

  .sheet :global(.code) {
    font-family: var(--font-mono);
    font-size: var(--text-label);
    line-height: 1.5;
    white-space: pre;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
