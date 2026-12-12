<!--
  The "Sign-in failed" line of an account with its ways out, right beside the
  message (T-779, DEC-081): "Sign in again" opens the provider's sign-in for a
  Google or Microsoft account (and renews its calendar or mailbox of the same
  sign-in too), or asks for a password through `onpassword`; "Try again" asks
  the server once more with what is stored. Nothing is shown as fixed before
  native code says so: a refusal shows its reason in the same slot as the
  message, so the row keeps its size while the person works (DEC-022).
-->
<script lang="ts" module>
  /** What a retry found: the server accepted, or why it did not. */
  export type RetryResult = { ok: true } | { ok: false; reason: string };
</script>

<script lang="ts">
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
  import { calendarReasonText, oauthReasonText, reasonText } from "../lib/text";

  let {
    mail = null,
    calendar = null,
    name,
    message = null,
    partner = true,
    onretry,
    onpassword,
    onsignedin,
  }: {
    mail?: MailAccountV1 | null;
    calendar?: CalendarAccountV1 | null;
    /** The account's name, for the buttons' accessible names. */
    name: string;
    /** The failure line; `null` shows the buttons alone. */
    message?: string | null;
    /** Renew the other half of the same sign-in as well. */
    partner?: boolean;
    /** "Try again": read the account again without changing it. */
    onretry?: () => Promise<RetryResult>;
    /** A password account: open the place where the password is typed. */
    onpassword?: () => void;
    /** Native code stored the new sign-in. */
    onsignedin?: (outcome: Extract<SignInAgainOutcome, { ok: true }>) => void;
  } = $props();

  const oauth = $derived(canSignInAgain({ mail, calendar }));
  const ids = $derived([mail?.id, calendar?.id].filter((id): id is string => !!id));
  let starting = $state(false);
  let retrying = $state(false);
  let problem = $state<string | null>(null);
  let done = $state(false);
  // A sign-in started before this view was mounted (the page was left for the
  // provider's tab) still shows as waiting.
  const waiting = $derived(starting || ids.some((id) => signingInAgain(id)));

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

  const showPassword = $derived(!oauth && onpassword !== undefined);
</script>

<div class="sign-in-again" role="group" aria-label={name}>
  <!-- Every text takes the same cell: the tallest decides the height, so a
       change of text never moves what follows. -->
  <div class="texts" aria-live="polite">
    {#if message !== null}
      <p class="text" class:shown={!waiting && !retrying && problem === null && !done}>
        {message}
      </p>
    {/if}
    <p class="text calm" class:shown={waiting}>{m.mail_oauth_signing_in()}</p>
    <p class="text calm" class:shown={retrying}>{m.mail_loading()}</p>
    <p class="text calm" class:shown={done && !waiting && !retrying && problem === null}>
      {m.accounts_signed_in_again()}
    </p>
    {#if problem !== null}
      <p class="text problem shown" role="alert">{problem}</p>
    {/if}
  </div>
  <div class="actions">
    {#if oauth || showPassword}
      <!-- Busy without the pending dots: they would widen the button and
           rewrap the row; the text slot says what is happening. -->
      <Button
        size="compact"
        disabled={waiting || retrying}
        aria-label={m.accounts_sign_in_again_for({ name })}
        onclick={() => void signIn()}>{m.accounts_sign_in_again()}</Button
      >
    {/if}
    {#if oauth || onretry}
      <!-- Cancel and Try again share one cell sized for the wider, so the
           swap while the browser waits never rewraps the row. -->
      <span class="swap">
        {#if oauth}
          <span class="slot" class:shown={waiting}>
            <Button size="compact" variant="ghost" onclick={cancelSignInAgain}
              >{m.mail_oauth_cancel()}</Button
            >
          </span>
        {/if}
        {#if onretry}
          <span class="slot" class:shown={!waiting}>
            <Button
              size="compact"
              variant="ghost"
              disabled={retrying}
              aria-label={m.accounts_sign_in_retry_for({ name })}
              onclick={() => void retry()}>{m.mail_retry()}</Button
            >
          </span>
        {/if}
      </span>
    {/if}
  </div>
</div>

<style>
  .sign-in-again {
    display: grid;
    gap: 4px;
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
    overflow-wrap: anywhere;
    visibility: hidden;
  }

  .text.calm {
    color: var(--color-muted);
  }

  .text.shown {
    visibility: visible;
  }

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
</style>
