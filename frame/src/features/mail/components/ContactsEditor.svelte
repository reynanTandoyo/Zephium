<!--
  Contacts saved by hand (T-703): a name and an address each. Rust stores the
  list and suggests these first while a recipient is typed, before addresses
  learned from mail. A saved list is shown as saved only after Rust accepted it.
-->
<script lang="ts">
  import { onDestroy } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { MailAddressBook, MAX_CONTACT_NAME, MAX_CONTACTS } from "$domain/mail";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import { reasonText } from "../lib/text";

  const book = new MailAddressBook();
  let query = $state("");

  onDestroy(() => book.dispose());
  void book.load();

  const busy = $derived(book.state === "loading" || book.state === "saving");
  const shown = $derived.by(() => {
    const wanted = query.trim().toLowerCase();
    if (!wanted) return book.contacts;
    return book.contacts.filter(
      (contact) =>
        contact.email.toLowerCase().includes(wanted) || contact.name.toLowerCase().includes(wanted),
    );
  });

  function problemText(key: number) {
    switch (book.problemOf(key)) {
      case "bad_email":
        return m.mail_contacts_problem_email();
      case "name_too_long":
        return m.mail_contacts_problem_name({ max: MAX_CONTACT_NAME });
      case "duplicate":
        return m.mail_contacts_problem_duplicate();
      default:
        return undefined;
    }
  }
</script>

<section class="contacts" aria-labelledby="mail-contacts-title">
  <h3 id="mail-contacts-title">{m.mail_contacts_title()}</h3>
  <p class="muted">{m.mail_contacts_hint()}</p>

  {#if book.state === "failed"}
    <div class="bad" role="alert">
      <p>{m.mail_contacts_load_failed({ reason: reasonText(book.failure ?? "internal") })}</p>
      <Button onclick={() => void book.load()}>{m.mail_retry()}</Button>
    </div>
  {:else if book.state === "loading"}
    <p class="muted" role="status">{m.mail_loading()}</p>
  {:else}
    <div class="bar">
      <Button disabled={book.full || busy} onclick={() => book.add()}
        >{m.mail_contacts_add()}</Button
      >
      {#if book.contacts.length > 5}
        <Field
          label={m.mail_contacts_find()}
          labelHidden
          placeholder={m.mail_contacts_find()}
          spellcheck={false}
          autocomplete="off"
          value={query}
          oninput={(event) => (query = event.currentTarget.value)}
        />
      {/if}
    </div>
    {#if !book.contacts.length}<p class="muted">{m.mail_contacts_empty()}</p>{/if}
    <ul aria-label={m.mail_contacts_title()}>
      {#each shown as contact (contact.key)}
        {@const problem = contact.email.length > 0 ? problemText(contact.key) : undefined}
        <li>
          <Field
            label={m.mail_contacts_name()}
            labelHidden
            placeholder={m.mail_contacts_name()}
            maxlength={MAX_CONTACT_NAME}
            autocomplete="off"
            value={contact.name}
            oninput={(event) => book.update(contact.key, { name: event.currentTarget.value })}
            disabled={busy}
          />
          <Field
            label={m.mail_contacts_email()}
            labelHidden
            placeholder={m.mail_contacts_email()}
            type="email"
            spellcheck={false}
            autocomplete="off"
            value={contact.email}
            error={problem}
            oninput={(event) => book.update(contact.key, { email: event.currentTarget.value })}
            disabled={busy}
          />
          <Button
            size="compact"
            variant="danger"
            disabled={busy}
            aria-label={m.mail_contacts_remove({ email: contact.email || "…" })}
            onclick={() => book.remove(contact.key)}>{m.mail_rule_remove_short()}</Button
          >
        </li>
      {/each}
    </ul>
    <div class="bar">
      <Button
        variant="primary"
        pending={book.state === "saving"}
        disabled={busy || !book.valid}
        onclick={() => void book.save()}>{m.mail_contacts_save()}</Button
      >
      {#if book.full}<span class="muted">{m.mail_contacts_full({ max: MAX_CONTACTS })}</span>{/if}
      {#if book.saved}<span class="muted" role="status">{m.mail_settings_saved()}</span>{/if}
    </div>
    {#if book.failure}
      <p class="bad" role="alert">
        {m.mail_contacts_save_failed({ reason: reasonText(book.failure) })}
      </p>
    {/if}
  {/if}
</section>

<style>
  .contacts {
    display: grid;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
  }

  h3 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
  }

  p {
    margin: 0;
  }

  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) auto;
    align-items: start;
    gap: 8px;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .muted {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .bad {
    color: var(--color-danger);
    font-size: var(--text-body);
  }
</style>
