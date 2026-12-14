export {
  openReader,
  closeReader,
  updateReaderPrefs,
  looksLikeArticleUrl,
  readerState,
  type ReaderFont,
  type ReaderSize,
  type ReaderWidth,
  type ReaderTheme,
  type ReaderPrefs,
} from "./lib/reader-state.svelte";

export const loadReaderView = () => import("./components/ReaderView.svelte");
