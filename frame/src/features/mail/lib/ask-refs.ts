import type { MailRefV1, MailScopeV1 } from "$shared/ipc/bindings";
import type { MailRow } from "$domain/mail";

/** Most messages one Ask names; Rust refuses more (`PAGE_ASSIST_MAX_MAIL_REFS`). */
export const MAX_ASK_REFS = 50;
/** Longest subject shown on the panel's mail chip. Display only; never sent. */
const MAX_ASK_LABEL_CHARS = 120;

/** What Mail hands the Ask panel: typed ids and a label to show, never mail text. */
type MailAskRefs = {
  scope: MailScopeV1;
  refs: MailRefV1[];
  /** The subject, cut, for the interface only; Rust reads the mail itself. */
  label: string;
};

export type MailAskInput = {
  /** The message open in the reading pane, when one is. */
  open: { row: MailRow } | null;
  /** The rows of the open message's conversation, in any order. */
  threadRows: readonly MailRow[];
  /** The rows the person chose in the list. */
  selectedRows: readonly MailRow[];
};

// Only these three fields of a row ever leave this function.
const refOf = (row: MailRow): MailRefV1 => ({
  account: row.account,
  folder: row.folder,
  uid: row.message.uid,
});

const labelOf = (row: MailRow | undefined) =>
  Array.from(row?.message.subject.trim() ?? "")
    .slice(0, MAX_ASK_LABEL_CHARS)
    .join("");

const newestFirst = (rows: readonly MailRow[]) =>
  [...rows].sort((a, b) => (b.message.date ?? 0) - (a.message.date ?? 0));

/**
 * Names the mail the person pointed at. Several chosen rows are a selection;
 * an open message with more of its conversation is a thread (the open message
 * first, as Rust reads the first one in full and only headers of the rest,
 * then the others newest first); otherwise the open message alone. At most
 * fifty ids; null when nothing is open or chosen.
 */
export function mailAskRefs(input: MailAskInput): MailAskRefs | null {
  const { open, threadRows, selectedRows } = input;
  if (selectedRows.length > 1) {
    const rows = newestFirst(selectedRows).slice(0, MAX_ASK_REFS);
    return { scope: "selection", refs: rows.map(refOf), label: labelOf(rows[0]) };
  }
  const row = open?.row ?? selectedRows[0];
  if (!row) return null;
  const others = newestFirst(threadRows.filter((other) => other.key !== row.key));
  if (open && others.length) {
    const rows = [row, ...others].slice(0, MAX_ASK_REFS);
    return { scope: "thread", refs: rows.map(refOf), label: labelOf(row) };
  }
  return { scope: "message", refs: [refOf(row)], label: labelOf(row) };
}
