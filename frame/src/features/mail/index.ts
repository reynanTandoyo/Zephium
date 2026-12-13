/** The mail feature's public surface: its full-window mode, loaded on first use. */
export const loadMailPage = () => import("./components/MailPage.svelte");
/** Mail's account and stored-mail controls, for the Settings page. */
export const loadMailSettings = () => import("./components/MailSettingsPage.svelte");
/** A message or a message being written in a window of its own (T-714). */
export const loadMailWindow = () => import("./components/MailWindow.svelte");
/** Mail's rules, on a Settings page of their own (T-916). */
export const loadMailRulesSettings = () => import("./components/MailRulesSettings.svelte");
/** The contacts saved by hand, on a Settings page of their own (T-916). */
export const loadMailContactsSettings = () => import("./components/ContactsEditor.svelte");
/** Mail encryption keys and certificates, on a Settings page of their own (T-916). */
export const loadMailEncryptionSettings = () => import("./components/EncryptionSettings.svelte");
