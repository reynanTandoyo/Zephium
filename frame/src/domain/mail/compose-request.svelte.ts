/**
 * Text that Mail should put in a new draft, waiting for compose to take it
 * (T-456): a reply an AI app wrote for the person. It is only ever a draft; the
 * person reads it and sends it, so nothing here sends mail. The text is cut to
 * 24 KiB of UTF-8, never inside a character, before it waits.
 */
export const MAX_COMPOSE_TEXT_BYTES = 24 * 1024;

const encoder = new TextEncoder();

/** The longest prefix of `text` whose UTF-8 form fits in `bytes`; a character is never split. */
export function cutToBytes(text: string, bytes: number): string {
  let used = 0;
  let end = 0;
  for (const char of text) {
    used += encoder.encode(char).byteLength;
    if (used > bytes) break;
    end += char.length;
  }
  return text.slice(0, end);
}

export class ComposeRequest {
  private waiting = $state.raw<string | null>(null);

  /** Replaces whatever waits: a second request is the newer one. */
  set({ text }: { text: string }) {
    this.waiting = cutToBytes(text, MAX_COMPOSE_TEXT_BYTES);
  }

  /** The text waiting for a draft, or null when none does. */
  pending(): string | null {
    return this.waiting;
  }

  /** Takes the waiting text, leaving none: a draft is opened once per request. */
  take(): string | null {
    const text = this.waiting;
    this.waiting = null;
    return text;
  }
}

/** The app's one place for a reply waiting to become a draft. */
export const composeRequest = new ComposeRequest();
