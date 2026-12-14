import { sanitizeMailHtml, type SanitizeOptions } from "./sanitize";

type SanitizedMail = ReturnType<typeof sanitizeMailHtml>;

/** One message's markup and images, as the worker is asked to clean them. */
export type SanitizeRequest = { id: number; html: string; options: SanitizeOptions };
/** The worker's answer to the request with the same id. */
export type SanitizeReply = { id: number; result?: SanitizedMail; error?: string };

/** A worker that has not answered in this time is given up and the main thread cleans instead. */
const TIMEOUT_MS = 3_000;
/** The most recent results, so switching back to a message does not clean it again. */
const CACHE_SIZE = 8;

type Pending = {
  resolve: (value: SanitizedMail) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

/** A cleaned copy, with the markup it came from. */
type Cached = { html: string; result: SanitizedMail };

const cache = new Map<string, Cached>();
const waiting = new Map<number, Pending>();
/** undefined: not started yet; null: unavailable for the rest of the session. */
let thread: Worker | null | undefined;
let nextId = 0;
/** The newest request. An answer to an older one is stale and is not shown. */
let latest = 0;

const optionsKey = (options: SanitizeOptions) =>
  JSON.stringify({
    inline: [...(options.inline ?? new Map<string, string>()).entries()],
    remote: [...(options.remoteImages ?? new Map<string, string>()).entries()],
  });

function onReply(event: MessageEvent<SanitizeReply>) {
  const pending = waiting.get(event.data.id);
  if (!pending) return;
  waiting.delete(event.data.id);
  clearTimeout(pending.timer);
  if (event.data.result) pending.resolve(event.data.result);
  else pending.reject(new Error(event.data.error ?? "sanitize"));
}

/** The worker is no longer trusted: stop it, and let every waiting request clean on the main thread. */
function retire() {
  const worker = thread;
  thread = null;
  worker?.terminate();
  for (const [id, pending] of waiting) {
    waiting.delete(id);
    clearTimeout(pending.timer);
    pending.reject(new Error("worker"));
  }
}

/** The worker, started on first use; null when this browser has none or it could not start. */
function start(): Worker | null {
  if (thread !== undefined) return thread;
  thread = null;
  try {
    if (typeof Worker === "undefined") return null;
    const worker = new Worker(new URL("./sanitize-worker.ts", import.meta.url), { type: "module" });
    worker.addEventListener("message", onReply);
    worker.addEventListener("error", retire);
    thread = worker;
    return worker;
  } catch {
    return null;
  }
}

function ask(worker: Worker, html: string, options: SanitizeOptions): Promise<SanitizedMail> {
  return new Promise((resolve, reject) => {
    const id = ++nextId;
    const timer = setTimeout(retire, TIMEOUT_MS);
    waiting.set(id, { resolve, reject, timer });
    try {
      worker.postMessage({ id, html, options } satisfies SanitizeRequest);
    } catch (error) {
      waiting.delete(id);
      clearTimeout(timer);
      reject(error instanceof Error ? error : new Error("post"));
    }
  });
}

async function cleanOff(html: string, options: SanitizeOptions): Promise<SanitizedMail> {
  const worker = start();
  if (worker) {
    try {
      return await ask(worker, html, options);
    } catch {
      // The worker failed, stalled or refused the message: the main thread cleans it below.
    }
  }
  return sanitizeMailHtml(html, options);
}

function remember(key: string, value: Cached) {
  cache.delete(key);
  cache.set(key, value);
  if (cache.size > CACHE_SIZE) cache.delete(cache.keys().next().value!);
}

/**
 * Cleans a message's HTML in a worker, so a large message does not freeze the
 * reader (T-412). Falls back to the synchronous sanitiser when there is no
 * worker, when it fails, or when it takes longer than three seconds. The
 * answer is null when a newer message was asked for meanwhile: the caller
 * shows the newer one. The last eight answers are kept by message key.
 */
export async function sanitizeAsync(
  html: string,
  options: SanitizeOptions,
  key: string,
): Promise<SanitizedMail | null> {
  const ticket = ++latest;
  const cacheKey = `${key}\n${optionsKey(options)}`;
  // The markup is checked as well as the key: a key can name different content (T-465).
  const hit = cache.get(cacheKey);
  let result: SanitizedMail;
  if (hit && hit.html === html) {
    remember(cacheKey, hit);
    result = hit.result;
  } else {
    result = await cleanOff(html, options);
    remember(cacheKey, { html, result });
  }
  return ticket === latest ? result : null;
}

/**
 * Drops cached sanitized HTML and terminates the idle worker when leaving
 * Mail or disposing stores (T-943). A subsequent call starts a fresh worker.
 */
export function clearSanitizeCache(): void {
  cache.clear();
  if (thread && waiting.size === 0) {
    thread.terminate();
    thread = undefined;
  }
}
