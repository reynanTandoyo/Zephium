// Fork-owned (T-760): bounded fan-out of the per-folder mail reads.
import type { MailOutcome } from "./call";

/**
 * Requests one list read keeps in flight at once. The desktop admits a few
 * mail commands at a time and answers the rest `busy` at once, so a search
 * of every folder of every account fired together lost most of its server
 * answers and showed the saved hits as if Mail were offline (T-760). This
 * stays under the desktop's bound and leaves room for a click meanwhile.
 */
export const LIST_CONCURRENCY = 4;
/** Extra tries of a request the desktop answered `busy`. */
export const BUSY_RETRIES = 3;
/** Wait before the first retry of a `busy` answer; doubles each time. */
export const BUSY_RETRY_MS = 120;

/**
 * Runs `task` for every item with at most `limit` running at once. Items start
 * in their order and the results keep it, as `Promise.all` would.
 */
export async function mapBounded<T, R>(
  items: readonly T[],
  limit: number,
  task: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  const results = new Array<R>(items.length);
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const index = next++;
      results[index] = await task(items[index] as T, index);
    }
  };
  const width = Math.max(1, Math.min(Math.floor(limit), items.length));
  await Promise.all(Array.from({ length: width }, worker));
  return results;
}

type Answer<T> = MailOutcome<T> | { ok: "aborted" };

/**
 * Runs `request` and tries it again, after a short and growing wait, while
 * the desktop answers `busy`: busy means "not now", not a failed read. Any
 * other answer, an abort, or the last try's `busy` is returned as it is.
 */
export async function retryBusy<T>(
  request: () => Promise<Answer<T>>,
  signal?: AbortSignal,
  retries = BUSY_RETRIES,
  waitMs = BUSY_RETRY_MS,
): Promise<Answer<T>> {
  let answer = await request();
  for (let attempt = 0; attempt < retries; attempt++) {
    if (answer.ok !== false || answer.error !== "busy") return answer;
    if (!(await pause(waitMs * 2 ** attempt, signal))) return { ok: "aborted" };
    answer = await request();
  }
  return answer;
}

/** Waits `ms`; false when `signal` aborted first. */
function pause(ms: number, signal?: AbortSignal): Promise<boolean> {
  if (signal?.aborted) return Promise.resolve(false);
  return new Promise((resolve) => {
    const done = (finished: boolean) => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      resolve(finished);
    };
    const onAbort = () => done(false);
    const timer = setTimeout(() => done(true), ms);
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}
