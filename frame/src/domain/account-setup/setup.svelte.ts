import { commands } from "$shared/ipc/bindings";
import { builtInProviders } from "$shared/ipc/oauth-builtin";
import { preferences } from "$domain/preferences";
import { DEFAULT_COLOURS } from "$domain/colours";
import type {
  CalendarAccountV1,
  MailAccountV1,
  MailAutoconfigV1,
  MailEndpointV1,
  MailNewAccountV1,
  MailSecurityV1,
  MailTestV1,
  OAuthGrantV1,
  OAuthProviderV1,
} from "$shared/ipc/bindings";
import { isEmailAddress } from "$shared/lib/email";
import { defaultDisplayName } from "./display-name";
import {
  callCalendar,
  callMail,
  callOAuth,
  READ_TIMEOUT,
  SIGN_IN_TIMEOUT,
  SLOW_TIMEOUT,
  type CalendarFailure,
  type MailFailure,
  type OAuthFailure,
} from "$shared/lib/native-call";

/**
 * Where the form is: typing, looking servers up, checking them, signing in at
 * the provider's page in the system browser, or adding.
 */
export type SetupPhase = "form" | "detecting" | "testing" | "adding" | "signing_in";

/**
 * Where the form is used. Mail and Calendar start from their own page and
 * always add their own kind; Settings > Accounts (`any`) offers either.
 */
export type AccountFocus = "mail" | "calendar" | "any";

/** What a finished setup created. */
export type AddedAccounts = {
  mail: MailAccountV1 | null;
  calendar: CalendarAccountV1 | null;
  /** The calendar half failed after the mail half was stored (or alone). */
  calendarFailure: CalendarFailure | null;
};

/** How a form starts: its focus, and an account that is already half set up. */
export type SetupOptions = {
  focus?: AccountFocus;
  /** Start with this sign-in provider chosen. */
  provider?: OAuthProviderV1;
  /** The address of an account that exists on the other side already. */
  email?: string;
  /** Add this kind (the switches are then fixed: the form adds what is missing). */
  mail?: boolean;
  calendar?: boolean;
  lock?: boolean;
  /**
   * The addresses of the mail accounts that exist already, read when asked so
   * it follows the caller's list. A mailbox with one of these addresses is not
   * added twice (T-973).
   */
  known?: () => readonly string[];
};

type EndpointForm = { host: string; port: string; security: MailSecurityV1 };

/** The fixed mail servers of the two sign-in providers. */
const PROVIDER_SERVERS: Record<OAuthProviderV1, { imap: EndpointForm; smtp: EndpointForm }> = {
  microsoft: {
    imap: { host: "outlook.office365.com", port: "993", security: "tls" },
    smtp: { host: "smtp.office365.com", port: "587", security: "start_tls" },
  },
  google: {
    imap: { host: "imap.gmail.com", port: "993", security: "tls" },
    smtp: { host: "smtp.gmail.com", port: "465", security: "tls" },
  },
};

const SEED_IDS = ["cobalt", "sage", "tangerine", "grape", "mango", "cherry"];
const SEED_COLOURS = SEED_IDS.map((id) => DEFAULT_COLOURS.find((entry) => entry.id === id)!.hex);

/**
 * Keeps an in-flight or just-finished OAuth sign-in alive across a page switch
 * (e.g. when Zephium opens the provider consent page in a Browse tab, which
 * unmounts Settings / Mail / Calendar until the user returns; T-246).
 */
let retainedSignIn: AccountSetup | null = null;

function retainSignIn(setup: AccountSetup) {
  retainedSignIn = setup;
}

function releaseSignIn(setup: AccountSetup) {
  if (retainedSignIn === setup) retainedSignIn = null;
}

const endpointOf = (form: EndpointForm): MailEndpointV1 | null => {
  const port = Number(form.port);
  const host = form.host.trim();
  if (!host || !Number.isInteger(port) || port < 1 || port > 65535) return null;
  return { host, port, security: form.security };
};

const formOf = (endpoint: MailEndpointV1 | null, fallback: EndpointForm): EndpointForm =>
  endpoint
    ? { host: endpoint.host, port: String(endpoint.port), security: endpoint.security }
    : fallback;

/**
 * Adding one account: address and password (or a sign-in with Microsoft or
 * Google through the system browser), servers found or typed, a test
 * connection, then the account. The password and a client secret live here
 * only until they are submitted; they are never read back from native code.
 * A sign-in grant is an opaque, single-use handle: adding the account uses
 * it, and it is thrown away if the form is left first.
 */
export class AccountSetup {
  email = $state("");
  /** Cleared the moment the account is submitted, whatever the outcome. */
  password = $state("");
  displayName = $state("");
  username = $state("");
  colour = $state(SEED_COLOURS[0]!);
  signature = $state("");
  imap = $state<EndpointForm>({ host: "", port: "993", security: "tls" });
  smtp = $state<EndpointForm>({ host: "", port: "465", security: "tls" });
  /** The servers were looked up (true) or are being typed by hand (false). */
  detected = $state<MailAutoconfigV1 | null>(null);
  manual = $state(false);
  phase = $state<SetupPhase>("form");
  failure = $state<MailFailure | null>(null);
  /** The last test, per server; null until tested, cleared when anything changes. */
  test = $state<MailTestV1 | null>(null);
  /** The password was cleared by a submit, so the person must type it again. */
  passwordCleared = $state(false);
  /** Signing in with this provider instead of a password; `null` for a password. */
  oauthProvider = $state<OAuthProviderV1 | null>(null);
  /** The client ID the person registered (not a secret). */
  clientId = $state("");
  /** Microsoft only: `common` when empty. */
  tenant = $state("");
  /** Google "Desktop app" clients only. Cleared the moment a sign-in starts. */
  clientSecret = $state("");
  /** The secret was cleared by a sign-in, so it must be typed again to retry. */
  secretCleared = $state(false);
  /** The finished sign-in; its handle is what adds the account. */
  grant = $state.raw<OAuthGrantV1 | null>(null);
  oauthFailure = $state<OAuthFailure | null>(null);
  /** Providers with a client built into this copy of Zephium: one button signs in. */
  builtIn = $state.raw<readonly OAuthProviderV1[]>([]);
  /** The person opened "Use my own client ID" and types their own. */
  ownClient = $state(false);
  /** "Also add my calendar" / "Also add my mail": what one sign-in sets up. */
  wantMail = $state(true);
  wantCalendar = $state(true);
  /** The switches are fixed: the form adds only what the account lacks. */
  readonly locked: boolean;
  readonly focus: AccountFocus;
  /** The calendar half failed; the mail half, if any, is stored. */
  calendarFailure = $state<CalendarFailure | null>(null);
  /** Mail stored but the calendar did not: nothing more to type, only to read and close. */
  partial = $state.raw<AddedAccounts | null>(null);
  /** Result of an automatic add right after Google/Microsoft sign-in. */
  auto = $state.raw<AddedAccounts | null>(null);
  /** Set when the signed-in provider address does not match the typed address. */
  identityMismatch = $state.raw<{ typed: string; signedIn: string } | null>(null);
  private readonly known: () => readonly string[];
  private generation = 0;
  private lifetime = new AbortController();

  constructor(seedColour = 0, options: SetupOptions = {}) {
    this.colour = SEED_COLOURS[seedColour % SEED_COLOURS.length]!;
    this.focus = options.focus ?? "mail";
    this.locked = options.lock === true;
    this.known = options.known ?? (() => []);
    this.wantMail = options.mail ?? true;
    this.wantCalendar = options.calendar ?? true;
    if (options.email) this.email = options.email;
    // Calendar has no password sign-in of its own: it starts on a provider.
    const provider = options.provider ?? (this.focus === "calendar" ? "google" : null);
    if (provider) this.chooseProvider(provider);
    void builtInProviders().then((names) => {
      this.builtIn = [...names];
    });
  }

  /**
   * Resumes a sign-in that stayed alive while the person signed in inside a
   * Zephium tab, or creates a fresh form when none matches.
   */
  static resume(seedColour = 0, options: SetupOptions = {}): AccountSetup {
    const focus = options.focus ?? "mail";
    if (
      retainedSignIn &&
      retainedSignIn.focus === focus &&
      (retainedSignIn.phase === "signing_in" || retainedSignIn.grant !== null)
    ) {
      const resumed = retainedSignIn;
      retainedSignIn = null;
      resumed.auto = null;
      return resumed;
    }
    return new AccountSetup(seedColour, options);
  }

  /** The feature switches: a feature that is off is never part of a setup. */
  private get mailFeature() {
    return preferences.enabled("mail");
  }
  private get calendarFeature() {
    return preferences.enabled("calendar");
  }

  /** The mailbox is added. A password account is always mail. */
  get mailOn() {
    if (this.oauthProvider === null) return true;
    if (this.focus === "mail") return true;
    return this.mailFeature && this.wantMail;
  }

  /** The calendar is added from the same sign-in (Google and Microsoft only). */
  get calendarOn() {
    if (this.oauthProvider === null) return false;
    if (this.focus === "calendar") return true;
    return this.calendarFeature && this.wantCalendar;
  }

  /** "Also add my calendar": shown while Calendar is on and this is not Calendar's own form. */
  get showCalendarSwitch() {
    return (
      this.oauthProvider !== null &&
      !this.locked &&
      this.focus !== "calendar" &&
      this.calendarFeature
    );
  }

  /** "Also add my mail": the same from Calendar's form or Settings. */
  get showMailSwitch() {
    return this.oauthProvider !== null && !this.locked && this.focus !== "mail" && this.mailFeature;
  }

  /** Turns the calendar half on or off. The last half left on cannot be turned off. */
  setWantCalendar(on: boolean) {
    if (this.busy) return;
    if (!on && !this.mailOn) return;
    this.wantCalendar = on;
    this.touched();
  }

  setWantMail(on: boolean) {
    if (this.busy) return;
    if (!on && !this.calendarOn) return;
    this.wantMail = on;
    this.touched();
  }

  /** What the sign-in asks permission for. */
  get purposes(): ("mail" | "calendar")[] {
    return [
      ...(this.mailOn ? (["mail"] as const) : []),
      ...(this.calendarOn ? (["calendar"] as const) : []),
    ];
  }

  /** The chosen provider has a built-in client. */
  get hasBuiltIn() {
    return this.oauthProvider !== null && this.builtIn.includes(this.oauthProvider);
  }

  /** The built-in client is used: no client ID, tenant or secret is typed. */
  get usesBuiltIn() {
    return this.hasBuiltIn && !this.ownClient;
  }

  /** Opens or closes "Use my own client ID"; closing forgets what was typed. */
  setOwnClient(own: boolean) {
    if (this.busy) return;
    this.ownClient = own;
    if (!own) {
      this.clientId = "";
      this.clientSecret = "";
      this.tenant = "";
      this.secretCleared = false;
    }
    this.touched();
  }

  get busy() {
    return this.phase !== "form";
  }
  /**
   * The mailbox being added has the typed address of a mail account that
   * exists already (ignoring case): nothing is started, the form says so
   * (T-973). A calendar-only setup is not a mailbox and is never refused.
   */
  get alreadyAdded() {
    if (!this.mailOn) return false;
    const typed = this.email.trim().toLowerCase();
    if (typed.length === 0) return false;
    return this.known().some((address) => address.trim().toLowerCase() === typed);
  }
  get emailValid() {
    return isEmailAddress(this.email.trim());
  }
  /** Servers are known (found or typed) and complete. */
  get serversReady() {
    return endpointOf(this.imap) !== null && endpointOf(this.smtp) !== null;
  }
  get tested() {
    return this.test !== null && this.test.imap === null && this.test.smtp === null;
  }
  get canDetect() {
    return this.emailValid && !this.alreadyAdded && !this.busy;
  }
  /** There is something to sign in with: a typed password or a finished sign-in. */
  get credentialReady() {
    return this.oauthProvider === null ? this.password.length > 0 : this.grant !== null;
  }
  get canSignIn() {
    return (
      this.oauthProvider !== null &&
      (this.emailValid || !this.mailOn) &&
      !this.alreadyAdded &&
      (this.usesBuiltIn || this.clientId.trim().length > 0) &&
      !this.busy
    );
  }
  get canTest() {
    return (
      this.mailOn &&
      this.emailValid &&
      !this.alreadyAdded &&
      this.credentialReady &&
      this.serversReady &&
      !this.busy
    );
  }
  get canAdd() {
    // A calendar-only sign-in has no servers to test: the grant is enough.
    if (!this.mailOn) return this.grant !== null && !this.busy;
    return this.canTest && this.tested;
  }

  /** Any change invalidates the last test. */
  touched() {
    this.test = null;
    this.failure = null;
  }

  /**
   * Picks Microsoft or Google sign-in (their servers are fixed), or `null` to
   * go back to a password. Any earlier sign-in is thrown away.
   */
  chooseProvider(provider: OAuthProviderV1 | null) {
    if (this.busy) return;
    this.discardGrant();
    this.oauthProvider = provider;
    this.oauthFailure = null;
    this.identityMismatch = null;
    this.auto = null;
    this.secretCleared = false;
    this.clientSecret = "";
    this.ownClient = false;
    this.touched();
    if (provider) {
      this.imap = { ...PROVIDER_SERVERS[provider].imap };
      this.smtp = { ...PROVIDER_SERVERS[provider].smtp };
      this.manual = false;
    }
  }

  /** Throws a finished sign-in away (best effort: it also expires on its own). */
  private discardGrant() {
    const grant = this.grant;
    if (!grant) return;
    this.grant = null;
    try {
      void Promise.resolve(commands.oauthDiscardGrant(grant.handle)).catch(() => {});
    } catch {
      // Nothing to do: the handle expires after ten minutes.
    }
  }

  /**
   * Opens the provider's page in the system browser and waits for the person
   * to finish there. The password is never typed into Zephium. A client secret
   * is handed over and cleared at once, whatever the outcome.
   */
  async signIn() {
    const provider = this.oauthProvider;
    if (!provider || !this.canSignIn) return;
    this.discardGrant();
    const builtIn = this.usesBuiltIn;
    const secret = builtIn ? "" : this.clientSecret.trim();
    const request = {
      // Blank means the built-in client: native code picks its ID and secret.
      clientId: builtIn ? "" : this.clientId.trim(),
      tenant: provider === "microsoft" && !builtIn ? this.tenant.trim() || null : null,
      secret: provider === "google" && secret ? secret : null,
    };
    this.clientSecret = "";
    this.secretCleared = secret.length > 0;
    this.phase = "signing_in";
    this.failure = null;
    this.oauthFailure = null;
    this.identityMismatch = null;
    this.auto = null;
    this.test = null;
    const generation = this.generation;
    const outcome = await callOAuth(
      () =>
        commands.oauthSignIn(
          provider,
          request.clientId,
          request.tenant,
          request.secret,
          this.purposes,
        ),
      SIGN_IN_TIMEOUT,
      this.lifetime.signal,
    );
    request.secret = null;
    if (generation !== this.generation || outcome.ok === "aborted") return;
    this.phase = "form";
    if (!outcome.ok) {
      // Giving up is not a failure to report.
      if (outcome.error !== "cancelled") this.oauthFailure = outcome.error;
      return;
    }
    const typed = this.email.trim();
    const signedIn = outcome.value.account_email?.trim() || null;
    if (signedIn !== null && typed.length > 0 && signedIn.toLowerCase() !== typed.toLowerCase()) {
      this.spend(outcome.value.handle);
      this.identityMismatch = { typed, signedIn };
      return;
    }
    this.grant = outcome.value;
    if (signedIn === null) {
      // Without a verified signed-in address, do not auto-add: let the person confirm.
      if (this.mailOn) await this.runTest();
      return;
    }
    // Both servers are tried with the new access token before anything is stored.
    if (this.mailOn) {
      await this.runTest();
      if (generation !== this.generation || !this.tested) return;
    }
    const added = await this.add(true);
    if (generation !== this.generation) return;
    if (added) this.auto = added;
  }

  /** Stops a sign-in that is waiting for the browser and lets the person retry at once. */
  cancelSignIn() {
    if (this.phase !== "signing_in") return;
    this.generation++;
    this.phase = "form";
    this.oauthFailure = null;
    releaseSignIn(this);
    try {
      void Promise.resolve(commands.oauthCancelSignIn()).catch(() => {});
    } catch {
      // The sign-in ends on its own after three minutes.
    }
  }

  /** Asks the backend for the servers of this address. */
  async detect() {
    if (!this.canDetect) return;
    this.phase = "detecting";
    this.failure = null;
    this.test = null;
    const generation = this.generation;
    const outcome = await callMail(
      () => commands.mailAutoconfig(this.email.trim()),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation || outcome.ok === "aborted") return;
    this.phase = "form";
    if (!outcome.ok) {
      this.failure = outcome.error;
      this.manual = true;
      return;
    }
    const found = outcome.value;
    this.detected = found;
    if (found.found && found.imap && found.smtp) {
      this.manual = false;
      this.imap = formOf(found.imap, this.imap);
      this.smtp = formOf(found.smtp, this.smtp);
      this.username = found.username?.trim() || this.email.trim();
    } else {
      // Nothing known for this domain: the person enters the servers.
      this.manual = true;
      this.username ||= this.email.trim();
      const domain = this.email.split("@")[1]?.trim() ?? "";
      if (domain && !this.imap.host) this.imap = { ...this.imap, host: `imap.${domain}` };
      if (domain && !this.smtp.host) this.smtp = { ...this.smtp, host: `smtp.${domain}` };
    }
  }

  enterManually() {
    this.manual = true;
    this.username ||= this.email.trim();
    this.touched();
  }

  private payload(): MailNewAccountV1 | null {
    const imap = endpointOf(this.imap);
    const smtp = endpointOf(this.smtp);
    if (!imap || !smtp) return null;
    const email = this.email.trim();
    return {
      display_name: this.displayName.trim() || defaultDisplayName(email),
      email,
      imap,
      smtp,
      // XOAUTH2 names the mailbox by its address.
      username: this.oauthProvider ? email : this.username.trim() || email,
      colour: this.colour,
      signature: this.signature,
      save_sent_copy: true,
      password: this.password,
      ...(this.grant ? { oauth_grant: this.grant.handle } : {}),
    };
  }

  /** Connects to both servers; nothing is stored. */
  async runTest() {
    if (!this.canTest) return;
    const account = this.payload();
    if (!account) return;
    this.phase = "testing";
    this.failure = null;
    this.test = null;
    const generation = this.generation;
    const outcome = await callMail(
      () => commands.mailTestAccount(account),
      SLOW_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation || outcome.ok === "aborted") return;
    const email = this.email.trim();
    const at = email.indexOf("@");
    const localPart = at > 0 ? email.slice(0, at).trim() : "";
    if (
      !this.oauthProvider &&
      outcome.ok &&
      (outcome.value.imap === "auth_failed" || outcome.value.smtp === "auth_failed") &&
      account.username === email &&
      localPart.length > 0 &&
      localPart !== account.username
    ) {
      const retry = await callMail(
        () => commands.mailTestAccount({ ...account, username: localPart }),
        SLOW_TIMEOUT,
        this.lifetime.signal,
      );
      if (generation !== this.generation || retry.ok === "aborted") return;
      if (retry.ok && retry.value.imap !== "auth_failed" && retry.value.smtp !== "auth_failed") {
        this.username = localPart;
        this.phase = "form";
        this.test = retry.value;
        return;
      }
    }
    this.phase = "form";
    if (!outcome.ok) this.failure = outcome.error;
    else this.test = outcome.value;
  }

  /**
   * Stores what the form set up: the mailbox, then (from the same sign-in) the
   * calendar. The password is cleared here either way. A calendar that could
   * not be added after the mailbox was stored is reported in `calendarFailure`
   * and in the returned value; the mailbox stays.
   */
  async add(keepGrantOnFailure = false): Promise<AddedAccounts | null> {
    if (!this.canAdd) return null;
    const mailAccount = this.mailOn ? this.payload() : null;
    if (this.mailOn && !mailAccount) return null;
    this.phase = "adding";
    this.failure = null;
    this.calendarFailure = null;
    const generation = this.generation;
    const handle = this.grant?.handle ?? null;
    const wantCalendar = this.calendarOn && handle !== null;
    let mail: MailAccountV1 | null = null;
    if (mailAccount) {
      const outcome = await callMail(
        () => commands.mailAddAccount(mailAccount),
        SLOW_TIMEOUT,
        this.lifetime.signal,
      );
      // The password was handed over; it is not kept whatever happens next.
      this.password = "";
      mailAccount.password = "";
      if (generation !== this.generation || outcome.ok === "aborted") {
        this.grant = null;
        return null;
      }
      if (!outcome.ok) {
        if (!keepGrantOnFailure) {
          // The sign-in is spent for this attempt: sign in again.
          this.spend(wantCalendar ? handle : null);
        }
        this.phase = "form";
        this.failure = outcome.error;
        this.test = null;
        this.passwordCleared = true;
        return null;
      }
      mail = outcome.value;
      this.passwordCleared = false;
    }
    let calendar: CalendarAccountV1 | null = null;
    let calendarFailure: CalendarFailure | null = null;
    if (wantCalendar && handle) {
      const name = this.displayName.trim() || defaultDisplayName(this.email.trim()) || null;
      const outcome = await callCalendar(
        () => commands.calendarAddOauthAccount(handle, name),
        SLOW_TIMEOUT,
        this.lifetime.signal,
      );
      if (generation !== this.generation || outcome.ok === "aborted") {
        this.grant = null;
        return null;
      }
      if (outcome.ok) calendar = outcome.value;
      else {
        calendarFailure = outcome.error;
        if (!keepGrantOnFailure || mail !== null) {
          // Nothing waits for the ten minutes of an unused handle to run out.
          this.spend(handle);
        }
      }
    }
    // A grant is spent: each account took its share, or the person signs in again.
    if (mail !== null || calendar !== null || !keepGrantOnFailure) {
      this.grant = null;
    }
    this.phase = "form";
    this.calendarFailure = calendarFailure;
    const added = { mail, calendar, calendarFailure };
    if (mail === null && calendar === null) {
      this.test = null;
      return null;
    }
    if (calendarFailure !== null) this.partial = added;
    return added;
  }

  /** The grant is no longer usable here; throw what is left of it away. */
  private spend(handle: string | null) {
    this.grant = null;
    if (!handle) return;
    try {
      void Promise.resolve(commands.oauthDiscardGrant(handle)).catch(() => {});
    } catch {
      // The handle expires after ten minutes.
    }
  }

  /**
   * Called when the form component unmounts: wipes any typed secrets at once,
   * and keeps an in-flight OAuth sign-in alive across a page switch (e.g. when
   * Zephium opens the consent page in a Browse tab, T-246).
   */
  suspend() {
    this.password = "";
    this.clientSecret = "";
    if (this.phase === "signing_in") {
      retainSignIn(this);
      return;
    }
    this.dispose();
  }

  dispose() {
    releaseSignIn(this);
    this.cancelSignIn();
    this.generation++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
    this.password = "";
    this.clientSecret = "";
    this.discardGrant();
    this.auto = null;
    this.identityMismatch = null;
    this.phase = "form";
  }
}
