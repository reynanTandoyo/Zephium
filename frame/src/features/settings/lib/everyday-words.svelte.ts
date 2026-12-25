/** The everyday search words, loaded with the first search and not at startup. */
let words = $state.raw<Readonly<Record<string, string>> | null>(null);
let loading: Promise<void> | null = null;

export function loadEverydayWords(): Promise<void> {
  loading ??= import("./search-words").then(
    (module) => {
      words = module.searchWords;
    },
    () => {
      // Titles and descriptions still match; the next search tries again.
      loading = null;
    },
  );
  return loading;
}

/** The extra words for a page or a setting; none until they are loaded. Reactive. */
export function everyday(id: string): string {
  void loadEverydayWords();
  const found = words?.[id];
  return found ? ` ${found}` : "";
}
