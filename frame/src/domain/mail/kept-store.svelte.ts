import { untrack } from "svelte";
import { preferences } from "$domain/preferences";
import { profiles } from "$domain/profiles";
import { tabs } from "$domain/tabs";
import { onMailCacheCleared, type MailStore } from "./mail.svelte";
import { disposeMailStores, mailStoreFor } from "./store-cache";

let guarding = false;

/**
 * Starts, once, the watch that empties the kept Mail stores whenever what they
 * hold may no longer stay in memory (T-534): Mail switched off, a private
 * window in front (DEC-008), the stored mail cleared, or another profile in
 * this window. Idle timers still drop a store that is merely left alone.
 */
export function guardMailStores(): void {
  if (guarding) return;
  guarding = true;
  void profiles.retain();
  $effect.root(() => {
    $effect(() => {
      if (preferences.value("mail.enabled") === "false") {
        untrack(() => disposeMailStores("mail_disabled"));
      }
    });
    $effect(() => {
      if (profiles.inPrivate() || tabs.profile()?.kind === "incognito") {
        untrack(() => disposeMailStores("private_window"));
      }
    });
    let last: string | null | undefined;
    $effect(() => {
      const id = tabs.profile()?.id ?? null;
      const before = last;
      last = id;
      // The new profile's own store, if a page already made it, stays.
      if (before !== undefined && before !== id) {
        untrack(() => disposeMailStores("profile_changed", id));
      }
    });
  });
  // The store that cleared the cache has forgotten its own rows already.
  onMailCacheCleared((store) => disposeMailStores("cache_cleared", store));
}

/**
 * The profile's kept store. A store first made while a page is mounting would
 * have its derived values owned by that page and go stale once it closes, so
 * it is made under its own root. The root holds no effects, so it is never
 * torn down; the cache disposes the store itself.
 */
export function keptMailStore(profileId: string): MailStore {
  guardMailStores();
  let store: MailStore | undefined;
  $effect.root(() => {
    store = mailStoreFor(profileId);
  });
  return store!;
}
