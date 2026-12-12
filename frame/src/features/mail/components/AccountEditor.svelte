<!--
  One account's name, colour, signature (plain text, Markdown or HTML with a
  live preview, T-699) and aliases, its place in the list, and removing it
  after a confirmation.
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { MailAccountV1, MailSignatureFormatV1 } from "$shared/ipc/bindings";
  import { defaultDisplayName } from "$domain/account-setup";
  import { passwordRequest, type MailFailure, type MailStore } from "$domain/mail";
  import { SignInAgain } from "$features/accounts";
  import Button from "$shared/ui/Button";
  import ColorWell from "$shared/ui/ColorWell";
  import Field from "$shared/ui/Field";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import TextArea from "$shared/ui/TextArea";
  import { reasonText } from "../lib/text";

  let {
    store,
    account,
    index,
    count,
  }: { store: MailStore; account: MailAccountV1; index: number; count: number } = $props();
  let moving = $state(false);

  async function move(step: -1 | 1) {
    moving = true;
    await store.moveAccount(account.id, step);
    moving = false;
  }

  // The form starts from the account and is the person's own until saved.
  const fallbackName = $derived(defaultDisplayName(account.email));
  // svelte-ignore state_referenced_locally
  const initialName =
    account.display_name.trim().toLowerCase() === account.email.trim().toLowerCase()
      ? ""
      : account.display_name;
  let name = $state(initialName);
  // svelte-ignore state_referenced_locally
  let colour = $state(account.colour);
  // svelte-ignore state_referenced_locally
  let signature = $state(account.signature);
  // svelte-ignore state_referenced_locally
  let signatureFormat = $state<MailSignatureFormatV1>(account.signature_format ?? "plain");
  // svelte-ignore state_referenced_locally
  let aliases = $state((account.aliases ?? []).join("\n"));
  let removing = $state(false);
  let saving = $state(false);
  let saved = $state(false);
  let removingNow = $state(false);

  const aliasList = $derived(
    aliases
      .split(/[\n,;]/u)
      .map((a) => a.trim())
      .filter(Boolean),
  );

  const dirty = $derived(
    name !== initialName ||
      colour !== account.colour ||
      signature !== account.signature ||
      signatureFormat !== (account.signature_format ?? "plain") ||
      aliasList.join("\n") !== (account.aliases ?? []).join("\n"),
  );

  async function save() {
    saving = true;
    saved = false;
    const ok = await store.updateAccount({
      id: account.id,
      display_name: name.trim() || fallbackName,
      email: account.email,
      imap: account.imap,
      smtp: account.smtp,
      username: account.username,
      colour,
      signature,
      save_sent_copy: account.save_sent_copy,
      password: null,
      aliases: aliasList,
      signature_format: signatureFormat,
    });
    saving = false;
    saved = ok;
  }

  const formats = $derived([
    { value: "plain", label: m.mail_compose_format_plain() },
    { value: "markdown", label: m.mail_compose_format_markdown() },
    { value: "html", label: m.mail_settings_signature_html() },
  ]);
  // The renderer (Markdown, HTML cleaning) loads with the first editor shown.
  let render = $state.raw<
    ((account: Pick<MailAccountV1, "signature" | "signature_format">) => string) | null
  >(null);
  $effect(() => {
    void import("../lib/rich/signature").then((module) => (render = module.signatureHtml));
  });
  const preview = $derived(render ? render({ signature, signature_format: signatureFormat }) : "");

  function showPreview(node: HTMLElement, html: string) {
    // Cleaned or built from escaped tokens by lib/rich/signature.
    node.innerHTML = html;
    return {
      update(next: string) {
        node.innerHTML = next;
      },
    };
  }

  async function remove() {
    removingNow = true;
    const ok = await store.removeAccount(account.id);
    removingNow = false;
    if (ok) removing = false;
  }

  // Signing in (T-779): an OAuth account signs in again with its provider; a
  // password account takes a new password, which is handed over and cleared
  // whatever the answer. Nothing says "saved" before native code does.
  let changingPassword = $state(false);
  let newPassword = $state("");
  let savingPassword = $state(false);
  let passwordState = $state<"idle" | "saved" | MailFailure>("idle");
  let passwordBox = $state<HTMLElement | undefined>();

  function openPassword() {
    changingPassword = true;
    passwordState = "idle";
    void tick().then(() => {
      passwordBox?.scrollIntoView({ block: "nearest" });
      passwordBox?.querySelector<HTMLInputElement>("input")?.focus();
    });
  }

  function closePassword() {
    changingPassword = false;
    newPassword = "";
  }

  // Mail's "Sign in again" on this password account asked for the field.
  $effect(() => {
    if (passwordRequest.current() !== account.id || account.oauth) return;
    if (passwordRequest.take(account.id)) untrack(openPassword);
  });

  async function savePassword() {
    const password = newPassword;
    newPassword = "";
    if (!password) return;
    savingPassword = true;
    passwordState = "idle";
    const outcome = await store.changeAccount({
      id: account.id,
      display_name: account.display_name,
      email: account.email,
      imap: account.imap,
      smtp: account.smtp,
      username: account.username,
      colour: account.colour,
      signature: account.signature,
      save_sent_copy: account.save_sent_copy,
      password,
    });
    savingPassword = false;
    passwordState = outcome.ok ? "saved" : outcome.error;
    if (outcome.ok) changingPassword = false;
  }
</script>

<li class="account">
  <div class="head">
    <h3>{account.email}</h3>
    {#if account.sign_in_failed}
      <p class="signin" role="status">{m.mail_sign_in_failed()}</p>
    {/if}
    <div class="bar" role="group" aria-label={m.mail_settings_order({ email: account.email })}>
      <Button
        size="compact"
        disabled={index === 0 || moving}
        aria-label={m.mail_settings_move_up_for({ email: account.email })}
        onclick={() => void move(-1)}>{m.mail_settings_move_up()}</Button
      >
      <Button
        size="compact"
        disabled={index === count - 1 || moving}
        aria-label={m.mail_settings_move_down_for({ email: account.email })}
        onclick={() => void move(1)}>{m.mail_settings_move_down()}</Button
      >
    </div>
  </div>
  <div
    class="sign-in"
    role="group"
    aria-label={m.mail_settings_sign_in({ email: account.email })}
    bind:this={passwordBox}
  >
    {#if account.oauth}
      <SignInAgain
        mail={account}
        name={account.email}
        onsignedin={(outcome) => {
          if (outcome.mail) store.accountRenewed(outcome.mail);
        }}
      />
    {:else if changingPassword}
      <form
        class="password"
        onsubmit={(event) => {
          event.preventDefault();
          void savePassword();
        }}
      >
        <Field
          label={m.mail_settings_password_new()}
          type="password"
          autocomplete="new-password"
          disabled={savingPassword}
          bind:value={newPassword}
          onkeydown={(event) => {
            if (event.key === "Escape") closePassword();
          }}
        />
        <div class="bar">
          <Button
            type="submit"
            variant="primary"
            pending={savingPassword}
            disabled={newPassword.length === 0}>{m.mail_settings_password_save()}</Button
          >
          <Button disabled={savingPassword} onclick={closePassword}
            >{m.mail_settings_cancel()}</Button
          >
        </div>
      </form>
    {:else}
      <div class="bar">
        <Button onclick={openPassword}>{m.mail_settings_password_change()}</Button>
      </div>
    {/if}
    {#if passwordState === "saved"}
      <p class="muted" role="status">{m.mail_settings_password_saved()}</p>
    {:else if passwordState !== "idle"}
      <p class="bad" role="alert">
        {m.mail_notice_failed({ reason: reasonText(passwordState) })}
      </p>
    {/if}
  </div>
  <div class="grid">
    <Field label={m.mail_settings_name()} placeholder={fallbackName} bind:value={name} />
    <div class="colour-field">
      <span class="colour-label">{m.mail_settings_colour()}</span>
      <ColorWell
        label={m.mail_settings_colour()}
        hexLabel={m.mail_settings_colour_hex()}
        invalidLabel={m.mail_settings_colour_invalid()}
        value={colour}
        onchange={(next) => (colour = next)}
      />
    </div>
  </div>
  <div class="signature">
    <TextArea
      label={m.mail_settings_signature()}
      rows={signatureFormat === "plain" ? 3 : 5}
      bind:value={signature}
    />
    <SegmentedControl
      label={m.mail_settings_signature_format({ email: account.email })}
      size="compact"
      options={formats}
      value={signatureFormat}
      onchange={(value) => (signatureFormat = value as MailSignatureFormatV1)}
    />
    {#if signature.trim()}
      <div
        class="signature-preview"
        role="document"
        aria-label={m.mail_settings_signature_preview()}
        use:showPreview={preview}
      ></div>
    {/if}
  </div>
  <TextArea
    label={m.mail_settings_aliases()}
    hint={m.mail_settings_aliases_hint()}
    rows={2}
    bind:value={aliases}
  />
  <div class="bar">
    <Button variant="primary" disabled={!dirty} pending={saving} onclick={() => void save()}>
      {m.mail_settings_save()}
    </Button>
    <Button variant="danger" onclick={() => (removing = true)}>{m.mail_settings_remove()}</Button>
    {#if saved && !dirty}<span class="muted" role="status">{m.mail_settings_saved()}</span>{/if}
  </div>
  {#if removing}
    <div class="confirm" role="alertdialog" aria-label={m.mail_settings_remove()}>
      <p>{m.mail_settings_remove_confirm({ email: account.email })}</p>
      <div class="bar">
        <Button variant="danger" pending={removingNow} onclick={() => void remove()}>
          {m.mail_settings_remove_yes()}
        </Button>
        <Button disabled={removingNow} onclick={() => (removing = false)}
          >{m.mail_settings_cancel()}</Button
        >
      </div>
    </div>
  {/if}
</li>

<style>
  .account {
    display: grid;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    list-style: none;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .signin {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  h3 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    align-items: end;
    gap: 12px;
  }

  .colour-field {
    display: grid;
    gap: 6px;
    min-inline-size: 0;
  }

  .signature {
    display: grid;
    gap: 8px;
    justify-items: start;
  }

  .signature > :global(.ui-field) {
    justify-self: stretch;
  }

  .signature-preview {
    justify-self: stretch;
    max-height: 160px;
    overflow: auto;
    padding: 8px 12px;
    border-radius: var(--radius-control);
    background: var(--color-surface);
    color: var(--color-text);
    font-size: var(--text-body);
    overflow-wrap: anywhere;
  }

  .signature-preview :global(img) {
    max-width: 100%;
    height: auto;
  }

  .colour-label {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .colour-field > :global(:last-child) {
    min-block-size: var(--field-height);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .confirm {
    display: grid;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-control);
    background: var(--color-fill);
  }

  .confirm p {
    margin: 0;
    font-size: var(--text-body);
    line-height: 1.5;
  }

  .muted {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .sign-in {
    display: grid;
    gap: 8px;
    min-inline-size: 0;
    scroll-margin-block: 16px;
  }

  .password {
    display: grid;
    gap: 8px;
    max-inline-size: 360px;
  }

  .sign-in p {
    margin: 0;
  }

  .bad {
    color: var(--color-danger);
    font-size: var(--text-label);
  }
</style>
