import * as m from "$shared/i18n/messages";
import { IS_WINDOWS } from "$shared/platform";

/**
 * Fork (T-786, DEC-080): what sleeping tabs do on this platform. On Windows a
 * sleeping tab is frozen in place and keeps its page, history, scroll and typed
 * text; only a tab with nothing to lose is unloaded and reloads on return.
 * Unsaved input only prevents the unload, not the freeze. On macOS a tab is
 * shown asleep only once it is unloaded, so it reloads when you return.
 */
export function sleepHelp(): string {
  return IS_WINDOWS ? m.pref_performance_sleep_help_windows() : m.pref_performance_sleep_help();
}

export function sleepAfterHelp(): string {
  return IS_WINDOWS ? m.pref_performance_after_help_windows() : m.pref_performance_after_help();
}
