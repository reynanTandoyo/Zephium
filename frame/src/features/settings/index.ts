export * as preview from "./lib/preview.svelte";
export const loadSettings = () => import("./components/Settings.svelte");
/** The side list with every setting's name; loaded with Settings, not at startup. */
export const loadSettingsNavigation = () => import("./components/SettingsNavigation.svelte");
export { handleNativeSection } from "./lib/settings-state.svelte";
export const loadClearSiteData = () => import("./components/ClearSiteData.svelte");
