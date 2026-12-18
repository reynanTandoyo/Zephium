import { commands } from "$shared/ipc/bindings";
import type { MailDraftV1, MailSendOutcomeV1 } from "$shared/ipc/bindings";
import { fitsIpcLimit, ipcTextPieces, IPC_PIECE_UNITS } from "$shared/ipc/payload-limit";
import { callMail, READ_TIMEOUT, SLOW_TIMEOUT, WRITE_TIMEOUT, type MailOutcome } from "./call";
import { draftFitsWire, stagedSkeleton } from "./compose";

/**
 * Sending, saving and scheduling a message of any size (T-1154).
 *
 * The host takes one command only up to 64 KiB, so a message that does not fit
 * crosses in pieces: the text, the HTML and each attachment's base64 go to a
 * staging area on the host, in order, and the `_staged` twin of the command
 * then carries the rest of the draft. A message that fits goes in one command,
 * as before. Every request settles explicitly; a failed upload is dropped on
 * the host and reported with the host's own reason.
 */

type Outcome<T> = MailOutcome<T> | { ok: "aborted" };

/** Slots of the host's staging area: the text, the HTML, then one per attachment. */
const SLOT_TEXT = 0;
const SLOT_HTML = 1;
const SLOT_FIRST_ATTACHMENT = 2;

/** Base64 is plain ASCII, so a piece of it is as long in bytes as in units. */
const ATTACHMENT_PIECE_UNITS = 48 * 1024;

/** The longest id and counter the host can send back; measures a piece's envelope. */
const SAMPLE_UPLOAD_ID = "u000000000000000000000000";

/** Cuts `text` into pieces that each fit one command, in order, none cut inside a pair. */
function piecesThatFit(text: string, units: number): string[] {
  const out: string[] = [];
  for (const piece of ipcTextPieces(text, units)) {
    const envelope = { upload: SAMPLE_UPLOAD_ID, slot: 4294967295, seq: 4294967295, piece };
    if (piece.length <= 2 || fitsIpcLimit(envelope)) out.push(piece);
    else out.push(...piecesThatFit(piece, Math.ceil(piece.length / 2)));
  }
  return out;
}

function dropUpload(upload: string) {
  void callMail(() => commands.mailUploadCancel(upload), READ_TIMEOUT);
}

/**
 * Stages the large strings of `wire`, runs `finish` with the staging id and
 * the rest of the draft, and drops the staging area when `finish` did not
 * succeed (the host already consumed it when it did).
 */
async function viaStaging<T>(
  wire: MailDraftV1,
  signal: AbortSignal | undefined,
  finish: (upload: string, skeleton: MailDraftV1) => Promise<Outcome<T>>,
): Promise<Outcome<T>> {
  const begun = await callMail(() => commands.mailUploadBegin(), WRITE_TIMEOUT, signal);
  if (begun.ok !== true) return begun;
  const upload = begun.value;
  const parts: { slot: number; text: string; units: number }[] = [
    { slot: SLOT_TEXT, text: wire.text, units: IPC_PIECE_UNITS },
    { slot: SLOT_HTML, text: wire.html ?? "", units: IPC_PIECE_UNITS },
    ...wire.attachments.map((attachment, index) => ({
      slot: SLOT_FIRST_ATTACHMENT + index,
      text: attachment.data_base64,
      units: ATTACHMENT_PIECE_UNITS,
    })),
  ];
  let seq = 0;
  for (const part of parts) {
    for (const piece of piecesThatFit(part.text, part.units)) {
      const at = seq;
      seq += 1;
      const sent = await callMail(
        () => commands.mailUploadPiece(upload, part.slot, at, piece),
        WRITE_TIMEOUT,
        signal,
      );
      if (sent.ok !== true) {
        dropUpload(upload);
        return sent;
      }
    }
  }
  const result = await finish(upload, stagedSkeleton(wire));
  if (result.ok !== true) dropUpload(upload);
  return result;
}

/** `mail_send` for a draft of any size. */
export function sendDraft(
  account: string,
  wire: MailDraftV1,
  signal?: AbortSignal,
): Promise<Outcome<MailSendOutcomeV1>> {
  if (draftFitsWire(wire)) {
    return callMail(() => commands.mailSend(account, wire), SLOW_TIMEOUT, signal);
  }
  return viaStaging(wire, signal, (upload, skeleton) =>
    callMail(() => commands.mailSendStaged(account, upload, skeleton), SLOW_TIMEOUT, signal),
  );
}

/** `mail_save_draft` for a draft of any size. */
export function saveDraft(
  account: string,
  wire: MailDraftV1,
  replaces: string | null,
  signal?: AbortSignal,
): Promise<Outcome<string>> {
  if (draftFitsWire(wire)) {
    return callMail(() => commands.mailSaveDraft(account, wire, replaces), WRITE_TIMEOUT, signal);
  }
  return viaStaging(wire, signal, (upload, skeleton) =>
    callMail(
      () => commands.mailSaveDraftStaged(account, upload, skeleton, replaces),
      WRITE_TIMEOUT,
      signal,
    ),
  );
}

/** `mail_schedule_send` for a draft of any size. */
export function scheduleDraft(
  account: string,
  wire: MailDraftV1,
  sendAt: number,
  signal?: AbortSignal,
): Promise<Outcome<string>> {
  if (draftFitsWire(wire)) {
    return callMail(() => commands.mailScheduleSend(account, wire, sendAt), WRITE_TIMEOUT, signal);
  }
  return viaStaging(wire, signal, (upload, skeleton) =>
    callMail(
      () => commands.mailScheduleSendStaged(account, upload, skeleton, sendAt),
      WRITE_TIMEOUT,
      signal,
    ),
  );
}
