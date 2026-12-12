/**
 * Requests to type a new password for a password mail account or a CalDAV
 * account (T-779). They live apart from the mail and calendar domains so
 * Settings > Accounts can ask for a password without loading either one.
 */
export { passwordRequest } from "./mail.svelte";
export { calendarPasswordRequest } from "./calendar.svelte";
