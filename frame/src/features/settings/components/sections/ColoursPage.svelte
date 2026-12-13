<script lang="ts">
  import { tick } from "svelte";
  import { Delete02Icon, PencilEdit02Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { colours, DEFAULT_COLOURS, MAX_CUSTOM_COLOURS, type ColourError } from "$domain/colours";
  import Button from "$shared/ui/Button";
  import ColourForm from "$shared/ui/ColourForm";
  import IconButton from "$shared/ui/IconButton";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { recolour } from "../../lib/recolour";

  type Editing = { hex: string; mode: "rename" | "delete" } | null;

  let editing = $state<Editing>(null);
  let adding = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let list = $state<HTMLElement>();
  const custom = $derived(colours.custom());

  async function addDone(hex: string, name: string): Promise<ColourError | null> {
    const refusal = await colours.addCustom(hex, name);
    if (refusal === null) {
      adding = false;
      await tick();
      addButton?.focus();
    }
    return refusal;
  }

  async function backToRow(hex: string) {
    editing = null;
    await tick();
    list?.querySelector<HTMLElement>(`[data-hex="${hex}"] [data-action="rename"] button`)?.focus();
  }

  async function rename(hex: string, name: string): Promise<ColourError | null> {
    const refusal = await colours.renameCustom(hex, name);
    if (refusal === null) await backToRow(hex);
    return refusal;
  }

  async function remove(hex: string) {
    const target = colours.nearestDefault(hex).hex;
    const refusal = await colours.removeCustom(hex);
    editing = null;
    if (refusal === null) void recolour(hex, target);
    await tick();
    addButton?.focus();
  }
</script>

<SettingsGroup title={m.colours_defaults_title()} description={m.colours_defaults_help()}>
  <ul class="defaults" aria-label={m.colours_defaults_title()}>
    {#each DEFAULT_COLOURS as entry (entry.id)}
      <li class="swatch-item">
        <span class="dot" style:background={entry.hex}></span>
        <span class="name">{entry.name()}</span>
      </li>
    {/each}
  </ul>
</SettingsGroup>

<SettingsGroup title={m.colours_custom_title()} description={m.colours_custom_help()}>
  <ul class="custom" bind:this={list} aria-label={m.colours_custom_title()}>
    {#each custom as entry (entry.hex)}
      <li class="row" data-hex={entry.hex}>
        {#if editing?.hex === entry.hex && editing.mode === "rename"}
          <ColourForm
            nameOnly
            hex={entry.hex}
            name={entry.name}
            submitLabel={m.colours_form_save()}
            onsubmit={(_hex, name) => rename(entry.hex, name)}
            oncancel={() => void backToRow(entry.hex)}
          />
        {:else if editing?.hex === entry.hex && editing.mode === "delete"}
          <span class="dot" style:background={entry.hex}></span>
          <span class="confirm" role="alert">
            {m.colours_custom_delete_confirm({
              name: entry.name,
              nearest: colours.nearestDefault(entry.hex).name(),
            })}
          </span>
          <Button variant="danger" onclick={() => void remove(entry.hex)}>
            {m.colours_custom_delete({ name: entry.name })}
          </Button>
          <Button variant="ghost" onclick={() => void backToRow(entry.hex)}>
            {m.colours_custom_keep()}
          </Button>
        {:else}
          <span class="dot" style:background={entry.hex}></span>
          <span class="name grow">{entry.name}</span>
          <span data-action="rename" class="slot">
            <IconButton
              icon={PencilEdit02Icon}
              label={m.colours_custom_rename({ name: entry.name })}
              onclick={() => (editing = { hex: entry.hex, mode: "rename" })}
            />
          </span>
          <IconButton
            icon={Delete02Icon}
            label={m.colours_custom_delete({ name: entry.name })}
            onclick={() => (editing = { hex: entry.hex, mode: "delete" })}
          />
        {/if}
      </li>
    {/each}
    {#if custom.length === 0}
      <li class="row empty">{m.colours_custom_empty()}</li>
    {/if}
  </ul>
  {#if custom.length < MAX_CUSTOM_COLOURS}
    <div class="add">
      {#if adding}
        <ColourForm
          submitLabel={m.colours_form_add()}
          onsubmit={addDone}
          oncancel={() => {
            adding = false;
            void tick().then(() => addButton?.focus());
          }}
        />
      {:else}
        <Button bind:ref={addButton} onclick={() => (adding = true)}>{m.colours_form_add()}</Button>
      {/if}
    </div>
  {/if}
</SettingsGroup>

<style>
  .defaults,
  .custom {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .defaults {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px 16px;
    padding: 14px 16px;
  }

  .swatch-item,
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
  }

  .dot {
    flex: none;
    inline-size: 16px;
    block-size: 16px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--color-border);
  }

  .name {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .slot {
    display: contents;
  }

  .grow {
    flex: 1;
  }

  .row {
    position: relative;
    box-sizing: border-box;
    min-block-size: var(--row-page);
    padding: 8px 18px;
  }

  .row + .row::before {
    content: "";
    position: absolute;
    inset-inline: 16px 0;
    inset-block-start: 0;
    block-size: 1px;
    background: var(--color-border);
  }

  .row.empty {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .confirm {
    flex: 1;
    min-inline-size: 0;
    color: var(--color-text);
    font-size: var(--text-label);
  }

  .add {
    box-sizing: border-box;
    padding: 8px 18px 14px;
  }

  .custom:not(:empty) + .add {
    border-block-start: 1px solid var(--color-border);
    padding-block-start: 14px;
  }
</style>
