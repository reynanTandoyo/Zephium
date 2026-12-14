export {
  translatePage,
  translateActiveTab,
  showTranslated,
  closeTranslate,
  translateState,
  type TranslateView,
} from "./lib/translate-state.svelte";
export {
  defaultTarget,
  languageName,
  TRANSLATE_TARGETS,
  type TranslateTarget,
} from "./lib/languages";
export { default as TranslateBar } from "./components/TranslateBar.svelte";
