<!--
  One account in Mail's settings, as its own section (T-791, DEC-086).

  The header row is always there: a drag handle to change the order (with
  Move up and Move down in its menu for the keyboard, DEC-046), the account's
  colour, name, address and provider, a badge while its sign-in failed, and
  the chevron. The whole row opens and closes the section; sections start
  closed and stay as left for the session (ASM-015).

  Inside, the settings are grouped: Name and colour; Signature (plain text,
  Markdown or HTML with a live preview, T-699) with its format switch beside
  the group's heading, or right above the box where both do not fit one row;
  Other addresses; Sign-in (the shared Sign in again block, locked while the
  sign-in is valid as in DEC-085, or Change password for a password account,
  T-779, whose field keeps its show/hide toggle, DEC-040). The footer keeps
  Remove account at the start, apart from Save changes at the end; removing
  asks first, over the footer, so nothing above moves.
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import ArrowDown01Icon from "@hugeicons/core-free-icons/ArrowDown01Icon";
  import DragDropVerticalIcon from "@hugeicons/core-free-icons/DragDropVerticalIcon";
  import MoreHorizontalIcon from "@hugeicons/core-free-icons/MoreHorizontalIcon";
  import * as m from "$shared/i18n/messages";
  import type { MailAccountV1, MailSignatureFormatV1 } from "$shared/ipc/bindings";
  import { defaultDisplayName } from "$domain/account-setup";
  import { passwordRequest, type MailFailure, type MailStore } from "$domain/mail";
  import { SignInAgain, type RetryResult } from "$features/accounts";
  import Badge from "$shared/ui/Badge";
  import Button from "$shared/ui/Button";
  import SwatchPicker from "$shared/ui/SwatchPicker";
  import { colours } from "$domain/colours";
  import Disclosure from "$shared/ui/Disclosure";
  import Field from "$shared/ui/Field";
  import Icon from "$shared/ui/Icon";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import TextArea from "$shared/ui/TextArea";
  import { tooltip } from "$shared/ui/Tooltip";
  import { accountSections } from "../lib/settings-sections.svelte";
  import { reasonText } from "../lib/text";

  let {
    store,
    account,
    index,
    count,
    dragging = false,
    dropTarget = false,
    ondragstart,
  }: {
    store: MailStore;
    account: MailAccountV1;
    index: number;
    count: number;
    /** This section is being carried to a new place. */
    dragging?: boolean;
    /** A carried section would land here. */
    dropTarget?: boolean;
    /** The drag handle was pressed; the list follows the pointer. */
    ondragstart?: (event: PointerEvent) => void;
  } = $props();

  const uid = $props.id();
  const bodyId = `${uid}-body`;
  const open = $derived(accountSections.isOpen(account.id));

  const title = $derived(account.display_name.trim() || account.email);
  const provider = $derived(
    account.oauth?.provider === "google"
      ? m.accounts_kind_google()
      : account.oauth?.provider === "microsoft"
        ? m.accounts_kind_microsoft()
        : m.accounts_kind_imap(),
  );
  const meta = $derived(
    title.toLowerCase() === account.email.toLowerCase()
      ? provider
      : `${account.email} · ${provider}`,
  );

  let moving = $state(false);
  let orderBox = $state<HTMLElement | undefined>();

  async function move(step: -1 | 1) {
    moving = true;
    await store.moveAccount(account.id, step);
    moving = false;
    // The menu hands the focus to its trigger as it closes, but moving a
    // section takes it out of the list for a moment, and the focus with it:
    // the trigger takes it back unless the person put it somewhere else.
    await tick();
    const active = document.activeElement;
    if (active === null || active === document.body) {
      orderBox?.querySelector<HTMLButtonElement>(".order-trigger")?.focus();
    }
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
  let keepButton = $state<HTMLButtonElement | undefined>();
  let removeButton = $state<HTMLButtonElement | undefined>();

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

  // Removing asks first; the question covers the footer and takes the focus,
  // and keeping the account gives the focus back to Remove account.
  async function askRemove() {
    removing = true;
    await tick();
    keepButton?.focus();
  }

  async function keep() {
    removing = false;
    await tick();
    removeButton?.focus();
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

  // Mail's "Sign in again" on this password account asked for the field: the
  // section opens with it.
  $effect(() => {
    if (passwordRequest.current() !== account.id || account.oauth) return;
    if (passwordRequest.take(account.id)) {
      untrack(() => {
        accountSections.set(account.id, true);
        openPassword();
      });
    }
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

  /** "Try again": the server is asked once more with what is stored. */
  async function retrySignIn(): Promise<RetryResult> {
    const outcome = await store.retrySignIn(account.id);
    return outcome.ok ? { ok: true } : { ok: false, reason: reasonText(outcome.error) };
  }
</script>

<li
  class="account"
  data-account-id={account.id}
  class:dragging
  class:drop-target={dropTarget}
  class:open
>
  <div class="header">
    {#if count > 1}
      <!-- Pointer only; the menu beside the chevron moves it by keyboard. -->
      <span
        class="handle"
        role="presentation"
        aria-hidden="true"
        onpointerdown={(event) => ondragstart?.(event)}
        use:tooltip={{ label: m.mail_settings_drag() }}
      >
        <Icon icon={DragDropVerticalIcon} size={16} />
      </span>
    {/if}
    <h3 class="title">
      <!-- Its hit area covers the whole row (see .toggle::after). -->
      <button
        type="button"
        class="toggle"
        aria-expanded={open}
        aria-controls={bodyId}
        onclick={() => accountSections.toggle(account.id)}
      >
        <span class="dot" style:background={account.colour} aria-hidden="true"></span>
        <span class="who">
          <span class="name">{title}</span>
          <span class="meta">{meta}</span>
        </span>
        {#if account.sign_in_failed}
          <span class="badge"><Badge tone="danger" dot>{m.accounts_sign_in_failed()}</Badge></span>
        {/if}
      </button>
    </h3>
    {#if count > 1}
      <div class="order" bind:this={orderBox}>
        <Disclosure
          label={m.mail_settings_order({ email: account.email })}
          menu
          align="end"
          triggerClass="order-trigger"
          panelClass="order-menu"
        >
          {#snippet trigger()}<Icon icon={MoreHorizontalIcon} size={16} />{/snippet}
          <button
            type="button"
            role="menuitem"
            class="ui-menu-item order-item"
            disabled={index === 0 || moving}
            onclick={() => void move(-1)}>{m.mail_settings_move_up()}</button
          >
          <button
            type="button"
            role="menuitem"
            class="ui-menu-item order-item"
            disabled={index === count - 1 || moving}
            onclick={() => void move(1)}>{m.mail_settings_move_down()}</button
          >
        </Disclosure>
      </div>
    {/if}
    <span class="chevron" aria-hidden="true"><Icon icon={ArrowDown01Icon} size={16} /></span>
  </div>

  <div class="body" id={bodyId} hidden={!open}>
    <section class="group" aria-labelledby={`${uid}-identity`}>
      <div class="group-head"><h4 id={`${uid}-identity`}>{m.mail_settings_identity()}</h4></div>
      <div class="grid">
        <Field label={m.mail_settings_name()} placeholder={fallbackName} bind:value={name} />
        <div class="colour-field">
          <span class="colour-label">{m.mail_settings_colour()}</span>
          <SwatchPicker
            label={m.mail_settings_colour()}
            colours={colours.all()}
            value={colour}
            onpick={(next) => (colour = next)}
            onadd={(hex, name) => colours.addCustom(hex, name)}
          />
        </div>
      </div>
    </section>

    <section class="group signature" aria-labelledby={`${uid}-signature`}>
      <!-- The format belongs to the box below: it sits beside the box's
           heading, ending on the box's edge, at the controls' size. Where the
           two do not fit one row it moves to its own row right above the box,
           and the heading keeps one control's height as every other. -->
      <div class="signature-top">
        <div class="group-head"><h4 id={`${uid}-signature`}>{m.mail_settings_signature()}</h4></div>
        <div class="format">
          <SegmentedControl
            label={m.mail_settings_signature_format({ email: account.email })}
            size="compact"
            options={formats}
            value={signatureFormat}
            onchange={(value) => (signatureFormat = value as MailSignatureFormatV1)}
          />
        </div>
      </div>
      <TextArea label={m.mail_settings_signature()} labelHidden rows={4} bind:value={signature} />
      {#if signature.trim()}
        <div
          class="signature-preview"
          role="document"
          aria-label={m.mail_settings_signature_preview()}
          use:showPreview={preview}
        ></div>
      {/if}
    </section>

    <section class="group" aria-labelledby={`${uid}-aliases`}>
      <div class="group-head"><h4 id={`${uid}-aliases`}>{m.mail_settings_aliases()}</h4></div>
      <TextArea
        label={m.mail_settings_aliases()}
        labelHidden
        hint={m.mail_settings_aliases_hint()}
        rows={2}
        bind:value={aliases}
      />
    </section>

    <section class="group sign-in" aria-labelledby={`${uid}-sign-in`} bind:this={passwordBox}>
      <div class="group-head"><h4 id={`${uid}-sign-in`}>{m.accounts_sign_in_title()}</h4></div>
      <SignInAgain
        mail={account}
        name={account.email}
        failed={account.sign_in_failed}
        message={m.accounts_sign_in_failed()}
        passwordLabel={account.oauth ? undefined : m.mail_settings_password_change()}
        onpassword={account.oauth ? undefined : openPassword}
        onretry={retrySignIn}
        onsignedin={(outcome) => {
          if (outcome.mail) store.accountRenewed(outcome.mail);
        }}
      />
      {#if !account.oauth && changingPassword}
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
              size="compact"
              variant="primary"
              pending={savingPassword}
              disabled={newPassword.length === 0}>{m.mail_settings_password_save()}</Button
            >
            <Button size="compact" disabled={savingPassword} onclick={closePassword}
              >{m.mail_settings_cancel()}</Button
            >
          </div>
        </form>
      {/if}
      {#if passwordState === "saved"}
        <p class="note" role="status">{m.mail_settings_password_saved()}</p>
      {:else if passwordState !== "idle"}
        <p class="note bad" role="alert">
          {m.mail_notice_failed({ reason: reasonText(passwordState) })}
        </p>
      {/if}
    </section>

    <footer class="footer">
      <Button
        size="compact"
        variant="danger"
        bind:ref={removeButton}
        onclick={() => void askRemove()}>{m.mail_settings_remove()}</Button
      >
      <span class="end">
        {#if saved && !dirty}<span class="note" role="status">{m.mail_settings_saved()}</span>{/if}
        <Button
          size="compact"
          variant="primary"
          disabled={!dirty}
          pending={saving}
          onclick={() => void save()}
        >
          {m.mail_settings_save()}
        </Button>
      </span>
      {#if removing}
        <div
          class="confirm"
          role="alertdialog"
          aria-label={m.mail_settings_remove()}
          aria-describedby={`${uid}-remove-question`}
        >
          <p id={`${uid}-remove-question`}>
            {m.mail_settings_remove_confirm({ email: account.email })}
          </p>
          <div class="bar">
            <Button
              size="compact"
              variant="danger"
              pending={removingNow}
              onclick={() => void remove()}
            >
              {m.mail_settings_remove_yes()}
            </Button>
            <Button
              size="compact"
              bind:ref={keepButton}
              disabled={removingNow}
              onclick={() => void keep()}
              onkeydown={(event) => {
                if (event.key === "Escape") void keep();
              }}>{m.mail_settings_cancel()}</Button
            >
          </div>
        </div>
      {/if}
    </footer>
  </div>
</li>

<style>
  .account {
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    list-style: none;
    transition: opacity var(--motion-fast) var(--ease-out);
  }

  /* Carried: the section dims where it was and the place it would land is
     marked, as in the Mail sidebar. Nothing moves until it is dropped. */
  .account.dragging {
    opacity: 0.6;
  }

  .account.drop-target {
    outline: 1.5px solid var(--color-accent);
    background: var(--color-accent-soft);
  }

  /* One row, one height, open or closed: only the chevron turns. */
  .header {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    min-block-size: 56px;
    padding: 8px 12px;
    border-radius: calc(var(--radius-card) - 1px);
  }

  .account.open > .header {
    border-end-start-radius: 0;
    border-end-end-radius: 0;
    box-shadow: inset 0 -1px 0 var(--color-border);
  }

  .header:has(.toggle:hover) {
    background: var(--color-fill-hover);
  }

  .header:has(.toggle:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .title {
    display: flex;
    flex: 1 1 auto;
    min-inline-size: 0;
    margin: 0;
    font: inherit;
  }

  .toggle {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    gap: 10px;
    min-inline-size: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    cursor: default;
    outline: none;
  }

  /* The whole row opens and closes the section; the handle and the order
     menu sit above this layer and keep their own presses. */
  .toggle::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }

  .handle,
  .order {
    position: relative;
    z-index: 1;
  }

  /* An open order menu hangs over the next sections, their handles included. */
  .order:has(:global(.ui-disclosure-panel[data-open="true"])) {
    z-index: 3;
  }

  .handle {
    display: inline-grid;
    flex: none;
    place-items: center;
    inline-size: 20px;
    block-size: var(--control-height);
    margin-inline-start: -4px;
    color: var(--color-faint);
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .handle:hover {
    color: var(--color-muted);
  }

  .account.dragging .handle {
    cursor: grabbing;
  }

  .dot {
    flex: none;
    inline-size: 10px;
    block-size: 10px;
    border-radius: var(--radius-capsule);
  }

  .who {
    display: grid;
    flex: 1 1 auto;
    min-inline-size: 0;
  }

  .name {
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 18px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    display: inline-flex;
    flex: none;
  }

  .order :global(.order-trigger) {
    display: grid;
    place-items: center;
    inline-size: var(--control-height);
    block-size: var(--control-height);
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-muted);
    cursor: default;
    outline: none;
  }

  .order :global(.order-trigger:hover),
  .order :global(.order-trigger[data-state="open"]) {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .order :global(.order-trigger:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .order :global(.ui-disclosure-panel.order-menu) {
    inline-size: max-content;
    min-inline-size: 160px;
  }

  .order-item {
    inline-size: 100%;
    border: 0;
    background: transparent;
    font-family: inherit;
    text-align: start;
    white-space: nowrap;
  }

  .order-item:disabled {
    opacity: 0.45;
  }

  .order-item:focus-visible {
    background: var(--row-active);
  }

  .order-item:hover:not(:disabled) {
    background: var(--row-active);
  }

  /* Its turn paints it above the row's press layer: presses pass through it
     to the row, which it only decorates. */
  .chevron {
    display: inline-flex;
    flex: none;
    color: var(--color-muted);
    pointer-events: none;
    transition: transform var(--motion-fast) var(--ease-out);
  }

  .account:not(.open) .chevron {
    transform: rotate(-90deg);
  }

  .account:not(.open) .chevron:dir(rtl) {
    transform: rotate(90deg);
  }

  /* The open section shows its final size in the first frame; only its
     contents fade in. The sections below move by its height alone. */
  .body {
    position: relative;
    display: grid;
    gap: 20px;
    padding: 16px;
  }

  .body[hidden] {
    display: none;
  }

  .body > * {
    animation: section-in var(--motion-base) var(--ease-out) backwards;
  }

  @keyframes section-in {
    from {
      opacity: 0;
      translate: 0 -4px;
    }
  }

  .group {
    display: grid;
    gap: 8px;
    min-inline-size: 0;
  }

  /* Every group heading takes one control's height, so a heading with the
     format switch and one without line up the same. */
  .group-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-block-size: var(--control-height);
  }

  h4 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 600;
    line-height: 18px;
  }

  .signature-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
  }

  /* It stays on the box's end edge, on the heading's row or on its own. */
  .format {
    margin-inline-start: auto;
  }

  /* The switch at the controls' type size, as every button beside it. */
  .format :global(.segment) {
    font-size: var(--text-label);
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

  .colour-label {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .colour-field > :global(:last-child) {
    min-block-size: var(--field-height);
  }

  .signature-preview {
    max-height: 160px;
    overflow: auto;
    padding: 8px 14px;
    border-radius: var(--radius-control);
    background: var(--color-fill);
    color: var(--color-text);
    font-size: var(--text-body);
    overflow-wrap: anywhere;
  }

  .signature-preview :global(img) {
    max-width: 100%;
    height: auto;
  }

  .sign-in {
    scroll-margin-block: 16px;
  }

  .password {
    display: grid;
    gap: 8px;
    max-inline-size: 360px;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 16px;
  }

  .note.bad {
    color: var(--color-danger);
  }

  /* Remove at the start, Save at the end: the destructive action never sits
     beside the main one. */
  .footer {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-block-start: 16px;
    border-block-start: 1px solid var(--color-border);
  }

  .end {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    margin-inline-start: auto;
  }

  /* The question covers the footer from the card's bottom edge up, over what
     is above it, so nothing in the section moves while it is asked. */
  .confirm {
    position: absolute;
    inset-inline: -16px;
    inset-block-end: -16px;
    z-index: 2;
    display: grid;
    gap: 8px;
    padding: 12px 16px 16px;
    border-block-start: 1px solid var(--color-border);
    border-end-start-radius: calc(var(--radius-card) - 1px);
    border-end-end-radius: calc(var(--radius-card) - 1px);
    background: var(--color-raised);
    box-shadow: var(--shadow-card);
  }

  .confirm p {
    margin: 0;
    font-size: var(--text-body);
    line-height: 1.5;
  }

  @media (prefers-reduced-motion: reduce) {
    .account,
    .chevron {
      transition: none;
    }

    .body > * {
      animation: none;
    }
  }

  @media (forced-colors: active) {
    .account.drop-target {
      outline-color: Highlight;
    }
  }
</style>
