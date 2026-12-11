<!--
  How a received message was protected (T-712): encrypted with OpenPGP or
  S/MIME, its signature and what GnuPG said about it, or why it could not be
  opened. The signer's name is the key's own text and is shown as text only.
-->
<script lang="ts">
  import SquareLock02Icon from "@hugeicons/core-free-icons/SquareLock02Icon";
  import CheckmarkBadge01Icon from "@hugeicons/core-free-icons/CheckmarkBadge01Icon";
  import Alert02Icon from "@hugeicons/core-free-icons/Alert02Icon";
  import type {
    MailCryptoProblemV1,
    MailMessageSecurityV1,
    MailSignatureV1,
  } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";

  let { security }: { security: MailMessageSecurityV1 } = $props();

  const protocol = $derived(
    security.protocol === "openpgp" ? m.mail_crypto_openpgp() : m.mail_crypto_smime(),
  );

  /** The signer as the person reads it: their name, else an address, else the key. */
  function signerName(signature: MailSignatureV1): string {
    const name = signature.signer?.trim();
    if (name) return name.slice(0, 200);
    if (signature.signer_emails[0]) return signature.signer_emails[0];
    return shortFingerprint(signature.fingerprint);
  }

  function shortFingerprint(fingerprint: string | null): string {
    if (!fingerprint) return m.mail_crypto_unknown_signer();
    return fingerprint.slice(-16).replace(/(.{4})(?=.)/g, "$1 ");
  }

  function problemText(problem: MailCryptoProblemV1): string {
    switch (problem) {
      case "no_tool":
        return m.mail_crypto_problem_no_tool();
      case "no_secret_key":
        return m.mail_crypto_problem_no_secret_key();
      case "cancelled":
        return m.mail_crypto_problem_cancelled();
      case "timeout":
        return m.mail_crypto_problem_timeout();
      case "malformed":
        return m.mail_crypto_problem_malformed();
      case "too_large":
        return m.mail_crypto_problem_too_large();
      default:
        return m.mail_crypto_problem_failed();
    }
  }

  type Line = { tone: "good" | "warn" | "bad" | "plain"; text: string };

  const signatureLine = $derived.by<Line | null>(() => {
    const signature = security.signature;
    if (!signature) return null;
    const signer = signerName(signature);
    switch (signature.state) {
      case "good":
        if (!signature.matches_sender) {
          return { tone: "warn", text: m.mail_crypto_signed_other({ signer }) };
        }
        return signature.trusted
          ? { tone: "good", text: m.mail_crypto_signed({ signer }) }
          : { tone: "warn", text: m.mail_crypto_signed_unverified({ signer }) };
      case "bad":
        return { tone: "bad", text: m.mail_crypto_signature_bad() };
      case "expired":
        return { tone: "warn", text: m.mail_crypto_signature_expired({ signer }) };
      case "expired_key":
        return { tone: "warn", text: m.mail_crypto_key_expired({ signer }) };
      case "revoked":
        return { tone: "bad", text: m.mail_crypto_key_revoked({ signer }) };
      case "unknown_key":
        return {
          tone: "warn",
          text: m.mail_crypto_key_unknown({ key: shortFingerprint(signature.fingerprint) }),
        };
      default:
        return { tone: "warn", text: m.mail_crypto_signature_error() };
    }
  });

  const lines = $derived.by<Line[]>(() => {
    const out: Line[] = [];
    if (security.encrypted) {
      out.push(
        security.problem
          ? {
              tone: "bad",
              text: m.mail_crypto_not_opened({ protocol, reason: problemText(security.problem) }),
            }
          : { tone: "plain", text: m.mail_crypto_encrypted({ protocol }) },
      );
    } else if (security.problem && !security.signature) {
      out.push({
        tone: "warn",
        text: m.mail_crypto_not_checked({ protocol, reason: problemText(security.problem) }),
      });
    }
    if (signatureLine) out.push(signatureLine);
    return out;
  });
</script>

{#if lines.length}
  <div class="security" data-print-skip role="status" data-testid="mail-security">
    {#each lines as line (line.text)}
      <p class="line" data-tone={line.tone}>
        <Icon
          icon={line.tone === "good"
            ? CheckmarkBadge01Icon
            : line.tone === "plain"
              ? SquareLock02Icon
              : Alert02Icon}
          size={16}
        />
        <span>{line.text}</span>
      </p>
    {/each}
  </div>
{/if}

<style>
  .security {
    display: grid;
    gap: 4px;
    margin: 0;
    padding: 8px 20px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-fill);
    font-size: var(--text-label);
  }

  .line {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .line :global(svg) {
    flex: none;
    margin-block-start: 1px;
  }

  .line[data-tone="good"] {
    color: var(--color-success);
  }

  .line[data-tone="warn"] {
    color: var(--color-warning);
  }

  .line[data-tone="bad"] {
    color: var(--color-danger);
  }
</style>
