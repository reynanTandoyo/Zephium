import { commands } from "$shared/ipc/bindings";
import type { MailAccountV1, MailOutgoingAttachmentV1 } from "$shared/ipc/bindings";
import { callMail, READ_TIMEOUT, SLOW_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";
import {
  buildDraft,
  bytesToBase64,
  MAX_ATTACHMENT_BYTES,
  MAX_TOTAL_ATTACHMENT_BYTES,
  safeFilename,
  signatureText,
  swapSignature,
  type ComposeFields,
  type DraftCheck,
} from "./compose";

/**
 * Where a message stands. `sent` is set only when the server accepted it; a
 * timeout leaves `failed` with an unknown outcome, never `sent`.
 */
export type ComposeState = "editing" | "saving" | "sending" | "sent" | "failed";

type ComposeAttachment = MailOutgoingAttachmentV1 & { size: number };

type ComposeProblem = Extract<DraftCheck, { ok: false }>["problem"] | "attachment_too_large";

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
  problem = $state<ComposeProblem | null>(null);
  invalid = $state<readonly string[]>([]);
  /** The draft was stored on the server's Drafts folder since the last edit. */
  saved = $state(false);
  /** The last send ended without an answer, so it may have gone out. */
  unknownOutcome = $state(false);
  /** The Sent copy was stored along with the send. */
  savedCopy = $state(false);
  /** The last automatic save did not reach the server; a manual save still can. */
  autosaveFailed = $state(false);
  /** The Message-ID of the copy in Drafts, replaced by the next save and removed after sending. */
  private draftId: string | null = null;
  private autosaveTimer: ReturnType<typeof setTimeout> | null = null;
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
  }

  get busy() {
    return this.state === "saving" || this.state === "sending";
  }
  get dirty() {
    return (
      !this.saved && this.state !== "sent" && Boolean(this.to || this.subject || this.text.trim())
    );
  }

  /** A copy of this message is stored in the Drafts folder. */
  get stored() {
    return this.draftId !== null;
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
    if (!this.dirty || this.busy || this.state === "sent") return false;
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
    if (!this.dirty || this.state === "sent") return true;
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
    if (!quiet) {
      this.state = "saving";
      this.failure = null;
      this.problem = null;
    }
    const generation = this.generation;
    const replaces = this.draftId;
    const account = this.account;
    const outcome = await callMail(
      () => commands.mailSaveDraft(account, checked.draft, replaces),
      WRITE_TIMEOUT,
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
      return false;
    }
    if (!quiet) this.state = "editing";
    this.autosaveFailed = false;
    this.saved = true;
    return true;
  }

  /** Sends the message. `sent` follows the server's answer, never before. */
  async send(): Promise<boolean> {
    if (this.busy || this.state === "sent") return false;
    const checked = this.check(true);
    if (!checked.ok) return this.refuse(checked);
    this.state = "sending";
    this.failure = null;
    this.problem = null;
    this.unknownOutcome = false;
    const generation = this.generation;
    const outcome = await callMail(
      () => commands.mailSend(this.account, checked.draft),
      SLOW_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation || outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.state = "failed";
      this.failure = outcome.error;
      this.unknownOutcome = outcome.error === "timeout";
      return false;
    }
    this.state = "sent";
    this.savedCopy = outcome.value.saved_copy;
    if (this.autosaveTimer !== null) {
      clearTimeout(this.autosaveTimer);
      this.autosaveTimer = null;
    }
    // The message went out: its draft copy is no longer wanted.
    const id = this.draftId;
    this.draftId = null;
    if (id !== null) {
      void callMail(() => commands.mailDeleteDraft(this.account, id), WRITE_TIMEOUT);
    }
    return true;
  }

  private refuse(checked: Extract<DraftCheck, { ok: false }>) {
    this.problem = checked.problem;
    this.invalid = checked.invalid;
    this.state = "editing";
    return false;
  }

  dispose() {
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
