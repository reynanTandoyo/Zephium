/**
 * A request to type a new password for one mail account (T-779): Mail's
 * "Sign in again" on a password account opens Settings > Mail, and that
 * account's editor takes the request, opens its password field and focuses
 * it. One request at a time; the newest wins. Nothing secret is kept here.
 */
let requested = $state<string | null>(null);

export const passwordRequest = {
  /** Asks the editor of `account` to open its password field. */
  ask(account: string) {
    requested = account;
  },
  /** The account whose editor should open its password field, if any. */
  current: (): string | null => requested,
  /** Takes the request for `account`: true once, then the request is gone. */
  take(account: string): boolean {
    if (requested !== account) return false;
    requested = null;
    return true;
  },
};
