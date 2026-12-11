import { commands } from "$shared/ipc/bindings";
import type {
  MailCryptoImportV1,
  MailCryptoKeyV1,
  MailCryptoProtocolV1,
  MailCryptoToolsV1,
  MailProtectionV1,
} from "$shared/ipc/bindings";
import { callMail, READ_TIMEOUT, SLOW_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";

/** The longest pasted key or certificate taken (Rust caps imports at 1 MiB). */
export const MAX_PASTED_KEY = 1024 * 1024;

/** The protection choices offered while writing (T-712). */
type ProtectionChoice = "none" | `${MailCryptoProtocolV1}-${"sign" | "encrypt" | "both"}`;

/** The choice a protection stands for. */
export function protectionChoice(protection: MailProtectionV1 | null): ProtectionChoice {
  if (protection === null || (!protection.sign && !protection.encrypt)) return "none";
  const kind =
    protection.sign && protection.encrypt ? "both" : protection.sign ? "sign" : "encrypt";
  return `${protection.protocol}-${kind}`;
}

/** The protection a choice stands for; null for none or an unknown id. */
export function protectionOf(choice: string): MailProtectionV1 | null {
  const match = /^(openpgp|smime)-(sign|encrypt|both)$/.exec(choice);
  if (!match) return null;
  const protocol = match[1] as MailCryptoProtocolV1;
  const kind = match[2];
  return { protocol, sign: kind !== "encrypt", encrypt: kind !== "sign" };
}

/**
 * The keys and certificates GnuPG holds, for Mail settings (T-712). Rust owns
 * the keyring; this only lists what it answers and submits the person's
 * choices.
 */
export class MailCrypto {
  tools = $state<MailCryptoToolsV1 | null>(null);
  keys = $state.raw<Record<MailCryptoProtocolV1, readonly MailCryptoKeyV1[]>>({
    openpgp: [],
    smime: [],
  });
  loading = $state(false);
  busy = $state(false);
  failure = $state<MailFailure | null>(null);
  /** Listing the tools or keys failed; the page offers to ask again. */
  loadFailed = $state(false);
  /** What the last import did, for the status line. */
  imported = $state<MailCryptoImportV1 | null>(null);
  private lifetime = new AbortController();

  /** Some GnuPG tool is installed. */
  get available() {
    return Boolean(this.tools?.openpgp || this.tools?.smime);
  }

  async load(): Promise<void> {
    this.loading = true;
    this.loadFailed = false;
    const tools = await callMail(
      () => commands.mailCryptoTools(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (tools.ok === "aborted") return;
    if (!tools.ok) {
      this.loading = false;
      this.loadFailed = true;
      return;
    }
    this.tools = tools.value;
    await Promise.all(
      (["openpgp", "smime"] as const).filter((p) => tools.value[p]).map((p) => this.loadKeys(p)),
    );
    this.loading = false;
  }

  private async loadKeys(protocol: MailCryptoProtocolV1): Promise<void> {
    const outcome = await callMail(
      () => commands.mailCryptoKeys(protocol),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return;
    if (!outcome.ok) {
      this.loadFailed = true;
      return;
    }
    this.keys = { ...this.keys, [protocol]: outcome.value };
  }

  /** Runs one change, then lists the keys of that protocol again. */
  private async change<T>(
    protocol: MailCryptoProtocolV1,
    request: () => ReturnType<typeof callMail<T>>,
  ): Promise<T | null> {
    if (this.busy) return null;
    this.busy = true;
    this.failure = null;
    const outcome = await request();
    if (outcome.ok === "aborted") return null;
    this.busy = false;
    if (!outcome.ok) {
      this.failure = outcome.error;
      return null;
    }
    await this.loadKeys(protocol);
    return outcome.value;
  }

  /** Imports from a file the person picks; GnuPG asks for a passphrase itself. */
  async importFile(protocol: MailCryptoProtocolV1): Promise<void> {
    this.imported = null;
    const summary = await this.change(protocol, () =>
      callMail(() => commands.mailCryptoImportFile(protocol), SLOW_TIMEOUT, this.lifetime.signal),
    );
    if (summary) this.imported = summary;
  }

  /** Imports a pasted key or certificate. */
  async importText(protocol: MailCryptoProtocolV1, text: string): Promise<boolean> {
    this.imported = null;
    const trimmed = text.trim();
    if (!trimmed || trimmed.length > MAX_PASTED_KEY) {
      this.failure = trimmed ? "too_large" : "invalid_input";
      return false;
    }
    const summary = await this.change(protocol, () =>
      callMail(
        () => commands.mailCryptoImportText(protocol, trimmed),
        SLOW_TIMEOUT,
        this.lifetime.signal,
      ),
    );
    if (summary) this.imported = summary;
    return summary !== null;
  }

  /** Saves a public key or certificate where the person picks. */
  async exportKey(key: MailCryptoKeyV1): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.failure = null;
    const outcome = await callMail(
      () => commands.mailCryptoExport(key.protocol, key.fingerprint),
      SLOW_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return;
    this.busy = false;
    if (!outcome.ok) this.failure = outcome.error;
  }

  /** Removes someone else's key or certificate; Rust refuses an own one. */
  async remove(key: MailCryptoKeyV1): Promise<void> {
    await this.change(key.protocol, () =>
      callMail(
        () => commands.mailCryptoDelete(key.protocol, key.fingerprint),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      ),
    );
  }

  /** Marks a key as checked by the person, so mail can be encrypted to it. */
  async accept(key: MailCryptoKeyV1, accepted: boolean): Promise<void> {
    await this.change(key.protocol, () =>
      callMail(
        () => commands.mailCryptoAccept(key.fingerprint, accepted),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      ),
    );
  }

  /** Lets decrypted text be found by search on this computer, or forgets it. */
  async setSearch(on: boolean): Promise<void> {
    if (this.busy || !this.tools) return;
    this.busy = true;
    this.failure = null;
    const outcome = await callMail(
      () => commands.mailCryptoSetSearch(on),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return;
    this.busy = false;
    if (!outcome.ok) {
      this.failure = outcome.error;
      return;
    }
    this.tools = { ...this.tools, search: on };
    forgetCryptoTools();
  }

  dispose() {
    this.lifetime.abort();
  }
}

let toolsPromise: Promise<MailCryptoToolsV1 | null> | null = null;

/**
 * Which GnuPG tools are installed, asked once per page; a failed answer is
 * asked again next time.
 */
export function loadCryptoTools(): Promise<MailCryptoToolsV1 | null> {
  toolsPromise ??= callMail(() => commands.mailCryptoTools(), READ_TIMEOUT).then((outcome) => {
    if (outcome.ok === true) return outcome.value;
    toolsPromise = null;
    return null;
  });
  return toolsPromise;
}

/** Forgets the cached answer, after the tools or the search switch changed. */
function forgetCryptoTools() {
  toolsPromise = null;
}
