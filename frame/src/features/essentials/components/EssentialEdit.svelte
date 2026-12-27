<script lang="ts">
  // Fork (T-1314): the Edit window of one Essential: its own name and its
  // start page. Native decides whether the change applies.
  import { onMount, untrack } from "svelte";
  import { essentials, tabs } from "$domain/tabs";
  import { holdChromeModal } from "$domain/surface";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import * as m from "$shared/i18n/messages";

  // Shell mounts one instance per request, so the id is read once.
  const id = untrack(() => essentials.editing());
  const space = tabs.activeSpaceId();
  const entry = () => essentials.list().find((essential) => essential.id === id);

  // The person's own name only: filling in the page's title would save it as
  // their own on the next Save.
  let name = $state(tabs.tabs().find((tab) => tab.id === id)?.essential?.name ?? "");
  let url = $state(entry()?.startUrl ?? "");
  let error = $state("");
  let saving = false;
  let alive = true;
  let dialog = $state<HTMLDialogElement>();
  const uid = $props.id();

  const current = $derived(entry()?.url ?? "");
  const gone = $derived(!entry() || tabs.activeSpaceId() !== space);

  $effect(() => {
    if (gone) essentials.closeEdit();
  });

  // Pages leave the screen while it is open, or they would cover it. Focus
  // goes back to what had it.
  onMount(() => {
    const release = holdChromeModal();
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const element = dialog!;
    element.showModal();
    return () => {
      alive = false;
      element.close();
      release();
      if (opener?.isConnected) opener.focus();
    };
  });

  function isWebAddress(value: string) {
    const protocol = URL.parse(value.trim())?.protocol;
    return protocol === "http:" || protocol === "https:";
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (saving || id === null) return;
    saving = true;
    error = "";
    const sent = url;
    const { outcome } = await essentials.edit(id, name, sent);
    saving = false;
    if (!alive) return;
    // Deferred is saved as well: only the redraw is still on its way.
    if (outcome === "applied" || outcome === "no_op" || outcome === "deferred")
      essentials.closeEdit();
    else
      error =
        outcome === "rejected" && !isWebAddress(sent)
          ? m.essential_edit_invalid()
          : m.essential_edit_failed();
  }
</script>

<dialog
  bind:this={dialog}
  class="essential-edit"
  aria-labelledby={`${uid}-title`}
  onclose={() => {
    if (alive && !dialog?.open) essentials.closeEdit();
  }}
  oncancel={(event) => {
    event.preventDefault();
    essentials.closeEdit();
  }}
  onclick={(event) => {
    if (event.target === dialog) essentials.closeEdit();
  }}
>
  <form novalidate onsubmit={save}>
    <h2 id={`${uid}-title`}>{m.essential_edit_title()}</h2>
    <Field label={m.essential_edit_name()} hint={m.essential_edit_name_help()} bind:value={name} />
    <Field
      label={m.essential_edit_address()}
      hint={m.essential_edit_address_help()}
      {error}
      bind:value={url}
      inputmode="url"
      spellcheck="false"
      autocomplete="off"
      oninput={() => (error = "")}
    />
    <footer>
      <span class="current">
        <Button
          variant="ghost"
          disabled={!current || current === url}
          onclick={() => {
            url = current;
            error = "";
          }}>{m.essential_edit_current()}</Button
        >
      </span>
      <Button onclick={() => essentials.closeEdit()}>{m.action_cancel()}</Button>
      <Button type="submit" variant="primary">{m.profiles_save()}</Button>
    </footer>
  </form>
</dialog>

<style>
  .essential-edit {
    box-sizing: border-box;
    inline-size: min(480px, calc(100vw - 48px));
    max-block-size: calc(100vh - 48px);
    margin: auto;
    padding: 26px;
    overflow-y: auto;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-card);
    color: var(--color-text);
    background: var(--color-raised);
    box-shadow: var(--shadow-overlay);
  }

  .essential-edit[open] {
    animation: interface-fade var(--motion-base) var(--ease-out);
  }

  form {
    display: grid;
    gap: 18px;
  }

  h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 550;
    line-height: 1.3;
    letter-spacing: -0.02em;
  }

  /* Two lines are always kept, so a message never moves what follows. */
  .essential-edit :global(.ui-help) {
    min-block-size: 3.2em;
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  .current {
    margin-inline-end: auto;
  }

  @media (prefers-reduced-motion: reduce) {
    .essential-edit[open] {
      animation: none;
    }
  }
</style>
