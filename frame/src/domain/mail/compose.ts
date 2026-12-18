import type {
  MailAccountV1,
  MailAddressV1,
  MailBodyV1,
  MailDraftV1,
  MailOutgoingAttachmentV1,
  MailWindowComposeV1,
} from "$shared/ipc/bindings";
import { fitsIpcLimit, IPC_SAFE_BODY_BYTES } from "$shared/ipc/payload-limit";
import { formatAddress, formatAddresses, parseAddresses } from "./address";
import { formatDateTime } from "$domain/time";
import { baseSubject } from "./thread";

export type ComposeMode = "new" | "reply" | "reply_all" | "forward";

/** One attachment is at most this large, and a message at most the total. */
export const MAX_ATTACHMENT_BYTES = 15 * 1024 * 1024;
export const MAX_TOTAL_ATTACHMENT_BYTES = 20 * 1024 * 1024;
const MAX_RECIPIENTS = 100;

/**
 * What the draft itself may weigh as JSON in one command (T-1147). The host
 * drops any command body over 64 KiB and the call never settles, so a message
 * that does not fit is refused here instead. Leaves 2 KiB under the shared
 * safe size for the other arguments (account, replaced draft, send time).
 */
const MAIL_WIRE_BUDGET_BYTES = IPC_SAFE_BODY_BYTES - 2 * 1024;

/**
 * True when `draft` crosses to the host in one command. Counts characters
 * first (each is at least one byte), so an attachment of megabytes is refused
 * without serialising it.
 */
export function draftFitsWire(draft: MailDraftV1): boolean {
  let characters = draft.text.length + (draft.html?.length ?? 0);
  for (const attachment of draft.attachments) {
    characters += attachment.data_base64.length;
    if (characters > MAIL_WIRE_BUDGET_BYTES) return false;
  }
  if (characters > MAIL_WIRE_BUDGET_BYTES) return false;
  return fitsIpcLimit(draft, MAIL_WIRE_BUDGET_BYTES);
}

/** Attachments one message may carry through the staging commands (T-1154). */
const MAX_STAGED_ATTACHMENTS = 64;
/** The most text, HTML and attachment base64 the host accepts for one message. */
const MAX_STAGED_CHARACTERS = 48 * 1024 * 1024;

/**
 * The draft as it crosses in the last command of a staged upload (T-1154): the
 * large strings (text, HTML, each attachment's data) are emptied, because they
 * travel in pieces before it and the host joins them back.
 */
export function stagedSkeleton(draft: MailDraftV1): MailDraftV1 {
  return {
    ...draft,
    text: "",
    html: draft.html ? "" : draft.html,
    attachments: draft.attachments.map((attachment) => ({ ...attachment, data_base64: "" })),
  };
}

/**
 * True when the host can take `draft`: whole in one command, or in pieces with
 * the rest of it in one last command. False for a message past the host's size
 * bound, too many attachments, or recipients and subject that alone overflow a
 * command. (T-1154: this replaces the 64 KiB refusal of T-1147.)
 */
export function draftCanTravel(draft: MailDraftV1): boolean {
  // One bound for both ways, so whether a message sends never depends on how
  // small its attachments happen to be.
  if (draft.attachments.length > MAX_STAGED_ATTACHMENTS) return false;
  if (draftFitsWire(draft)) return true;
  let characters = draft.text.length + (draft.html?.length ?? 0);
  for (const attachment of draft.attachments) characters += attachment.data_base64.length;
  if (characters > MAX_STAGED_CHARACTERS) return false;
  return fitsIpcLimit(stagedSkeleton(draft), MAIL_WIRE_BUDGET_BYTES);
}

export type ComposeFields = {
  account: string;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  text: string;
  /** The HTML part of a rich or Markdown message (T-698); absent for plain text. */
  html?: string | null;
  in_reply_to: string | null;
  references: string[];
};

const SIGNATURE_MARK = "\n-- \n";

const ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
};

/** The text of an HTML signature: tags gone, line breaks kept, entities read. */
function htmlText(html: string): string {
  return html
    .replace(/<(script|style|head|title)\b[\s\S]*?<\/\1\s*>/giu, "")
    .replace(/<br\s*\/?>/giu, "\n")
    .replace(/<\/(?:p|div|tr|li|h[1-6]|table)\s*>/giu, "\n")
    .replace(/<[^>]*>/gu, "")
    .replace(/&(#x[0-9a-f]{1,6}|#\d{1,7}|[a-z]{2,6});/giu, (whole, name: string) => {
      if (name[0] === "#") {
        const code =
          name[1] === "x" || name[1] === "X" ? parseInt(name.slice(2), 16) : Number(name.slice(1));
        return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
      }
      return ENTITIES[name.toLowerCase()] ?? whole;
    })
    .replace(/[ \t]+\n/gu, "\n")
    .replace(/\n{3,}/gu, "\n\n")
    .trim();
}

/**
 * An account's signature as text (T-699), for plain-text and Markdown
 * messages: an HTML signature loses its tags; text and Markdown stay as written.
 */
export function signatureText(account: Pick<MailAccountV1, "signature" | "signature_format">) {
  return account.signature_format === "html" ? htmlText(account.signature) : account.signature;
}

/** Appends the account's signature, once, below the body (above quoted text). */
export function withSignature(text: string, signature: string, quoteAt?: number): string {
  const sig = signature.trim();
  if (!sig) return text;
  const block = `${SIGNATURE_MARK}${sig}\n`;
  if (text.includes(block)) return text;
  if (quoteAt !== undefined && quoteAt >= 0)
    return text.slice(0, quoteAt) + block + text.slice(quoteAt);
  return text + block;
}

/** Swaps one account's signature for another's when the From picker changes. */
export function swapSignature(text: string, from: string, to: string): string {
  const old = from.trim() ? `${SIGNATURE_MARK}${from.trim()}\n` : "";
  const next = to.trim() ? `${SIGNATURE_MARK}${to.trim()}\n` : "";
  if (old && text.includes(old)) return text.replace(old, next);
  return next ? withSignature(text, to) : text;
}

/** The original's date in the chosen date and time formats (T-738), such as
 *  `09.12.2026 21:36`, not the WebView locale's `12/9/2026, 9:36:31 PM`. */
const dateLine = (seconds: number | null) =>
  seconds === null ? "" : formatDateTime(new Date(seconds * 1000));

/** Quotes the original with `> ` and an attribution line, as a reply does. */
function quoteText(body: MailBodyV1): string {
  const header = body.header;
  const who = header.from[0] ? formatAddress(header.from[0]) : "";
  const when = dateLine(header.date);
  const attribution = [when, who].filter(Boolean).join(", ");
  const original = (body.text ?? header.snippet).replace(/\r\n?/gu, "\n").trimEnd();
  const quoted = original
    .split("\n")
    .map((line) => (line ? `> ${line}` : ">"))
    .join("\n");
  return `${attribution ? `${attribution} wrote:\n` : ""}${quoted}\n`;
}

function forwardText(body: MailBodyV1): string {
  const header = body.header;
  const lines = [
    "---------- Forwarded message ----------",
    `From: ${formatAddresses(header.from)}`,
    `Date: ${dateLine(header.date)}`,
    `Subject: ${header.subject}`,
    `To: ${formatAddresses(header.to)}`,
    "",
    (body.text ?? header.snippet).replace(/\r\n?/gu, "\n").trimEnd(),
  ];
  return lines.join("\n") + "\n";
}

const prefixed = (prefix: "Re" | "Fwd", subject: string) => {
  const base = baseSubject(subject) || subject;
  return `${prefix}: ${base}`;
};

const sameAddress = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** The words of an HTML part, with tags dropped and spaces folded. */
function wordsOf(html: string): string {
  return html
    .replace(/<(script|style)\b[\s\S]*?<\/\1>/giu, " ")
    .replace(/<[^>]*>/gu, " ")
    .replace(/&nbsp;/giu, " ")
    .replace(/&lt;/giu, "<")
    .replace(/&gt;/giu, ">")
    .replace(/&quot;/giu, '"')
    .replace(/&#39;|&apos;/giu, "'")
    .replace(/&amp;/giu, "&")
    .replace(/\s+/gu, " ")
    .trim();
}

/**
 * A stored draft taken up again (T-743): its recipients, subject, text and
 * format, and its Message-ID as the copy in Drafts that the next save
 * replaces and that sending removes. An HTML part that only repeats the
 * text (as the reader makes for plain mail) keeps the draft plain.
 */
export function draftCompose(account: string, draft: MailBodyV1): MailWindowComposeV1 {
  const header = draft.header;
  const text = (draft.text ?? "").replace(/\r\n?/gu, "\n");
  const html = draft.html && wordsOf(draft.html) !== wordsOf(text) ? draft.html : null;
  return {
    account,
    to: formatAddresses(header.to),
    cc: formatAddresses(header.cc),
    bcc: "",
    subject: header.subject,
    text: html && !text ? wordsOf(html) : text,
    format: html ? "rich" : "plain",
    html,
    in_reply_to: header.in_reply_to,
    references: [...header.references],
    draft_id: header.message_id,
  };
}

/** The fields a new message, reply, reply-all or forward starts with. */
export function composeFor(
  mode: ComposeMode,
  account: MailAccountV1,
  original?: MailBodyV1,
): ComposeFields {
  const blank: ComposeFields = {
    account: account.id,
    to: "",
    cc: "",
    bcc: "",
    subject: "",
    text: "",
    in_reply_to: null,
    references: [],
  };
  if (mode === "new" || !original)
    return { ...blank, text: withSignature("", signatureText(account)) };
  const header = original.header;
  const messageId = header.message_id;
  const references = [...header.references, ...(messageId ? [messageId] : [])];
  if (mode === "forward") {
    const text = `\n${forwardText(original)}`;
    return {
      ...blank,
      subject: prefixed("Fwd", header.subject),
      text: withSignature(text, signatureText(account), 0),
      references,
    };
  }
  const replyTo = original.reply_to.length ? original.reply_to : header.from;
  const mine = (address: MailAddressV1) => sameAddress(address.email, account.email);
  let to = replyTo.filter((address) => !mine(address));
  if (!to.length) to = [...replyTo];
  let cc: MailAddressV1[] = [];
  if (mode === "reply_all") {
    const seen = new Set(to.map((address) => address.email.toLowerCase()));
    cc = [...header.to, ...header.cc].filter((address) => {
      const key = address.email.toLowerCase();
      if (mine(address) || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  }
  return {
    ...blank,
    to: formatAddresses(to),
    cc: formatAddresses(cc),
    subject: prefixed("Re", header.subject),
    text: withSignature(`\n\n${quoteText(original)}`, signatureText(account), 0),
    in_reply_to: messageId,
    references,
  };
}

export type DraftCheck =
  | { ok: true; draft: MailDraftV1 }
  | {
      ok: false;
      problem: "no_recipient" | "invalid_address" | "too_many" | "too_large";
      invalid: string[];
    };

/** Builds the wire draft, or says why it cannot be sent. */
export function buildDraft(
  fields: ComposeFields,
  attachments: readonly MailOutgoingAttachmentV1[],
  sizes: readonly number[],
  requireRecipient: boolean,
): DraftCheck {
  const to = parseAddresses(fields.to);
  const cc = parseAddresses(fields.cc);
  const bcc = parseAddresses(fields.bcc);
  const invalid = [...to.invalid, ...cc.invalid, ...bcc.invalid];
  if (invalid.length) return { ok: false, problem: "invalid_address", invalid };
  const count = to.addresses.length + cc.addresses.length + bcc.addresses.length;
  if (count > MAX_RECIPIENTS) return { ok: false, problem: "too_many", invalid: [] };
  if (requireRecipient && count === 0) return { ok: false, problem: "no_recipient", invalid: [] };
  if (sizes.reduce((sum, size) => sum + size, 0) > MAX_TOTAL_ATTACHMENT_BYTES) {
    return { ok: false, problem: "too_large", invalid: [] };
  }
  return {
    ok: true,
    draft: {
      to: to.addresses,
      cc: cc.addresses,
      bcc: bcc.addresses,
      subject: fields.subject.trim(),
      text: fields.text,
      html: fields.html ?? null,
      attachments: [...attachments],
      in_reply_to: fields.in_reply_to,
      references: fields.references,
    },
  };
}

/** Base64 of bytes, in chunks so a large file does not overflow the call stack. */
export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  for (let at = 0; at < bytes.length; at += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  }
  return btoa(binary);
}

/** A bare file name: no folders, no control characters, bounded. */
export function safeFilename(name: string): string {
  // eslint-disable-next-line no-control-regex
  const cleaned = name.replace(/[\u0000-\u001f\u007f"<>:|?*\\/]/gu, "_").trim();
  return (cleaned || "attachment").slice(0, 180);
}
