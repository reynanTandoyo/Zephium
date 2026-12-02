/** The mail feature's public surface: its full-window mode, loaded on first use. */
export const loadMailPage = () => import("./components/MailPage.svelte");
/** Mail's account, rule and stored-mail controls, for the Settings page. */
export const loadMailSettings = () => import("./components/MailSettingsPage.svelte");
