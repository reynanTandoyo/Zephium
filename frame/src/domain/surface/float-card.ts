import { commands, type FloatAnchorV1, type FloatCardV1 } from "$shared/ipc/bindings";

/**
 * Whether a card this module opened is still up, as far as this module knows.
 * The shell may close a card on its own (Escape, an outside click, focus), so
 * a later close can reach a card that is already gone; the shell ignores it.
 */
let open = false;

/**
 * Calls run one after another, so a close asked while an open is still in
 * flight waits for the open's answer and then closes the card it opened.
 */
let queue: Promise<unknown> = Promise.resolve();

function serial<T>(task: () => Promise<T>): Promise<T> {
  const run = queue.then(task);
  queue = run.catch(() => undefined);
  return run;
}

/**
 * Asks the shell to float a card over the page. Resolves true when the shell
 * admitted it; the card shows once its window has laid out. A refusal or a
 * failed call resolves false and never throws.
 */
export function openFloatCard(card: FloatCardV1, anchor: FloatAnchorV1): Promise<boolean> {
  return serial(async () => {
    try {
      const admitted = await commands.floatCardOpen(card, anchor);
      // A refusal leaves the flag as it was: the shell may still show an
      // earlier card, and a close with nothing open is harmless.
      if (admitted) open = true;
      return admitted;
    } catch {
      return false;
    }
  });
}

/**
 * Closes the card this module opened. Sends nothing when no card is open.
 * Resolves true once nothing is left open from here, and false when the shell
 * could not be told; the flag stays set so a later close retries.
 */
export function closeFloatCard(): Promise<boolean> {
  return serial(async () => {
    if (!open) return true;
    try {
      await commands.floatCardClose(null);
      open = false;
      return true;
    } catch {
      return false;
    }
  });
}
