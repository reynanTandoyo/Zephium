/**
 * Zephium's own CPU, memory and GPU use (T-837). Native measures only while
 * asked: this polls every two seconds while at least one view (the side panel or
 * the full page) retains it, and tells native to stop when the last one lets
 * go, so nothing is measured while Resources is closed.
 */
import { commands, type ResourcesView } from "$shared/ipc/bindings";
import { observe } from "$shared/lib/observe";

export type ResourcesStatus = "idle" | "measuring" | "ready" | "unsupported" | "failed";

/** How often a sample is asked for while open. Reading and drawing the numbers
 *  costs work itself, so not more often than a person can read them. */
export const SAMPLE_EVERY = 2000;
/** A sample that has not answered in this long counts as failed. */
const SAMPLE_WITHIN = 3000;
/** Failures in a row before the view says it cannot read. */
const FAILURE_LIMIT = 3;
/** Bounded history of total memory samples (one every two seconds, 1 minute). */
export const MEMORY_HISTORY_LIMIT = 30;

let latest = $state.raw<ResourcesView | null>(null);
let samples = $state.raw<number[]>([]);
let state = $state<ResourcesStatus>("idle");
let users = 0;
let timer: ReturnType<typeof setInterval> | null = null;
/** Bumped by every start and stop, so a late reply is dropped. */
let generation = 0;
/** The generation whose sample is in flight, so a tick never stacks a second one. */
let flying = -1;
let failures = 0;

export const view = () => latest;
export const history = () => samples;
export const status = () => state;

function stopTimer() {
  if (timer !== null) clearInterval(timer);
  timer = null;
}

function fail() {
  failures += 1;
  if (failures >= FAILURE_LIMIT) state = "failed";
}

async function sample(started: number) {
  if (flying === started) return;
  flying = started;
  // An async call runs at once and turns a throw into a rejection.
  const reply = await observe((async () => commands.resourcesSample())(), SAMPLE_WITHIN);
  if (flying === started) flying = -1;
  if (started !== generation) return;
  const answer = reply.state === "received" ? reply.value : undefined;
  switch (answer?.status) {
    case "ok":
      if (!answer.view) {
        fail();
        break;
      }
      failures = 0;
      latest = answer.view;
      samples = [...samples, answer.view.total.memory_bytes ?? 0].slice(-MEMORY_HISTORY_LIMIT);
      state = "ready";
      break;
    case "unsupported":
      state = "unsupported";
      stopTimer();
      break;
    case "busy":
      // The last view stays; the next tick asks again.
      break;
    default:
      // Unavailable, a timeout or an answer that is not one: keep the last view.
      fail();
  }
}

/** One more view needs the numbers. The first one starts the measuring. */
export function retain() {
  users += 1;
  if (users > 1) return;
  const started = ++generation;
  failures = 0;
  state = "measuring";
  void sample(started);
  timer = setInterval(() => void sample(started), SAMPLE_EVERY);
}

/** A view is done. The last one stops the measuring and tells native. */
export function release() {
  if (users === 0) return;
  users -= 1;
  if (users > 0) return;
  generation += 1;
  flying = -1;
  stopTimer();
  latest = null;
  samples = [];
  state = "idle";
  void (async () => commands.resourcesStop())().catch(() => {});
}
