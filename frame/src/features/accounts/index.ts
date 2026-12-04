/**
 * The accounts feature's public surface (T-234): the one form that adds an
 * account (Settings, Mail and Calendar share it) and the single list of every
 * mail and calendar account that Settings > Accounts shows.
 */
export { default as AddAccountForm } from "./components/AddAccountForm.svelte";
/** The list of all accounts, loaded when the Settings page opens. */
export const loadAccountsSettings = () => import("./components/AccountsList.svelte");
/** The words for a failed mail request or sign-in, shared with Mail. */
export { reasonText } from "./lib/text";
