import { commands } from "$shared/ipc/bindings";
import type {
  CalendarAccountV1,
  MailAccountUpdateV1,
  MailAccountV1,
  OAuthProviderV1,
  OAuthPurposeV1,
} from "$shared/ipc/bindings";
import {
  callCalendar,
  callMail,
  callOAuth,
  SIGN_IN_TIMEOUT,
  SLOW_TIMEOUT,
  WRITE_TIMEOUT,
  type CalendarFailure,
  type MailFailure,
  type OAuthFailure,
} from "$shared/lib/native-call";
import { preferences } from "$domain/preferences";
import { mergeAccounts } from "./entries";

/**
 * What one new sign-in renews (T-779): a Google or Microsoft mailbox, its
 * calendar, or both. Either may be missing.
 */
export type SignInAgainTarget = {
  mail: MailAccountV1 | null;
  calendar: CalendarAccountV1 | null;
};

/** Why a new sign-in did not renew anything. */
export type SignInAgainFailure =
  | { side: "sign_in"; error: OAuthFailure }
  | { side: "mail"; error: MailFailure }
  | { side: "calendar"; error: CalendarFailure }
  /** The person signed in as someone else; nothing was stored. */
  | { side: "mismatch"; signedIn: string; expected: string };

export type SignInAgainOutcome =
  | {
      ok: true;
      /** The renewed accounts as native code now holds them. */
      mail: MailAccountV1 | null;
      calendar: CalendarAccountV1 | null;
      /** The mailbox was renewed but its calendar was not. */
      calendarFailure: CalendarFailure | null;
    }
  | { ok: false; failure: SignInAgainFailure }
  /** The person gave up (closed the browser page or pressed Cancel). */
  | { ok: "cancelled" };

type Client = {
  /** The account whose vault entry holds a client secret, if one is needed. */
  account: string;
  provider: OAuthProviderV1;
  clientId: string;
  tenant: string | null;
};

/** The client the accounts were added with; the mailbox's wins when both have one. */
function clientOf(target: SignInAgainTarget): Client | null {
  const { mail, calendar } = target;
  if (mail?.oauth) {
    return {
      account: mail.id,
      provider: mail.oauth.provider,
      clientId: mail.oauth.client_id,
      tenant: mail.oauth.tenant,
    };
  }
  if (calendar?.oauth && (calendar.kind === "google" || calendar.kind === "microsoft")) {
    return {
      account: calendar.id,
      provider: calendar.kind,
      clientId: calendar.oauth.client_id,
      tenant: calendar.oauth.tenant ?? null,
    };
  }
  return null;
}

/** A Google or Microsoft account: one that a new sign-in can renew. */
export const canSignInAgain = (target: SignInAgainTarget): boolean => clientOf(target) !== null;

/**
 * Accounts with a new sign-in in flight. Kept outside any component: the
 * provider's page may open in a Zephium tab, which unmounts Mail or Calendar
 * until the person comes back (as in T-246), and the sign-in goes on.
 */
let inFlight = $state.raw<readonly string[]>([]);

/** A new sign-in of this mail or calendar account is waiting or being stored. */
export const signingInAgain = (account: string): boolean => inFlight.includes(account);

const sameAddress = (a: string, b: string) =>
  a.trim().toLocaleLowerCase() === b.trim().toLocaleLowerCase();

type Reply<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };

async function read<T, E>(run: () => Promise<Reply<T, E>>): Promise<T | null> {
  try {
    const reply = await run();
    return reply.status === "ok" ? reply.data : null;
  } catch {
    return null;
  }
}

/**
 * Adds the other half of the same sign-in (the calendar of a mailbox, the
 * mailbox of a calendar), so one visit to the provider renews both. A side
 * that is switched off or cannot be read adds nothing.
 */
export async function withPartner(target: SignInAgainTarget): Promise<SignInAgainTarget> {
  const { mail, calendar } = target;
  if (mail?.oauth && !calendar && preferences.enabled("calendar")) {
    const calendars = await read(() => commands.calendarAccounts());
    const entry = calendars ? mergeAccounts([mail], calendars)[0] : undefined;
    return { mail, calendar: entry?.calendar ?? null };
  }
  if (calendar && !mail && preferences.enabled("mail")) {
    const mails = await read(() => commands.mailAccounts());
    const entry = mails
      ? mergeAccounts(mails, [calendar]).find((candidate) => candidate.calendar?.id === calendar.id)
      : undefined;
    return { mail: entry?.mail ?? null, calendar };
  }
  return target;
}

function discard(handle: string) {
  try {
    void Promise.resolve(commands.oauthDiscardGrant(handle)).catch(() => {});
  } catch {
    // The handle expires on its own after ten minutes.
  }
}

/** Stops a sign-in that waits for the browser; the waiting call settles as cancelled. */
export function cancelSignInAgain() {
  try {
    void Promise.resolve(commands.oauthCancelSignIn()).catch(() => {});
  } catch {
    // The sign-in ends on its own after three minutes.
  }
}

/**
 * Signs the accounts in again with the client they were added with (T-779):
 * the provider's page opens in the browser, and the finished sign-in replaces
 * the stored one of the mailbox (`mail_update_account`) and of the calendar
 * (`calendar_sign_in_again`). Nothing is claimed before native code answers;
 * a sign-in as another address is refused here and again natively.
 */
export async function signInAgain(
  target: SignInAgainTarget,
  signal?: AbortSignal,
): Promise<SignInAgainOutcome | { ok: "aborted" }> {
  const client = clientOf(target);
  if (!client) return { ok: false, failure: { side: "sign_in", error: "invalid_input" } };
  const ids = [target.mail?.id, target.calendar?.id].filter((id): id is string => !!id);
  // One new sign-in per account at a time; native code allows one in all.
  if (ids.some(signingInAgain)) {
    return { ok: false, failure: { side: "sign_in", error: "busy" } };
  }
  inFlight = [...inFlight, ...ids];
  try {
    return await renew(client, target, signal);
  } finally {
    inFlight = inFlight.filter((id) => !ids.includes(id));
  }
}

async function renew(
  client: Client,
  target: SignInAgainTarget,
  signal: AbortSignal | undefined,
): Promise<SignInAgainOutcome | { ok: "aborted" }> {
  const { mail, calendar } = target;
  const purposes: OAuthPurposeV1[] = [
    ...(mail ? (["mail"] as const) : []),
    ...(calendar ? (["calendar"] as const) : []),
  ];
  const signed = await callOAuth(
    () =>
      commands.oauthSignInAgain(
        client.account,
        client.provider,
        client.clientId,
        client.tenant,
        purposes,
      ),
    SIGN_IN_TIMEOUT,
    signal,
  );
  if (signed.ok === "aborted") return signed;
  if (!signed.ok) {
    if (signed.error === "cancelled") return { ok: "cancelled" };
    return { ok: false, failure: { side: "sign_in", error: signed.error } };
  }
  const grant = signed.value;
  const expected = mail?.email ?? calendar?.username ?? null;
  const signedIn = grant.account_email?.trim() || null;
  if (expected && signedIn && !sameAddress(expected, signedIn)) {
    discard(grant.handle);
    return { ok: false, failure: { side: "mismatch", signedIn, expected } };
  }
  let renewedMail: MailAccountV1 | null = null;
  if (mail) {
    const update: MailAccountUpdateV1 = {
      id: mail.id,
      display_name: mail.display_name,
      email: mail.email,
      imap: mail.imap,
      smtp: mail.smtp,
      username: mail.username,
      colour: mail.colour,
      signature: mail.signature,
      save_sent_copy: mail.save_sent_copy,
      password: null,
      oauth_grant: grant.handle,
    };
    const outcome = await callMail(() => commands.mailUpdateAccount(update), WRITE_TIMEOUT, signal);
    if (outcome.ok === "aborted") {
      discard(grant.handle);
      return outcome;
    }
    if (!outcome.ok) {
      discard(grant.handle);
      return { ok: false, failure: { side: "mail", error: outcome.error } };
    }
    renewedMail = outcome.value;
  }
  let renewedCalendar: CalendarAccountV1 | null = null;
  let calendarFailure: CalendarFailure | null = null;
  if (calendar) {
    const outcome = await callCalendar(
      () => commands.calendarSignInAgain(calendar.id, grant.handle),
      SLOW_TIMEOUT,
      signal,
    );
    if (outcome.ok === "aborted") {
      discard(grant.handle);
      return outcome;
    }
    if (outcome.ok) renewedCalendar = outcome.value;
    else {
      discard(grant.handle);
      // Only the calendar was asked for: that is the whole failure.
      if (!mail) return { ok: false, failure: { side: "calendar", error: outcome.error } };
      calendarFailure = outcome.error;
    }
  }
  return { ok: true, mail: renewedMail, calendar: renewedCalendar, calendarFailure };
}
