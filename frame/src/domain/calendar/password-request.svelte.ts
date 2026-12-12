/**
 * A request to type a new password for one CalDAV account (T-779): the
 * calendar list's "Sign in again" on a CalDAV account opens the accounts
 * panel, and that panel takes the request, opens the account's password
 * field and focuses it. One request at a time; the newest wins. Nothing
 * secret is kept here.
 */
let requested = $state<string | null>(null);

export const calendarPasswordRequest = {
  /** Asks the accounts panel to open the password field of `account`. */
  ask(account: string) {
    requested = account;
  },
  /** The account whose password field should open, if any. */
  current: (): string | null => requested,
  /** Takes the request for `account`: true once, then the request is gone. */
  take(account: string): boolean {
    if (requested !== account) return false;
    requested = null;
    return true;
  },
};
