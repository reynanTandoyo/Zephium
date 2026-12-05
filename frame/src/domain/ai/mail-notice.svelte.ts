import { SvelteSet } from "svelte/reactivity";
import { commands } from "$shared/ipc/bindings";

/** Longest AI app name Rust admits for the notice, in UTF-8 bytes. */
const MAX_APP_BYTES = 64;

// Control characters (C0, DEL and C1) are refused, as Rust's `char::is_control`.
const control = (char: string) => {
  const code = char.codePointAt(0) ?? 0;
  return code < 0x20 || (code >= 0x7f && code <= 0x9f);
};

const usable = (app: string) =>
  app.length > 0 &&
  new TextEncoder().encode(app).length <= MAX_APP_BYTES &&
  !Array.from(app).some(control);

/** Apps whose Mail ask Rust refused with `mail_notice_required`, this session. */
const waiting = new SvelteSet<string>();

/**
 * Whether the Mail notice must be shown for an AI app. Rust keeps the consent
 * (`page_assist_mail_notice_accept`) and refuses a mail attach until it has
 * it; this only remembers that Rust asked, so the panel shows the card. In
 * memory only: nothing is saved, and the frame never decides on its own.
 */
export const mailNotice = {
  /** True after a Mail ask for `app` was refused with `mail_notice_required`. */
  needed: (app: string): boolean => waiting.has(app),
  /** Records Rust's `mail_notice_required` refusal for `app`. */
  refused(app: string) {
    if (usable(app)) waiting.add(app);
  },
  /** Sends the person's yes; true only when Rust recorded it. */
  async accept(app: string): Promise<boolean> {
    if (!usable(app)) return false;
    const accepted = await commands.pageAssistMailNoticeAccept({ app }).catch(() => false);
    if (accepted) waiting.delete(app);
    return accepted;
  },
  /** Forgets every refusal, as when the session ends. */
  reset() {
    waiting.clear();
  },
};
