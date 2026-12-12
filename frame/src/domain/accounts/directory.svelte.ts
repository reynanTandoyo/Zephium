import { commands } from "$shared/ipc/bindings";
import type {
  CalendarAccountV1,
  CalendarError,
  MailAccountV1,
  MailErrorV1,
} from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { preferences } from "$domain/preferences";
import { mergeAccounts, type AccountEntry } from "./entries";

type Load = "idle" | "loading" | "ready" | "failed";

/** Why a read or change did not happen, and on which side; the interface words it. */
export type DirectoryFault =
  | { side: "mail"; error: MailErrorV1 | "unavailable" }
  | { side: "calendar"; error: CalendarError | "unavailable" };

type Reply<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };

async function ask<T, E extends string>(
  run: () => Promise<Reply<T, E>>,
): Promise<{ ok: true; value: T } | { ok: false; error: E | "unavailable" }> {
  try {
    const reply = await run();
    return reply.status === "ok"
      ? { ok: true, value: reply.data }
      : { ok: false, error: reply.error };
  } catch {
    return { ok: false, error: "unavailable" };
  }
}

/**
 * Every mail and calendar account in one list (Settings > Accounts). Reads
 * both sides, merges them by provider and address, and reads again after a
 * change either side announces. A side whose feature is switched off is not
 * asked and shows nothing. Removing a mailbox or a calendar goes through the
 * same commands Mail and Calendar use, so their own lists follow the same
 * events.
 */
export class AccountDirectory {
  mail = $state.raw<readonly MailAccountV1[]>([]);
  calendars = $state.raw<readonly CalendarAccountV1[]>([]);
  state = $state<Load>("idle");
  /** A side that could not be read; the other side still shows. */
  mailFault = $state<DirectoryFault | null>(null);
  calendarFault = $state<DirectoryFault | null>(null);
  /** The last change that failed. */
  changeFault = $state<DirectoryFault | null>(null);
  /** A change is in flight, so the list does not offer a second one. */
  changing = $state(false);
  /**
   * Calendar accounts whose server refused the sign-in (T-779), as native
   * code reports them; a mailbox carries its own `sign_in_failed`.
   */
  refusedCalendars = $state.raw<readonly string[]>([]);
  private generation = 0;
  private stops: (() => void)[] = [];

  readonly entries: AccountEntry[] = $derived(mergeAccounts(this.mail, this.calendars));

  /** Starts listening and reads the first time. */
  async start() {
    const generation = ++this.generation;
    const refresh = () => {
      if (generation === this.generation) void this.load();
    };
    const stops = await Promise.all([
      events.mailChanged.listen(refresh),
      events.calendarChanged.listen(refresh),
    ]);
    if (generation !== this.generation) {
      for (const stop of stops) stop();
      return;
    }
    this.stops = stops;
    await this.load();
  }

  async load() {
    const generation = this.generation;
    if (this.state !== "ready") this.state = "loading";
    const calendarOn = preferences.enabled("calendar");
    const [mail, calendars, refused] = await Promise.all([
      preferences.enabled("mail") ? ask(() => commands.mailAccounts()) : null,
      calendarOn ? ask(() => commands.calendarAccounts()) : null,
      calendarOn ? ask(() => commands.calendarSignInFailed()) : null,
    ]);
    if (generation !== this.generation) return;
    // The sign-in marks are extra: a failed read keeps the last ones.
    if (refused?.ok) this.refusedCalendars = refused.value;
    else if (refused === null) this.refusedCalendars = [];
    if (mail?.ok) this.mail = mail.value;
    else if (mail === null) this.mail = [];
    this.mailFault = mail && !mail.ok ? { side: "mail", error: mail.error } : null;
    if (calendars?.ok) this.calendars = calendars.value;
    else if (calendars === null) this.calendars = [];
    this.calendarFault =
      calendars && !calendars.ok ? { side: "calendar", error: calendars.error } : null;
    const failed = (mail !== null && !mail.ok) || (calendars !== null && !calendars.ok);
    // A side that failed keeps its last list; the page says which one.
    this.state =
      failed && this.state !== "ready" && this.mail.length + this.calendars.length === 0
        ? "failed"
        : "ready";
  }

  /**
   * Native code reports that the entry's sign-in failed, for its mailbox or
   * its calendar (T-790): only then is "Sign in again" offered.
   */
  signInFailed(entry: AccountEntry): boolean {
    return (
      entry.mail?.sign_in_failed === true ||
      (entry.calendar !== null && this.refusedCalendars.includes(entry.calendar.id))
    );
  }

  /** Removes the mailbox of an entry (its cached mail goes with it). */
  async removeMail(entry: AccountEntry): Promise<boolean> {
    const mail = entry.mail;
    if (!mail || this.changing) return false;
    return this.change(async () => {
      const outcome = await ask(() => commands.mailRemoveAccount(mail.id));
      return outcome.ok ? null : { side: "mail", error: outcome.error };
    });
  }

  /** Removes the calendar of an entry (its cached events go with it). */
  async removeCalendar(entry: AccountEntry): Promise<boolean> {
    const calendar = entry.calendar;
    if (!calendar || this.changing) return false;
    return this.change(async () => {
      const outcome = await ask(() => commands.calendarRemoveAccount(calendar.id));
      return outcome.ok ? null : { side: "calendar", error: outcome.error };
    });
  }

  private async change(run: () => Promise<DirectoryFault | null>): Promise<boolean> {
    this.changing = true;
    this.changeFault = null;
    try {
      const fault = await run();
      this.changeFault = fault;
      // The list follows what native code now holds, not what was asked.
      await this.load();
      return fault === null;
    } finally {
      this.changing = false;
    }
  }

  dispose() {
    this.generation += 1;
    for (const stop of this.stops) stop();
    this.stops = [];
    this.mail = [];
    this.calendars = [];
    this.refusedCalendars = [];
    this.state = "idle";
  }
}
