import { commands } from "$shared/ipc/bindings";

let open = 0;
let reported: boolean | null = null;
let sending = false;
let waiters: (() => void)[] = [];

function report() {
  // One report per task, so a dialog that closes as another opens does not
  // flap the layout.
  queueMicrotask(send);
}

/** One report at a time, so the shell hears them in order. */
function send() {
  const next = open > 0;
  if (sending) return;
  if (next === reported) {
    wake();
    return;
  }
  sending = true;
  commands.chromeModal(next).then(
    () => {
      reported = next;
      sending = false;
      send();
    },
    () => {
      reported = null;
      sending = false;
      wake();
    },
  );
}

function wake() {
  const done = waiters;
  waiters = [];
  for (const resolve of done) resolve();
}

/**
 * Resolves once the shell has heard the latest dialog state, so work that
 * needs the page back on the screen (a capture) waits for it. Also resolves
 * when the report fails: nothing better will follow.
 */
export function chromeModalSettled(): Promise<void> {
  return new Promise((resolve) => {
    waiters.push(resolve);
    report();
  });
}

/**
 * Holds pages off the screen while one of the browser's own dialogs is open
 * over the window: pages are native views above the chrome, and would hide
 * it. Returns the release.
 */
export function holdChromeModal(): () => void {
  open += 1;
  report();
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    open -= 1;
    report();
  };
}
