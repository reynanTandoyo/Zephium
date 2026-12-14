import { MailStore } from "./mail.svelte";
import { clearSanitizeCache } from "./sanitize-client";

const IDLE_DISPOSE_MS = 15 * 60 * 1000;
/**
 * How long Mail stays hidden before its message bodies are let go: a quick
 * trip to another mode comes back to the same open message at once.
 */
const RELEASE_BODIES_MS = 60 * 1000;
const MAX_STORES = 4;

type Entry = {
  store: MailStore;
  timer: ReturnType<typeof setTimeout> | null;
  bodiesTimer: ReturnType<typeof setTimeout> | null;
  releasedAt: number | null;
  createdAt: number;
};

const cache = new Map<string, Entry>();
let seq = 0;

function clearTimers(entry: Entry) {
  if (entry.timer !== null) clearTimeout(entry.timer);
  if (entry.bodiesTimer !== null) clearTimeout(entry.bodiesTimer);
  entry.timer = null;
  entry.bodiesTimer = null;
}

function evict(profileId: string) {
  const entry = cache.get(profileId);
  if (!entry) return;
  clearTimers(entry);
  cache.delete(profileId);
  entry.store.dispose();
}

function evictOldestIfFull() {
  if (cache.size < MAX_STORES) return;
  let victim: string | null = null;
  let oldestReleased = Number.POSITIVE_INFINITY;
  for (const [id, entry] of cache) {
    if (entry.releasedAt !== null && entry.releasedAt < oldestReleased) {
      oldestReleased = entry.releasedAt;
      victim = id;
    }
  }
  if (victim === null) {
    let oldestCreated = Number.POSITIVE_INFINITY;
    for (const [id, entry] of cache) {
      if (entry.createdAt < oldestCreated) {
        oldestCreated = entry.createdAt;
        victim = id;
      }
    }
  }
  if (victim !== null) evict(victim);
}

/** Returns the cached MailStore for `profileId`, creating one if needed. */
export function mailStoreFor(profileId: string): MailStore {
  const existing = cache.get(profileId);
  if (existing) return existing.store;
  evictOldestIfFull();
  const entry: Entry = {
    store: new MailStore(),
    timer: null,
    bodiesTimer: null,
    releasedAt: null,
    createdAt: ++seq,
  };
  cache.set(profileId, entry);
  return entry.store;
}

/** Cancels the pending body release and idle disposal for `profileId`. */
export function holdMailStore(profileId: string): void {
  const entry = cache.get(profileId);
  if (!entry) return;
  clearTimers(entry);
  entry.releasedAt = null;
}

/**
 * Releases heavy message bodies once Mail has stayed hidden for a minute and
 * starts the 15-minute idle disposal timer for `profileId` (T-943).
 */
export function releaseMailStore(profileId: string): void {
  const entry = cache.get(profileId);
  if (!entry) return;
  clearTimers(entry);
  entry.bodiesTimer = setTimeout(() => {
    entry.bodiesTimer = null;
    entry.store.releaseBodies();
    clearSanitizeCache();
  }, RELEASE_BODIES_MS);
  entry.releasedAt = ++seq;
  entry.timer = setTimeout(() => {
    evict(profileId);
  }, IDLE_DISPOSE_MS);
}

export type MailStoreDisposeReason =
  "mail_disabled" | "private_window" | "profile_changed" | "cache_cleared" | "account_removed";

/**
 * Immediately disposes and forgets every cached Mail store without waiting for
 * idle timers. `keep` names a store (or the profile whose store) that stays:
 * the one a surface is showing right now and has already emptied itself.
 */
export function disposeMailStores(
  _reason: MailStoreDisposeReason,
  keep?: MailStore | string | null,
): void {
  for (const [id, entry] of [...cache]) {
    if (keep !== undefined && keep !== null && (keep === id || keep === entry.store)) continue;
    evict(id);
  }
  if (cache.size === 0) clearSanitizeCache();
}

/** Immediately disposes and removes every cached Mail store (for tests and profile removal). */
export function disposeAllMailStores(): void {
  for (const id of [...cache.keys()]) {
    evict(id);
  }
  clearSanitizeCache();
}
