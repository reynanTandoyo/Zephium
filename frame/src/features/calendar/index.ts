/** The calendar feature's public surface: its full-window mode, loaded on first use. */
export const loadCalendarPage = () => import("./components/CalendarPage.svelte");
/** Calendar's account controls, for the Settings page. */
export const loadCalendarSettings = () => import("./components/CalendarSettingsPage.svelte");
