import type { MailRefV1, MailScopeV1 } from "$shared/ipc/bindings";

/** The preset prompts Mail can start the Ask panel with. */
type AskPreset =
  | "summarize"
  | "draft_reply"
  | "translate"
  | "explain"
  | "extract"
  | "suggest"
  | "sort_label"
  | "find";

/** Mail named by ids, with a subject label to show. Never mail text. */
type AskMailContext = { scope: MailScopeV1; refs: MailRefV1[]; label: string };

export type AskRequest = { preset: AskPreset; mail: AskMailContext };

const MAX_REFS = 50;
const MAX_LABEL_CHARS = 120;
const PRESETS: readonly AskPreset[] = [
  "summarize",
  "draft_reply",
  "translate",
  "explain",
  "extract",
  "suggest",
  "sort_label",
  "find",
];
const SCOPES: readonly MailScopeV1[] = ["message", "thread", "selection"];

// Rebuilt field by field, so nothing but the ids and a short label is held,
// whatever object the caller passed in.
function copy(request: AskRequest): AskRequest | null {
  const { preset, mail } = request;
  if (!PRESETS.includes(preset) || !SCOPES.includes(mail.scope)) return null;
  const refs = mail.refs.slice(0, MAX_REFS).map(({ account, folder, uid }) => ({
    account,
    folder,
    uid,
  }));
  if (!refs.length) return null;
  const label = Array.from(mail.label).slice(0, MAX_LABEL_CHARS).join("");
  return { preset, mail: { scope: mail.scope, refs, label } };
}

let current = $state.raw<AskRequest | null>(null);

/**
 * Where Mail asks the Ask panel to start with a preset and the mail it points
 * at. One request at a time, in memory only (never saved); a second set
 * replaces the first. The panel takes it once.
 */
export const askRequest = {
  set(request: AskRequest) {
    current = copy(request);
  },
  /** The waiting request, reactive. */
  pending: (): AskRequest | null => current,
  /** Returns the waiting request and clears it. */
  take(): AskRequest | null {
    const taken = current;
    current = null;
    return taken;
  },
  clear() {
    current = null;
  },
};
