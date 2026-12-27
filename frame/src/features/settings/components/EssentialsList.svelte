<script lang="ts">
  // Fork (T-1306): the Essentials of the current space, listed in Settings,
  // Tabs. Edit opens the same Edit window as the right-click menu; Remove is the
  // menu's "Remove from Essentials"; Add asks native for an Essential at an
  // address. Native decides every change: a row changes only when the
  // projection shows it.
  import * as m from "$shared/i18n/messages";
  import { Globe02Icon } from "@hugeicons/core-free-icons";
  import { commands } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import FavIcon from "$shared/ui/FavIcon";
  import { favicons } from "$domain/favicons";
  import { essentials, tabs } from "$domain/tabs";

  // A private window keeps no Essentials, so it lists none and offers no Add.
  const isPrivate = $derived(tabs.profile()?.kind === "incognito");
  const items = $derived(isPrivate ? [] : essentials.list());

  let draft = $state("");
  // The one message at the field: a site that is already there, or a refusal.
  let note = $state("");
  let saving = $state(false);

  // Without a scheme, https:// goes in front; a typed scheme is kept so that
  // native can refuse it.
  function addressOf(text: string) {
    const value = text.trim();
    return /^[a-z][a-z\d+.-]*:\/\//iu.test(value) ? value : `https://${value}`;
  }

  function isKnown(address: string) {
    const href = URL.parse(address)?.href;
    return href !== undefined && items.some((item) => URL.parse(item.startUrl)?.href === href);
  }

  async function add() {
    if (!draft.trim()) return;
    const address = addressOf(draft);
    note = "";
    if (isKnown(address)) {
      note = m.essential_list_known();
      return;
    }
    saving = true;
    const { outcome } = await essentials.add(address);
    saving = false;
    if (outcome === "applied" || outcome === "no_op" || outcome === "deferred") {
      draft = "";
    } else if (outcome === "rejected") {
      note = m.essential_edit_invalid();
    } else {
      note = m.essential_list_failed();
    }
  }

  // Same command as "Remove from Essentials" in the tab's right-click menu.
  function remove(id: string) {
    void commands.tabMenuRun(id, "unkeep", null).catch(() => {});
  }
</script>

<div class="essentials" data-setting="tabs.essentials">
  <div class="copy">
    <h3>{m.essential_list_title()}</h3>
    <p>{m.essential_list_help()}</p>
  </div>
  {#if !isPrivate}
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void add();
      }}
    >
      <!-- The message's line is always kept, so it never moves the list below. -->
      <div class="add-field">
        <Field
          label={m.essential_list_add()}
          labelHidden
          placeholder={m.field_url()}
          bind:value={draft}
          autocomplete="off"
          inputmode="url"
          spellcheck={false}
          maxlength={2048}
          disabled={saving}
          error={note || undefined}
          oninput={() => (note = "")}
        />
      </div>
      <Button type="submit" disabled={!draft.trim() || saving}>{m.action_add()}</Button>
    </form>
  {/if}
  {#if items.length > 0}
    <ul aria-label={m.essential_list_title()}>
      {#each items as item (item.id)}
        {@const name = item.name || m.untitled_tab()}
        <li data-essential={item.id}>
          <FavIcon
            image={favicons.image(item.icon)}
            tone={favicons.tone(item.icon)}
            size={18}
            fallback={Globe02Icon}
          />
          <span class="text">
            <span class="name">{name}</span>
            <span class="site">{item.startUrl}</span>
          </span>
          <span class="actions">
            <Button
              variant="ghost"
              aria-label={m.essential_list_edit_named({ name })}
              onclick={() => essentials.openEdit(item.id)}
            >
              {m.action_edit()}
            </Button>
            <Button
              variant="ghost"
              aria-label={m.essential_list_remove_named({ name })}
              onclick={() => remove(item.id)}
            >
              {m.action_remove()}
            </Button>
          </span>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">{m.essential_list_empty()}</p>
  {/if}
</div>

<style>
  .essentials {
    display: grid;
    gap: 12px;
    padding: 14px 18px;
    border-block-start: 1px solid var(--color-border);
  }

  h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 19px;
  }

  p {
    margin: 2px 0 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  form {
    display: flex;
    align-items: start;
    gap: 8px;
  }

  /* The field and its message line: room for the field, a message of up to
     two lines, and nothing that changes size when a message comes or goes. */
  .add-field {
    flex: 1;
    min-width: 0;
    min-block-size: calc(var(--field-height) + 6px + var(--text-label) * 3.2);
  }

  ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-block-size: 36px;
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .name,
  .site {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .name {
    color: var(--color-text);
    font-size: var(--text-body);
  }

  .site {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    flex-shrink: 0;
    gap: 4px;
  }

  .empty {
    margin: 0;
  }
</style>
