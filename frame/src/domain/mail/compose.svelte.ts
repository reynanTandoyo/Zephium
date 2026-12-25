import { commands } from "$shared/ipc/bindings";
import type {
  MailAccountV1,
  MailDraftV1,
  MailKeyStatusV1,
  MailOutgoingAttachmentV1,
  MailProtectionV1,
  MailWindowComposeV1,
} from "$shared/ipc/bindings";
import { callMail, READ_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";
import {
  buildDraft,
  bytesToBase64,
  draftCanTravel,
  MAX_ATTACHMENT_BYTES,
  MAX_TOTAL_ATTACHMENT_BYTES,
  safeFilename,
  signatureText,
  swapSignature,
  withSignature,
  type ComposeFields,
  type DraftCheck,
} from "./compose";
import { saveDraft, scheduleDraft, sendDraft } from "./upload";

/**
 * Where a message stands. `sent` is set only when the server accepted it; a
 * timeout leaves `failed` with an unknown outcome, never `sent`.
 */
export type ComposeState =
  | "editing"
  | "saving"
  /** Send was pressed; it goes out when the undo window ends (T-706). */
  | "waiting"
  | "sending"
  | "sent"
  /** Stored to go out later (T-706); nothing was sent yet. */
  | "scheduled"
  | "failed";

type ComposeAttachment = MailOutgoingAttachmentV1 & { size: number };

type ComposeProblem =
  | Extract<DraftCheck, { ok: false }>["problem"]
  | "attachment_too_large"
  /** The time picked for Send later has passed (T-706). */
  | "send_later_past";

/** Bytes a base64 text decodes to. */
function base64Size(text: string): number {
  const padding = text.endsWith("==") ? 2 : text.endsWith("=") ? 1 : 0;
  return Math.max(0, Math.floor((text.length * 3) / 4) - padding);
}

/**
 * How the body is written (T-698): plain text, rich text in the editor, or
 * Markdown source. Rich and Markdown messages are sent with an HTML part
 * (`html`, made by the editor) and `text` as their plain-text part.
 */
export type ComposeFormat = "plain" | "rich" | "markdown";

/** The longest undo window offered (T-706). */
const MAX_UNDO_SECONDS = 30;
/** Quiet time after the last edit before the draft is stored on its own (T-705). */
export const AUTOSAVE_DELAY_MS = 8_000;

/** One message being written. Rust stores drafts; this holds the text meanwhile. */
export class ComposeSession {
  account = $state("");
  to = $state("");
  cc = $state("");
  bcc = $state("");
  subject = $state("");
  text = $state("");
  format = $state<ComposeFormat>("plain");
  /** The HTML part for rich and Markdown messages; ignored for plain text. */
  html = $state<string | null>(null);
  attachments = $state.raw<readonly ComposeAttachment[]>([]);
  state = $state<ComposeState>("editing");
  failure = $state<MailFailure | null>(null);
  /** The {@link failure} came from saving the draft, not from sending (T-764). */
  failedSave = $state(false);
  problem = $state<ComposeProblem | null>(null);
  invalid = $state<readonly string[]>([]);
  /** The draft was stored on the server's Drafts folder since the last edit. */
  saved = $state(false);
  /** The last send ended without an answer, so it may have gone out. */
  unknownOutcome = $state(false);
  /** The Sent copy was stored along with the send. */
  savedCopy = $state(false);
  /** Seconds left before a waiting message goes out (T-706). */
  waitLeft = $state(0);
  /** When a scheduled message goes out, Unix seconds (T-706). */
  scheduledAt = $state<number | null>(null);
  private waitTimer: ReturnType<typeof setInterval> | null = null;
  /**
   * How the message is signed or encrypted when it goes out (T-712); null
   * sends it as it is. Drafts are stored without it.
   */
  protection = $state<MailProtectionV1 | null>(null);
  /** Which keys the chosen protection lacks, from the last {@link checkKeys}. */
  keyStatus = $state<MailKeyStatusV1 | null>(null);
  private keyCheck = 0;
  /** The last automatic save did not reach the server; a manual save still can. */
  autosaveFailed = $state(false);
  /** The Message-ID of the copy in Drafts, replaced by the next save and removed after sending. */
  private draftId = $state<string | null>(null);
  private autosaveTimer: ReturnType<typeof setTimeout> | null = null;
  /** Started empty but for the signature: no answer, no forward, no written draft. */
  readonly isNew: boolean;
  private readonly inReplyTo: string | null;
  private readonly references: string[];
  private signature: string;
  private lifetime = new AbortController();
  private generation = 0;

  constructor(
    fields: ComposeFields,
    private readonly accounts: () => readonly MailAccountV1[],
  ) {
    this.account = fields.account;
    this.to = fields.to;
    this.cc = fields.cc;
    this.bcc = fields.bcc;
    this.subject = fields.subject;
    this.text = fields.text;
    this.inReplyTo = fields.in_reply_to;
    this.references = fields.references;
    const own = this.accounts().find((a) => a.id === fields.account);
    this.signature = own ? signatureText(own) : "";
    this.isNew =
      fields.in_reply_to === null &&
      fields.references.length === 0 &&
      fields.text === withSignature("", this.signature);
  }

  get busy() {
    return this.state === "saving" || this.state === "sending" || this.state === "waiting";
  }
  /** Sent or scheduled: nothing more to do with this message here. */
  get done() {
    return this.state === "sent" || this.state === "scheduled";
  }
  get dirty() {
    return !this.saved && !this.done && Boolean(this.to || this.subject || this.text.trim());
  }

  /** A copy of this message is stored in the Drafts folder. */
  get stored() {
    return this.draftId !== null;
  }

  /** The Message-ID of the copy in Drafts, or null: the list row it is (T-765). */
  get draftMessageId(): string | null {
    return this.draftId;
  }

  /** Any edit means the stored draft is out of date; a quiet pause stores it again. */
  edited() {
    this.saved = false;
    this.problem = null;
    if (this.state === "failed") this.state = "editing";
    this.scheduleAutosave();
  }

  private scheduleAutosave() {
    if (this.autosaveTimer !== null) clearTimeout(this.autosaveTimer);
    this.autosaveTimer = setTimeout(() => {
      this.autosaveTimer = null;
      void this.autosave();
    }, AUTOSAVE_DELAY_MS);
  }

  /** Stores the draft without a visible state change; a refusal waits for the next edit. */
  private async autosave(): Promise<boolean> {
    if (!this.dirty || this.busy || this.done) return false;
    return this.saveDraft({ quiet: true });
  }

  /**
   * Stores unsaved text before the pane closes (Back, another conversation,
   * a new message): closing never loses what was written.
   */
  async flush(): Promise<boolean> {
    if (this.autosaveTimer !== null) {
      clearTimeout(this.autosaveTimer);
      this.autosaveTimer = null;
    }
    if (this.state === "waiting") return this.sendNow();
    if (!this.dirty || this.done) return true;
    return this.saveDraft({ quiet: true });
  }

  /** The person threw the message away: its stored copy goes too (best effort). */
  async discard(): Promise<void> {
    if (this.autosaveTimer !== null) {
      clearTimeout(this.autosaveTimer);
      this.autosaveTimer = null;
    }
    const id = this.draftId;
    this.draftId = null;
    if (id === null) return;
    await callMail(() => commands.mailDeleteDraft(this.account, id), WRITE_TIMEOUT);
  }

  /** The From picker changed: the signature follows the account. */
  setAccount(id: string) {
    if (id === this.account) return;
    const next = this.accounts().find((a) => a.id === id);
    if (!next) return;
    const signature = signatureText(next);
    this.text = swapSignature(this.text, this.signature, signature);
    this.signature = signature;
    this.account = id;
    this.edited();
  }

  private fields(): ComposeFields {
    return {
      account: this.account,
      to: this.to,
      cc: this.cc,
      bcc: this.bcc,
      subject: this.subject,
      text: this.text,
      in_reply_to: this.inReplyTo,
      references: this.references,
    };
  }

  private check(requireRecipient: boolean): DraftCheck {
    const attachments = this.attachments;
    return buildDraft(
      { ...this.fields(), html: this.format === "plain" ? null : this.html },
      attachments.map(({ filename, content_type, data_base64 }) => ({
        filename,
        content_type,
        data_base64,
      })),
      attachments.map((a) => a.size),
      requireRecipient,
    );
  }

  /** True when `size` more bytes still fit the per-file and total caps. */
  private fits(size: number): boolean {
    const used = this.attachments.reduce((sum, a) => sum + a.size, 0);
    if (size > MAX_ATTACHMENT_BYTES || used + size > MAX_TOTAL_ATTACHMENT_BYTES) {
      this.problem = "attachment_too_large";
      return false;
    }
    return true;
  }

  private add(attachment: ComposeAttachment) {
    this.attachments = [...this.attachments, attachment];
    this.edited();
  }

  /**
   * Reads a chosen, pasted or dropped-in-page file into the message, within
   * the size caps. `name` replaces a file's own name (a pasted screenshot is
   * just "image.png").
   */
  async attach(file: File, name?: string): Promise<boolean> {
    if (!this.fits(file.size)) return false;
    const bytes = new Uint8Array(await file.arrayBuffer());
    this.add({
      filename: safeFilename(name ?? file.name),
      content_type: file.type || "application/octet-stream",
      data_base64: bytesToBase64(bytes),
      size: bytes.length,
    });
    return true;
  }

  /**
   * Attaches a file the person dropped on the window (T-704). Rust reads it,
   * and only when it is one of the latest drop's paths.
   */
  async attachDropped(path: string): Promise<boolean> {
    const outcome = await callMail(() => commands.mailAttachDropped(path), READ_TIMEOUT);
    if (outcome.ok !== true) {
      if (outcome.ok === false && outcome.error === "too_large") {
        this.problem = "attachment_too_large";
      }
      return false;
    }
    const { filename, content_type, data_base64 } = outcome.value;
    const size = base64Size(data_base64);
    if (!this.fits(size)) return false;
    this.add({ filename: safeFilename(filename), content_type, data_base64, size });
    return true;
  }

  /**
   * Carries one attachment of the stored draft this message goes on from
   * back into it (T-743). It is the stored copy's own, so the message stays
   * as saved: no autosave follows.
   */
  async attachStored(folder: string, uid: number, part: number): Promise<boolean> {
    const outcome = await callMail(
      () => commands.mailDraftAttachment(this.account, folder, uid, part),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok !== true) {
      if (outcome.ok === false && outcome.error === "too_large") {
        this.problem = "attachment_too_large";
      }
      return false;
    }
    const { filename, content_type, data_base64 } = outcome.value;
    const size = base64Size(data_base64);
    if (!this.fits(size)) return false;
    this.attachments = [
      ...this.attachments,
      { filename: safeFilename(filename), content_type, data_base64, size },
    ];
    return true;
  }

  detach(index: number) {
    this.attachments = this.attachments.filter((_, at) => at !== index);
    this.edited();
  }

  /**
   * Stores the draft in the Drafts folder, replacing its earlier copy. A
   * quiet save (automatic, or on closing) shows no saving state, keeps
   * running when the pane closes, and on failure only sets `autosaveFailed`.
   */
  async saveDraft({ quiet = false }: { quiet?: boolean } = {}): Promise<boolean> {
    if (this.busy) return false;
    const checked = this.check(false);
    if (!checked.ok) return quiet ? false : this.refuse(checked);
    const wire = this.outgoing(checked.draft);
    if (!draftCanTravel(wire)) {
      if (quiet) this.autosaveFailed = true;
      return quiet ? false : this.refuseOversize();
    }
    if (!quiet) {
      this.state = "saving";
      this.failure = null;
      this.problem = null;
    }
    const generation = this.generation;
    const replaces = this.draftId;
    const account = this.account;
    // A draft set to encrypt is stored encrypted to the sender (T-751).
    const outcome = await saveDraft(
      account,
      wire,
      replaces,
      quiet ? undefined : this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (outcome.ok) this.draftId = outcome.value;
    if (generation !== this.generation) return outcome.ok;
    if (!outcome.ok) {
      if (quiet) {
        this.autosaveFailed = true;
        return false;
      }
      this.state = "failed";
      this.failure = outcome.error;
      this.failedSave = true;
      this.unknownOutcome = false;
      return false;
    }
    if (!quiet) this.state = "editing";
    this.autosaveFailed = false;
    this.saved = true;
    return true;
  }

  /**
   * Sends the message. With `undoSeconds`, it waits that long first (T-706):
   * nothing reaches the server until the wait ends, and {@link undoSend}
   * returns it to editing. `sent` follows the server's answer, never before.
   */
  async send({ undoSeconds = 0 }: { undoSeconds?: number } = {}): Promise<boolean> {
    if (this.busy || this.done) return false;
    const checked = this.check(true);
    if (!checked.ok) return this.refuse(checked);
    if (!draftCanTravel(this.outgoing(checked.draft))) return this.refuseOversize();
    const wait = Math.min(Math.max(Math.floor(undoSeconds), 0), MAX_UNDO_SECONDS);
    if (wait === 0) return this.dispatch();
    this.state = "waiting";
    this.failure = null;
    this.problem = null;
    this.waitLeft = wait;
    return new Promise<boolean>((resolve) => {
      this.waitDone = resolve;
      this.waitTimer = setInterval(() => {
        this.waitLeft -= 1;
        if (this.waitLeft <= 0) void this.sendNow();
      }, 1000);
    });
  }

  private waitDone: ((sent: boolean) => void) | null = null;

  private stopWaiting() {
    if (this.waitTimer !== null) clearInterval(this.waitTimer);
    this.waitTimer = null;
    this.waitLeft = 0;
    const done = this.waitDone;
    this.waitDone = null;
    return done;
  }

  /** The person took the message back while it waited: it was never sent. */
  undoSend() {
    if (this.state !== "waiting") return;
    const done = this.stopWaiting();
    this.state = "editing";
    done?.(false);
  }

  /** Ends the wait at once and sends (Send now, or the pane closing). */
  async sendNow(): Promise<boolean> {
    if (this.state !== "waiting") return false;
    const done = this.stopWaiting();
    this.state = "editing";
    const sent = await this.dispatch();
    done?.(sent);
    return sent;
  }

  /**
   * Stores the message to go out at `at` (T-706). The desktop keeps it sealed
   * and sends it while the app runs; its copy in Drafts goes, as after a send.
   */
  async schedule(at: Date): Promise<boolean> {
    if (this.busy || this.done) return false;
    const checked = this.check(true);
    if (!checked.ok) return this.refuse(checked);
    if (checked.draft.calendar) return false;
    const wire = this.outgoing(checked.draft);
    if (!draftCanTravel(wire)) return this.refuseOversize();
    this.state = "sending";
    this.failure = null;
    this.problem = null;
    const generation = this.generation;
    const sendAt = Math.floor(at.getTime() / 1000);
    const outcome = await scheduleDraft(this.account, wire, sendAt, this.lifetime.signal);
    if (generation !== this.generation || outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.state = "failed";
      this.failure = outcome.error;
      this.failedSave = false;
      return false;
    }
    this.state = "scheduled";
    this.scheduledAt = sendAt;
    this.forgetDraft();
    return true;
  }

  /** The message left this pane: its copy in Drafts is no longer wanted. */
  private forgetDraft() {
    if (this.autosaveTimer !== null) {
      clearTimeout(this.autosaveTimer);
      this.autosaveTimer = null;
    }
    const id = this.draftId;
    this.draftId = null;
    if (id !== null) {
      void callMail(() => commands.mailDeleteDraft(this.account, id), WRITE_TIMEOUT);
    }
  }

  private async dispatch(): Promise<boolean> {
    const checked = this.check(true);
    if (!checked.ok) return this.refuse(checked);
    const wire = this.outgoing(checked.draft);
    if (!draftCanTravel(wire)) return this.refuseOversize();
    this.state = "sending";
    this.failure = null;
    this.problem = null;
    this.unknownOutcome = false;
    const generation = this.generation;
    const outcome = await sendDraft(this.account, wire, this.lifetime.signal);
    if (generation !== this.generation || outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.state = "failed";
      this.failure = outcome.error;
      this.failedSave = false;
      this.unknownOutcome = outcome.error === "timeout";
      return false;
    }
    this.state = "sent";
    this.savedCopy = outcome.value.saved_copy;
    // The message went out: its draft copy is no longer wanted.
    this.forgetDraft();
    return true;
  }

  /** The draft as it goes out: with the chosen protection, except on an
   *  invitation answer, which stays readable to the organizer's calendar. */
  private outgoing(draft: MailDraftV1): MailDraftV1 {
    const protection = this.protection;
    if (protection === null || draft.calendar || (!protection.sign && !protection.encrypt)) {
      return draft;
    }
    return { ...draft, protection };
  }

  /** Chooses how the message is protected (T-712) and checks the keys for it. */
  protect(protection: MailProtectionV1 | null) {
    this.protection =
      protection !== null && (protection.sign || protection.encrypt) ? protection : null;
    void this.checkKeys();
  }

  /**
   * Asks which keys the chosen protection still lacks for the current
   * recipients. Only the newest answer is kept.
   */
  async checkKeys(): Promise<void> {
    const ticket = ++this.keyCheck;
    const protection = this.protection;
    if (protection === null) {
      this.keyStatus = null;
      return;
    }
    const checked = this.check(false);
    if (!checked.ok) return;
    const { to, cc, bcc } = checked.draft;
    const outcome = await callMail(
      () => commands.mailCryptoKeyStatus(this.account, to, cc, bcc, protection),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (ticket !== this.keyCheck || outcome.ok === "aborted") return;
    this.keyStatus = outcome.ok ? outcome.value : null;
  }

  /**
   * The message cannot cross to the host even in pieces (T-1147, T-1154): it is
   * past the host's size bound, has too many attachments, or its recipients and
   * subject alone overflow a command. Nothing is sent and the person is told.
   */
  private refuseOversize() {
    this.problem = "too_large";
    this.invalid = [];
    this.state = "editing";
    return false;
  }

  private refuse(checked: Extract<DraftCheck, { ok: false }>) {
    this.problem = checked.problem;
    this.invalid = checked.invalid;
    this.state = "editing";
    return false;
  }

  /** The message can move to a window of its own (T-714): being written, with
   *  no attachment or protection (T-712) to carry. */
  get movable() {
    return (
      (this.state === "editing" || this.state === "failed") &&
      this.attachments.length === 0 &&
      this.protection === null
    );
  }

  /** What a mail window needs to go on with this message (T-714). */
  handOff(): MailWindowComposeV1 {
    return {
      account: this.account,
      to: this.to,
      cc: this.cc,
      bcc: this.bcc,
      subject: this.subject,
      text: this.text,
      format: this.format,
      html: this.format === "plain" ? null : this.html,
      in_reply_to: this.inReplyTo,
      references: [...this.references],
      draft_id: this.draftId,
    };
  }

  /** Goes on with a message handed over from another window (T-714); its
   *  copy in Drafts stays the one this session replaces. */
  static resume(
    handed: MailWindowComposeV1,
    accounts: () => readonly MailAccountV1[],
  ): ComposeSession {
    const session = new ComposeSession(
      {
        account: handed.account,
        to: handed.to,
        cc: handed.cc,
        bcc: handed.bcc,
        subject: handed.subject,
        text: handed.text,
        in_reply_to: handed.in_reply_to,
        references: handed.references,
      },
      accounts,
    );
    if (handed.format === "rich" || handed.format === "markdown") {
      session.format = handed.format;
      session.html = handed.html;
    }
    session.draftId = handed.draft_id;
    return session;
  }

  dispose() {
    this.stopWaiting()?.(false);
    if (this.autosaveTimer !== null) {
      clearTimeout(this.autosaveTimer);
      this.autosaveTimer = null;
    }
    this.generation++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
    this.attachments = [];
  }
}
