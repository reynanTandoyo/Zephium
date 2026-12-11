<!--
  Fork-owned (T-746, DEC-077): the panel the filter button at the right end
  of the Mail search bar opens. It narrows a search by sender, recipients,
  subject, words in the body, a date range, attachments, unread and flagged,
  and says where to look. It floats under the search bar, so the bar and the
  list do not move when it opens (DEC-022). Its choices are a draft until
  Search; Clear filters empties them and searches again.
-->
<script lang="ts">
  import { tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Checkbox from "$shared/ui/Checkbox";
  import DateField from "$shared/ui/DateField";
  import Field from "$shared/ui/Field";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import {
    ALL_INBOXES,
    type MailSearchFilter,
    type MailSearchScope,
    type MailStore,
  } from "$domain/mail";
  import { dateFieldProps } from "$domain/time";

  let {
    store,
    onclose,
  }: {
    store: MailStore;
    /** Called when the panel is done; focus goes back to its button. */
    onclose: () => void;
  } = $props();

  // The panel starts from what is in force and changes nothing until Search.
  let draft = $state<MailSearchFilter>({ ...store.searchFilter });
  let scope = $state<MailSearchScope>(store.searchScope());
  let panel = $state<HTMLElement | undefined>();

  const inAccount = $derived(store.selection.account !== ALL_INBOXES);
  const scopes = $derived([
    { value: "folder", label: m.mail_search_filter_scope_folder() },
    {
      value: "account",
      label: m.mail_search_filter_scope_account(),
      disabled: !inAccount,
    },
    { value: "all", label: m.mail_search_filter_scope_all() },
  ]);
  const backwards = $derived(
    Boolean(draft.after && draft.before && draft.after > draft.before),
  );

  $effect(() => {
    void tick().then(() => panel?.querySelector<HTMLInputElement>("input")?.focus());
  });

  function apply(event?: Event) {
    event?.preventDefault();
    if (backwards) return;
    void store.applySearchFilter(draft, scope);
    onclose();
  }

  function clear() {
    void store.clearSearchFilter();
    onclose();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.isComposing || event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }
</script>

<div
  class="filter-panel"
  role="dialog"
  aria-label={m.mail_search_filter()}
  bind:this={panel}
  onkeydown={keydown}
>
  <form onsubmit={apply}>
    <div class="grid">
      <Field
        label={m.mail_search_filter_from()}
        bind:value={draft.from}
        autocomplete="off"
      />
      <Field label={m.mail_search_filter_to()} bind:value={draft.to} autocomplete="off" />
      <Field
        label={m.mail_search_filter_subject()}
        bind:value={draft.subject}
        autocomplete="off"
      />
      <Field label={m.mail_search_filter_body()} bind:value={draft.body} autocomplete="off" />
      <DateField
        label={m.mail_search_filter_after()}
        {...dateFieldProps()}
        bind:value={draft.after}
      />
      <DateField
        label={m.mail_search_filter_before()}
        {...dateFieldProps()}
        bind:value={draft.before}
        error={backwards ? m.calendar_error_range() : undefined}
      />
    </div>
    <div class="checks">
      <Checkbox
        label={m.mail_search_filter_attachments()}
        checked={draft.attachments}
        onchange={(checked) => (draft.attachments = checked)}
      />
      <Checkbox
        label={m.mail_search_filter_unread()}
        checked={draft.unread}
        onchange={(checked) => (draft.unread = checked)}
      />
      <Checkbox
        label={m.mail_search_filter_flagged()}
        checked={draft.flagged}
        onchange={(checked) => (draft.flagged = checked)}
      />
    </div>
    <div class="where">
      <span class="where-label">{m.mail_search_filter_where()}</span>
      <SegmentedControl
        label={m.mail_search_filter_where()}
        size="compact"
        full
        options={scopes}
        value={scope}
        onchange={(value) => (scope = value as MailSearchScope)}
      />
    </div>
    <div class="actions">
      <Button variant="ghost" size="compact" type="button" onclick={clear}
        >{m.mail_search_filter_clear()}</Button
      >
      <Button variant="primary" size="compact" type="submit" disabled={backwards}
        >{m.mail_search_filter_apply()}</Button
      >
    </div>
  </form>
</div>

<style>
  .filter-panel {
    position: absolute;
    z-index: 30;
    inset-block-start: calc(100% + 6px);
    inset-inline: 0;
    box-sizing: border-box;
    padding: 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-menu);
    background: var(--color-float);
    box-shadow: var(--shadow-menu);
  }

  form {
    display: grid;
    gap: 12px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(132px, 1fr));
    gap: 8px;
  }

  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
  }

  .where {
    display: grid;
    gap: 6px;
  }

  .where-label {
    font-size: var(--text-label);
    font-weight: 500;
    color: var(--color-muted);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
</style>
