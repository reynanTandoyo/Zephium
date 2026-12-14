// The toolbar loads only while a Glance is open, so it stays out of the
// browser's startup code.
export const loadGlanceBar = () => import("./components/GlanceBar.svelte");
