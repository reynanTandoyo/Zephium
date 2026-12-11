<!--
  The lock in the composer (T-712): sign, encrypt, or both, with OpenPGP or
  S/MIME, offered only for the GnuPG tools installed here. Loaded lazily by
  ComposePane, so Mail's first load carries none of it.
-->
<script lang="ts">
  import SquareLock02Icon from "@hugeicons/core-free-icons/SquareLock02Icon";
  import SquareUnlock02Icon from "@hugeicons/core-free-icons/SquareUnlock02Icon";
  import { protectionChoice, protectionOf } from "$domain/mail";
  import type { ComposeSession } from "$domain/mail";
  import type { MailCryptoToolsV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";

  let { compose, tools }: { compose: ComposeSession; tools: MailCryptoToolsV1 } = $props();

  const chosen = $derived(protectionChoice(compose.protection));
  const lockEntries = $derived.by<MenuEntry[]>(() => {
    const entries: MenuEntry[] = [
      {
        kind: "item",
        id: "none",
        label: m.mail_crypto_none(),
        radio: true,
        checked: chosen === "none",
      },
    ];
    for (const protocol of ["openpgp", "smime"] as const) {
      if (!tools[protocol]) continue;
      entries.push(
        { kind: "separator" },
        {
          kind: "heading",
          label: protocol === "openpgp" ? m.mail_crypto_openpgp() : m.mail_crypto_smime(),
        },
      );
      for (const [kind, label] of [
        ["sign", m.mail_crypto_sign()],
        ["encrypt", m.mail_crypto_encrypt()],
        ["both", m.mail_crypto_sign_encrypt()],
      ] as const) {
        const id = `${protocol}-${kind}`;
        entries.push({ kind: "item", id, label, radio: true, checked: chosen === id });
      }
    }
    return entries;
  });
  const lockLabel = $derived(
    compose.protection === null
      ? m.mail_crypto_menu()
      : m.mail_crypto_menu_on({ choice: protectionName(chosen) }),
  );

  function protectionName(choice: string): string {
    const protection = protectionOf(choice);
    if (protection === null) return m.mail_crypto_none();
    const protocol =
      protection.protocol === "openpgp" ? m.mail_crypto_openpgp() : m.mail_crypto_smime();
    const what =
      protection.sign && protection.encrypt
        ? m.mail_crypto_sign_encrypt()
        : protection.sign
          ? m.mail_crypto_sign()
          : m.mail_crypto_encrypt();
    return `${protocol}: ${what}`;
  }
</script>

<span class="lock">
  <Menu
    label={lockLabel}
    entries={lockEntries}
    triggerClass={compose.protection === null ? "mail-lock" : "mail-lock mail-lock-on"}
    onselect={(id) => compose.protect(protectionOf(id))}
  >
    {#snippet trigger()}<Icon
        icon={compose.protection === null ? SquareUnlock02Icon : SquareLock02Icon}
        size={16}
      />{/snippet}
  </Menu>
</span>

<style>
  .lock {
    display: inline-flex;
  }

  .lock :global(.mail-lock) {
    display: inline-grid;
    place-items: center;
    inline-size: 28px;
    block-size: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  /* On: the closed lock sits on a filled square, like a pressed toggle, so a
     protected message reads at a glance. */
  .lock :global(.mail-lock-on) {
    background: var(--color-fill-active);
  }

  .lock :global(.mail-lock:hover) {
    background: var(--color-fill-hover);
  }

  .lock :global(.mail-lock:focus-visible) {
    outline: 2px solid var(--color-ring);
  }
</style>
