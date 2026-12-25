/**
 * Small UI choices that survive a restart (fork T-936): a folded rail, a
 * folded Mail folder, the last calendar. The privileged frame gets a fresh
 * WebView2 profile on every run, so the frame's own storage cannot hold them.
 * They live in one bounded native preference, `ui.remembered`, a JSON object of
 * short string values that Rust validates.
 *
 * The map loads on first use and fills in reactively when the read settles, so
 * a store created at startup shows its default until then and never blocks.
 * Changes apply at once, write back coalesced after a short pause and flush
 * when the page hides. A refused or unavailable read leaves the defaults.
 * Admission is not durable success: the value stays in memory either way.
 */
import { SvelteMap } from "svelte/reactivity";
import { commands } from "$shared/ipc/bindings";

const SETTING = "ui.remembered";
const WRITE_DELAY_MS = 300;
/** Mirrors `zephium_core::remembered`; Rust refuses anything beyond these. */
const MAX_ENTRIES = 64;
const MAX_KEY_BYTES = 64;
const MAX_VALUE_CHARS = 4096;
const MAX_BYTES = 16 * 1024;
const KEY_SHAPE = /^[a-z0-9._:-]+$/;

const entries = new SvelteMap<string, string>();
/** Local changes the native setting does not hold yet; null removes the key. */
const dirty = new SvelteMap<string, string | null>();
let loading: Promise<void> | null = null;
let loaded = $state(false);
let timer: ReturnType<typeof setTimeout> | undefined;
let writing: Promise<void> | null = null;
let hooked = false;

function keyOk(key: string) {
  return key.length <= MAX_KEY_BYTES && KEY_SHAPE.test(key);
}

/** The usable entries of a stored value; anything unreadable gives none. */
function parse(raw: string | null | undefined): [string, string][] {
  const found: [string, string][] = [];
  if (!raw) return found;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return found;
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === "string" && value.length <= MAX_VALUE_CHARS && keyOk(key)) {
        found.push([key, value]);
      }
    }
  } catch {
    /* A broken stored value means nothing is remembered. */
  }
  return found;
}

/** The text to store: the base with the batch applied, within Rust's bounds. */
function compose(base: [string, string][], batch: ReadonlyMap<string, string | null>): string {
  const next = base.filter(([key]) => !batch.has(key));
  for (const [key, value] of batch) if (value !== null) next.push([key, value]);
  const text = () => JSON.stringify(Object.fromEntries(next));
  let out = text();
  // Drop the oldest entries that are not part of this change until it fits.
  while (next.length > MAX_ENTRIES || new TextEncoder().encode(out).length > MAX_BYTES) {
    const oldest = next.findIndex(([key]) => !batch.has(key));
    if (next.length === 0) break;
    next.splice(Math.max(oldest, 0), 1);
    out = text();
  }
  return out;
}

async function load(): Promise<void> {
  try {
    const stored = parse(await commands.settingGet(SETTING));
    loaded = true;
    for (const [key, value] of stored) if (!dirty.has(key)) entries.set(key, value);
  } catch {
    /* Unavailable: the defaults stay and a later write merges before it writes. */
  }
}

function start(): Promise<void> {
  if (!loading) {
    loading = load();
    if (!hooked && typeof globalThis.addEventListener === "function") {
      hooked = true;
      globalThis.addEventListener("pagehide", () => void flush(false));
      globalThis.addEventListener("visibilitychange", () => {
        if (globalThis.document?.visibilityState === "hidden") void flush(false);
      });
    }
  }
  return loading;
}

async function write(merge: boolean): Promise<void> {
  if (dirty.size === 0) return;
  const batch = new SvelteMap(dirty);
  let base: [string, string][];
  if (merge) {
    try {
      // Another window may have written since this one loaded: keep its keys.
      base = parse(await commands.settingGet(SETTING));
    } catch {
      if (!loaded) return;
      base = [...entries];
    }
  } else base = [...entries];
  const text = compose(base, batch);
  try {
    const admission = await commands.settingSet(SETTING, text);
    if (!admission.accepted) return;
  } catch {
    return;
  }
  for (const [key, value] of batch) {
    if (dirty.get(key) === value) dirty.delete(key);
  }
}

async function flush(merge: boolean): Promise<void> {
  clearTimeout(timer);
  // A hiding page cannot wait for an earlier write; it sends what it has now.
  if (merge && writing) await writing;
  if (dirty.size === 0) return;
  const current = write(merge);
  writing = current;
  try {
    await current;
  } finally {
    if (writing === current) writing = null;
  }
}

function schedule() {
  clearTimeout(timer);
  timer = setTimeout(() => void flush(true), WRITE_DELAY_MS);
}

/** The stored values have arrived: a missing key really means "no choice yet". */
export function ready(): boolean {
  void start();
  return loaded;
}

/** A remembered value, or null when there is none. Reactive. */
export function get(key: string): string | null {
  void start();
  return entries.get(key) ?? null;
}

/** Remembers a value; a key or value Rust would refuse is not kept. */
export function set(key: string, value: string): void {
  if (!keyOk(key) || value.length > MAX_VALUE_CHARS) return;
  void start();
  entries.set(key, value);
  dirty.set(key, value);
  schedule();
}

/** Forgets a value. */
export function remove(key: string): void {
  if (!keyOk(key)) return;
  void start();
  entries.delete(key);
  dirty.set(key, null);
  schedule();
}

/** Resolves when the first read and every pending write have settled. */
export async function settled(): Promise<void> {
  await start();
  while (dirty.size > 0) {
    const before = dirty.size;
    await flush(true);
    if (dirty.size >= before) break;
  }
}

/** Forgets everything held in memory (tests, and a window that reloads). */
export function dispose(): void {
  clearTimeout(timer);
  entries.clear();
  dirty.clear();
  loading = null;
  loaded = false;
  writing = null;
}
