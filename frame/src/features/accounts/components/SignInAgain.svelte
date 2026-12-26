<!--
  The sign-in of an account and its ways out (T-779, DEC-081), in one block
  that Mail's folder list, Calendar's list, Settings > Accounts (T-790) and
  Settings > Mail (T-791) share, so they look and act the same (T-789).

  One status line, then one row of actions on the same start edge: the
  primary "Sign in again" (a Google or Microsoft account signs in with its
  provider and renews the calendar or mailbox of the same sign-in; a password
  account asks for its password through `onpassword`) and the secondary
  "Try again", which becomes "Cancel sign-in" in the same cell while the
  browser waits. Every status text takes the same cell, so a change of state
  swaps the words and never moves what follows (DEC-022). In a narrow column
  (the sidebars) the secondary action shows its glyph alone, so both actions
  keep one row in every language; its name and tooltip stay.

  `failed` is what native code reports. While the sign-in is valid, "Sign in
  again" is locked and the status line says why (DEC-085); a password account
  given `passwordLabel` ("Change password") keeps its button. Nothing is shown
  as fixed before native code says so; a refusal shows its reason in the
  status cell.
-->
<script lang="ts" module>
  /** What a retry found: the server accepted, or why it did not. */
  export type RetryResult = { ok: true } | { ok: false; reason: string };
</script>

<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import Alert02Icon from "@hugeicons/core-free-icons/Alert02Icon";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import Clock01Icon from "@hugeicons/core-free-icons/Clock01Icon";
  import Refresh01Icon from "@hugeicons/core-free-icons/Refresh01Icon";
  import Tick02Icon from "@hugeicons/core-free-icons/Tick02Icon";
  import * as m from "$shared/i18n/messages";
  import type { CalendarAccountV1, MailAccountV1 } from "$shared/ipc/bindings";
  import {
    canSignInAgain,
    cancelSignInAgain,
    signInAgain,
    signingInAgain,
    withPartner,
    type SignInAgainFailure,
    type SignInAgainOutcome,
  } from "$domain/accounts";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { tooltip } from "$shared/ui/Tooltip";
  import { calendarReasonText, oauthReasonText, reasonText } from "../lib/text";

  let {
    mail = null,
    calendar = null,
    name,
    message = null,
    failed = true,
    partner = true,
    passwordLabel,
    onretry,
    onpassword,
    onsignedin,
    trailing,
    row = false,
  }: {
    mail?: MailAccountV1 | null;
    calendar?: CalendarAccountV1 | null;
    /** The account's name, for the buttons' accessible names. */
    name: string;
    /** The status line while the sign-in failed; `null` shows none. */
    message?: string | null;
    /** Native code reports that the sign-in failed (mail or calendar). */
    failed?: boolean;
    /** Renew the other half of the same sign-in as well. */
    partner?: boolean;
    /**
     * A password account's button label ("Change password"). Given, the
     * button stays usable while the sign-in is valid.
     */
    passwordLabel?: string;
    /** "Try again": read the account again without changing it. */
    onretry?: () => Promise<RetryResult>;
    /** A password account: open the place where the password is typed. */
    onpassword?: () => void;
    /** Native code stored the new sign-in. */
    onsignedin?: (outcome: Extract<SignInAgainOutcome, { ok: true }>) => void;
    /** Further actions at the end of the action row, such as Remove. */
    trailing?: Snippet;
    /** One line in the shape of a sidebar's row (T-1251), for Mail and Calendar. */
    row?: boolean;
  } = $props();

  const uid = $props.id();
  const oauth = $derived(canSignInAgain({ mail, calendar }));
  const ids = $derived([mail?.id, calendar?.id].filter((id): id is string => !!id));
  let starting = $state(false);
  let retrying = $state(false);
  let problem = $state<string | null>(null);
  let done = $state(false);
  // A sign-in started before this view was mounted (the page was left for the
  // provider's tab) still shows as waiting.
  const waiting = $derived(starting || ids.some((id) => signingInAgain(id)));

  // A new failure after a finished sign-in is news: it replaces "Signed in again".
  let wasFailed = $state(false);
  $effect.pre(() => {
    const now = failed;
    if (now && !untrack(() => wasFailed)) done = false;
    wasFailed = now;
  });

  const showPassword = $derived(!oauth && onpassword !== undefined);
  const changesPassword = $derived(showPassword && passwordLabel !== undefined);
  // Locked while the sign-in is valid (DEC-085); a new password may always be typed.
  const locked = $derived(!failed && !changesPassword);
  const phase = $derived(
    problem !== null
      ? "problem"
      : waiting
        ? "waiting"
        : retrying
          ? "retrying"
          : done
            ? "done"
            : failed
              ? "failed"
              : "current",
  );

  function failureText(failure: SignInAgainFailure): string {
    switch (failure.side) {
      case "sign_in":
        return m.mail_oauth_failed({ reason: oauthReasonText(failure.error) });
      case "mail":
        return reasonText(failure.error);
      case "calendar":
        return calendarReasonText(failure.error);
      case "mismatch":
        return m.accounts_sign_in_other_address({
          signedIn: failure.signedIn,
          expected: failure.expected,
        });
    }
  }

  async function signIn() {
    if (locked) return;
    problem = null;
    done = false;
    if (!oauth) {
      onpassword?.();
      return;
    }
    if (waiting) return;
    starting = true;
    try {
      const target = partner ? await withPartner({ mail, calendar }) : { mail, calendar };
      const outcome = await signInAgain(target);
      if (outcome.ok === "aborted" || outcome.ok === "cancelled") return;
      if (!outcome.ok) {
        problem = failureText(outcome.failure);
        return;
      }
      done = true;
      onsignedin?.(outcome);
    } finally {
      starting = false;
    }
  }

  async function retry() {
    if (!onretry || retrying || waiting) return;
    problem = null;
    done = false;
    retrying = true;
    try {
      const result = await onretry();
      if (!result.ok) problem = result.reason;
    } finally {
      retrying = false;
    }
  }
</script>

{#if row}
  {@const canSignIn = (oauth || showPassword) && !locked}
  {@const idle = phase === "failed" || phase === "problem"}
  {@const words =
    phase === "waiting"
      ? m.mail_oauth_signing_in()
      : phase === "retrying"
        ? m.mail_loading()
        : idle
          ? canSignIn
            ? m.accounts_sign_in_again()
            : (message ?? "")
          : m.accounts_signed_in_again()}
  <div class="sign-in-again" role="group" aria-label={name}>
    <!-- One row the size of the rows below it: its words and its end change
         with the state, nothing around it moves (DEC-022). -->
    <div class="line" data-phase={phase}>
      <button
        type="button"
        class="main"
        disabled={!canSignIn || waiting || retrying}
        aria-label={idle && canSignIn ? m.accounts_sign_in_again_for({ name }) : undefined}
        aria-describedby={`${uid}-status`}
        onclick={() => void signIn()}
        use:tooltip={{ label: message ?? words }}
      >
        <span class="state" aria-hidden="true"
          ><Icon
            icon={idle
              ? Alert02Icon
              : phase === "waiting" || phase === "retrying"
                ? Clock01Icon
                : Tick02Icon}
            size={16}
          /></span
        ><span class="words">{words}</span>
      </button>
      {#if waiting && oauth}
        <IconButton
          icon={Cancel01Icon}
          label={m.mail_oauth_cancel()}
          size={14}
          buttonSize={26}
          onclick={cancelSignInAgain}
        />
      {:else if failed && onretry}
        <IconButton
          icon={Refresh01Icon}
          label={m.accounts_sign_in_retry_for({ name })}
          size={14}
          buttonSize={26}
          disabled={retrying}
          onclick={() => void retry()}
        />
      {/if}
    </div>
    {#if problem !== null}
      <p class="reason" role="alert">{problem}</p>
    {/if}
    <span class="spoken" id={`${uid}-status`} aria-live="polite"
      >{idle ? (message ?? "") : words}</span
    >
  </div>
{:else}
  <div class="sign-in-again" role="group" aria-label={name}>
    <div class="layout">
      <!-- Every text takes the same cell: the tallest present decides the
         height, so a change of state never moves what follows. The texts
         are short on purpose, so the cell holds no empty lines. -->
      <div class="texts" id={`${uid}-status`} aria-live="polite">
        {#if failed && message !== null}
          <p class="text" class:shown={phase === "failed"}>{message}</p>
        {/if}
        {#if !failed}
          <p class="text calm" class:shown={phase === "current"}>{m.accounts_sign_in_current()}</p>
        {/if}
        <p class="text calm" class:shown={phase === "waiting"}>{m.mail_oauth_signing_in()}</p>
        <p class="text calm" class:shown={phase === "retrying"}>{m.mail_loading()}</p>
        <p class="text calm" class:shown={phase === "done"}>{m.accounts_signed_in_again()}</p>
        {#if problem !== null}
          <p class="text problem shown" role="alert">{problem}</p>
        {/if}
      </div>
      <div class="actions">
        {#if oauth || showPassword}
          <!-- Busy without the pending dots: they would widen the button and
             rewrap the row; the status line says what is happening. Lit only
             while something needs doing. -->
          <Button
            size="compact"
            variant={failed ? "primary" : "secondary"}
            disabled={locked || waiting || retrying}
            aria-label={changesPassword ? undefined : m.accounts_sign_in_again_for({ name })}
            aria-describedby={`${uid}-status`}
            onclick={() => void signIn()}
            >{changesPassword ? passwordLabel : m.accounts_sign_in_again()}</Button
          >
        {/if}
        {#if oauth || onretry}
          <!-- Cancel and Try again share one cell sized for the wider, so the
             swap while the browser waits never rewraps the row. -->
          <span class="swap">
            {#if oauth}
              <span
                class="slot"
                class:shown={waiting}
                use:tooltip={{ label: m.mail_oauth_cancel() }}
              >
                <Button size="compact" class="sign-in-secondary" onclick={cancelSignInAgain}
                  ><span class="glyph" aria-hidden="true"
                    ><Icon icon={Cancel01Icon} size={14} /></span
                  ><span class="word">{m.mail_oauth_cancel()}</span></Button
                >
              </span>
            {/if}
            {#if onretry}
              <span
                class="slot"
                class:shown={!waiting && failed}
                use:tooltip={{ label: m.mail_retry() }}
              >
                <Button
                  size="compact"
                  class="sign-in-secondary"
                  disabled={retrying}
                  aria-label={m.accounts_sign_in_retry_for({ name })}
                  onclick={() => void retry()}
                  ><span class="glyph" aria-hidden="true"
                    ><Icon icon={Refresh01Icon} size={14} /></span
                  ><span class="word">{m.mail_retry()}</span></Button
                >
              </span>
            {/if}
          </span>
        {/if}
        {#if trailing}
          <span class="trailing">{@render trailing()}</span>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  /* The block is its own size container: the sidebars are narrow, Settings
     is not, and the secondary action fits each without a second layout. */
  .sign-in-again {
    container: sign-in-again / inline-size;
    min-inline-size: 0;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 2px;
    min-inline-size: 0;
    padding-inline-end: 4px;
    border-radius: var(--radius-row);
    background: color-mix(in srgb, var(--color-warning) 14%, transparent);
  }

  .line[data-phase="failed"]:hover,
  .line[data-phase="problem"]:hover {
    background: color-mix(in srgb, var(--color-warning) 22%, transparent);
  }

  .line[data-phase="waiting"],
  .line[data-phase="retrying"] {
    background: var(--color-fill);
  }

  .line[data-phase="done"],
  .line[data-phase="current"] {
    background: transparent;
    color: var(--color-success);
  }

  .main {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
    padding: 6px 4px 6px 10px;
    border: 0;
    border-radius: inherit;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
    cursor: pointer;
  }

  .main:disabled {
    cursor: default;
  }

  .main:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .state {
    display: inline-flex;
    flex: none;
  }

  .line[data-phase="failed"] .state,
  .line[data-phase="problem"] .state {
    color: var(--color-warning);
  }

  .words {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .reason {
    margin: 0;
    padding: 4px 10px 2px;
    color: var(--color-danger);
    font-size: var(--text-label);
    line-height: 16px;
    overflow-wrap: anywhere;
  }

  .spoken {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .layout {
    display: grid;
    gap: 6px;
    min-inline-size: 0;
  }

  .texts {
    display: grid;
    min-inline-size: 0;
  }

  .text {
    grid-area: 1 / 1;
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
    line-height: 16px;
    overflow-wrap: anywhere;
    visibility: hidden;
  }

  .text.calm {
    color: var(--color-muted);
  }

  .text.shown {
    visibility: visible;
  }

  /* One row, one start edge, one control height. */
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-inline-size: 0;
  }

  .swap {
    display: inline-grid;
  }

  .slot {
    display: grid;
    grid-area: 1 / 1;
    visibility: hidden;
  }

  .slot.shown {
    visibility: visible;
  }

  .glyph {
    display: none;
  }

  .trailing {
    display: inline-flex;
    gap: 6px;
    margin-inline-start: auto;
  }

  /* Too narrow for two worded buttons in German or Russian: the secondary
     action keeps its glyph, its name (for assistive technology) and its
     tooltip, at the same control height. */
  @container sign-in-again (max-width: 299px) {
    .swap :global(.sign-in-secondary) {
      position: relative;
      inline-size: var(--control-height);
      padding: 0;
    }

    .glyph {
      display: inline-flex;
    }

    .word {
      position: absolute;
      inline-size: 1px;
      block-size: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  }
</style>
