import { commands, type PageTranslateOutcomeV1 } from "$shared/ipc/bindings";
import { getLocale } from "$shared/i18n/runtime";
import { defaultTarget } from "./translate-languages";

/** What the translate bar shows for one tab. */
export type TranslateView =
  | { phase: "working"; target: string; url: string | null }
  | {
      phase: "translated" | "original";
      target: string;
      source: string | null;
      partial: boolean;
      url: string | null;
    }
  | { phase: "notice"; outcome: Exclude<PageTranslateOutcomeV1, "translated">; target: string };

const MAX_TABS = 64;

/** The language the person last translated into; the interface language until then. */
let lastTarget: string | null = null;

let views = $state<Record<string, TranslateView>>({});
/** Bumped by every start and close, so a late answer for a closed bar is dropped. */
const serials: Record<string, number> = {};

function bump(tab: string): number {
  const next = (serials[tab] ?? 0) + 1;
  serials[tab] = next;
  return next;
}

function set(tab: string, view: TranslateView | null) {
  const next = { ...views };
  if (view === null) delete next[tab];
  else if (Object.keys(next).length < MAX_TABS || tab in next) next[tab] = view;
  views = next;
}

/**
 * Translates `tab`'s visible text into `target` in place. Resolves with the
 * outcome; the bar follows `translateState`. `url` is the address the page had,
 * so the bar can end when the tab navigates.
 */
export async function translatePage(
  tab: string | null | undefined,
  target: string,
  url: string | null = null,
): Promise<PageTranslateOutcomeV1 | null> {
  if (!tab) return null;
  // One pass per page at a time: a second request while one runs would only
  // be refused as busy and take the bar away from the pass that is working.
  if (views[tab]?.phase === "working") return null;
  lastTarget = target;
  const serial = bump(tab);
  set(tab, { phase: "working", target, url });
  try {
    const result = await commands.pageTranslateRun(tab, target);
    if (serials[tab] !== serial) return null;
    if (result.outcome === "translated") {
      set(tab, {
        phase: "translated",
        target,
        source: result.source_lang,
        partial: result.partial,
        url,
      });
    } else {
      set(tab, { phase: "notice", outcome: result.outcome, target });
    }
    return result.outcome;
  } catch {
    if (serials[tab] !== serial) return null;
    set(tab, { phase: "notice", outcome: "failed", target });
    return "failed";
  }
}

/**
 * Shows the bar for a pass the AI finished in `tab`; the page is already
 * translated, so nothing is asked of the model. A pass the button started
 * and that is still working keeps its own bar.
 */
export function adoptTranslation(
  tab: string,
  done: { target: string; source: string | null; partial: boolean },
  url: string | null,
): void {
  if (views[tab]?.phase === "working") return;
  bump(tab);
  set(tab, { phase: "translated", ...done, url });
}

/** The "Translate page" command: into the last chosen language, else the interface language. */
export function translateActiveTab(
  tab: string | null | undefined,
  url: string | null = null,
): Promise<PageTranslateOutcomeV1 | null> {
  return translatePage(tab, lastTarget ?? defaultTarget(getLocale()), url);
}

/** Switches between the original text and the translation without another model call. */
export async function showTranslated(tab: string, translated: boolean): Promise<void> {
  const view = views[tab];
  if (view?.phase !== "translated" && view?.phase !== "original") return;
  const ok = await commands.pageTranslateShow(tab, translated).catch(() => false);
  const current = views[tab];
  if (!ok || (current?.phase !== "translated" && current?.phase !== "original")) {
    // The page no longer holds the translation (it navigated or rewrote itself).
    if (!ok) set(tab, null);
    return;
  }
  set(tab, { ...current, phase: translated ? "translated" : "original" });
}

/** Restores the original text and removes the bar. Safe to call twice. */
export async function closeTranslate(tab: string | null | undefined): Promise<void> {
  if (!tab) return;
  bump(tab);
  const had = views[tab];
  set(tab, null);
  if (had === undefined || had.phase === "notice") return;
  try {
    await commands.pageTranslateClose(tab);
  } catch {
    // The page is gone or navigated; there is nothing to restore.
  }
}

export const translateState = {
  view: (tab: string | null | undefined): TranslateView | null =>
    tab ? (views[tab] ?? null) : null,
};
