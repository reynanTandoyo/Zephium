export { translateActiveTab, translateState } from "$session/translate.svelte";
// The bar holds a language Select (bits-ui): it loads only once a page is
// being translated, so it stays out of the browser's startup requests.
export const loadTranslateBar = () => import("./components/TranslateBar.svelte");
