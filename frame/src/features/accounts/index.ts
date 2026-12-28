/**
 * The accounts feature's public surface (T-234): the one form that adds an
 * account (Settings, Mail and Calendar share it) and the single list of every
 * mail and calendar account that Settings > Accounts shows.
 */
export { default as AddAccountForm } from "./components/AddAccountForm.svelte";
/** One account row and the add row, the same in Accounts, Mailboxes and Calendars (T-1523). */
export { default as AccountRow } from "./components/AccountRow.svelte";
export { default as AddAccountRow } from "./components/AddAccountRow.svelte";
/** The list of all accounts, loaded when the Settings page opens. */
export const loadAccountsSettings = () => import("./components/AccountsList.svelte");
/** The words for a failed mail request or sign-in, shared with Mail. */
export { reasonText } from "./lib/text";
/** "Sign in again" and "Try again" beside a failed sign-in (T-779), for Mail and Calendar. */
export { default as SignInAgain } from "./components/SignInAgain.svelte";
/** The same as one row of a sidebar, which goes away once it is solved (T-1251). */
export { default as SignInRow } from "./components/SignInRow.svelte";
export type { RetryResult } from "./components/SignInAgain.svelte";
