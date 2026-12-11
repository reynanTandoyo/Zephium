<!--
  Encryption in Mail settings (T-712): whether GnuPG is installed, the OpenPGP
  keys and S/MIME certificates in its keyring, importing (a file or pasted
  text), exporting, removing someone else's key, accepting an OpenPGP key
  after comparing its fingerprint, and whether decrypted mail can be searched
  on this computer. GnuPG holds the keys and asks for passphrases itself.
-->
<script lang="ts">
  import { onDestroy } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { MailCryptoKeyV1, MailCryptoProtocolV1 } from "$shared/ipc/bindings";
  import { MailCrypto, MAX_PASTED_KEY } from "$domain/mail";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import Switch from "$shared/ui/Switch";
  import TextArea from "$shared/ui/TextArea";
  import { reasonText } from "../lib/text";

  /** Rows drawn per protocol; the filter finds the rest. */
  const SHOWN = 100;

  const crypto = new MailCrypto();
  onDestroy(() => crypto.dispose());
  void crypto.load();

  let query = $state("");
  let pasting = $state<MailCryptoProtocolV1 | null>(null);
  let pasted = $state("");
  /** The key whose removal waits for a second press. */
  let removing = $state<string | null>(null);

  const protocols = $derived(
    (["openpgp", "smime"] as const).filter((protocol) => crypto.tools?.[protocol]),
  );

  function shown(protocol: MailCryptoProtocolV1): readonly MailCryptoKeyV1[] {
    const wanted = query.trim().toLowerCase();
    const keys = crypto.keys[protocol];
    const matching = wanted
      ? keys.filter(
          (key) =>
            key.fingerprint.toLowerCase().includes(wanted.replace(/\s+/g, "")) ||
            key.user_ids.some((id) => id.toLowerCase().includes(wanted)),
        )
      : keys;
    return matching.slice(0, SHOWN);
  }

  function title(protocol: MailCryptoProtocolV1) {
    return protocol === "openpgp" ? m.mail_crypto_keys_openpgp() : m.mail_crypto_keys_smime();
  }

  function grouped(fingerprint: string) {
    return fingerprint.replace(/(.{4})(?=.)/g, "$1 ");
  }

  function stateText(key: MailCryptoKeyV1): string | null {
    switch (key.state) {
      case "expired":
        return m.mail_crypto_state_expired();
      case "revoked":
        return m.mail_crypto_state_revoked();
      case "disabled":
      case "invalid":
        return m.mail_crypto_state_unusable();
      default:
        return null;
    }
  }

  async function importPasted() {
    if (pasting === null) return;
    if (await crypto.importText(pasting, pasted)) {
      pasted = "";
      pasting = null;
    }
  }
</script>

<section class="crypto" aria-labelledby="mail-crypto-title">
  <h3 id="mail-crypto-title">{m.mail_crypto_title()}</h3>
  <p class="muted">{m.mail_crypto_explain()}</p>

  {#if crypto.loadFailed}
    <p class="muted">{m.mail_crypto_load_failed()}</p>
    <div class="bar"><Button onclick={() => void crypto.load()}>{m.mail_retry()}</Button></div>
  {/if}
  {#if crypto.loading && !crypto.tools}
    <p class="muted" role="status">{m.mail_loading()}</p>
  {:else if crypto.tools && !crypto.available}
    <p>{m.mail_crypto_no_gnupg()}</p>
    <div class="bar"><Button onclick={() => void crypto.load()}>{m.mail_retry()}</Button></div>
  {:else if crypto.tools}
    <Switch
      label={m.mail_crypto_search()}
      description={m.mail_crypto_search_hint()}
      checked={crypto.tools.search}
      disabled={crypto.busy}
      onchange={(on) => void crypto.setSearch(on)}
    />

    {#if crypto.keys.openpgp.length + crypto.keys.smime.length > 5}
      <Field
        label={m.mail_crypto_find()}
        labelHidden
        placeholder={m.mail_crypto_find()}
        spellcheck={false}
        autocomplete="off"
        value={query}
        oninput={(event) => (query = event.currentTarget.value)}
      />
    {/if}

    {#each protocols as protocol (protocol)}
      <section class="protocol" aria-label={title(protocol)}>
        <h4>{title(protocol)}</h4>
        <div class="bar">
          <Button disabled={crypto.busy} onclick={() => void crypto.importFile(protocol)}>
            {m.mail_crypto_import_file()}
          </Button>
          <Button
            variant="ghost"
            disabled={crypto.busy}
            onclick={() => {
              pasting = pasting === protocol ? null : protocol;
              pasted = "";
            }}
          >
            {m.mail_crypto_import_paste()}
          </Button>
        </div>
        {#if pasting === protocol}
          <div class="paste">
            <TextArea
              label={m.mail_crypto_paste_label()}
              rows={6}
              spellcheck={false}
              maxlength={MAX_PASTED_KEY}
              bind:value={pasted}
            />
            <div class="bar">
              <Button
                variant="primary"
                disabled={crypto.busy || !pasted.trim()}
                onclick={() => void importPasted()}
              >
                {m.mail_crypto_import()}
              </Button>
              <Button variant="ghost" onclick={() => (pasting = null)}>
                {m.mail_settings_cancel()}
              </Button>
            </div>
          </div>
        {/if}

        {#if crypto.keys[protocol].length === 0}
          <p class="muted">{m.mail_crypto_no_keys()}</p>
        {:else}
          <ul>
            {#each shown(protocol) as key (key.fingerprint)}
              {@const problem = stateText(key)}
              <li>
                <div class="who">
                  <span class="name"
                    >{key.user_ids[0] ?? key.emails[0] ?? grouped(key.fingerprint)}</span
                  >
                  <span class="fingerprint">{grouped(key.fingerprint)}</span>
                  <span class="tags">
                    {#if key.secret}<span class="tag">{m.mail_crypto_own()}</span>{/if}
                    {#if key.accepted}<span class="tag">{m.mail_crypto_accepted()}</span>{/if}
                    {#if problem}<span class="tag warn">{problem}</span>
                    {:else if !key.secret && !key.usable && key.can_encrypt}
                      <span class="tag warn">{m.mail_crypto_not_verified()}</span>
                    {/if}
                  </span>
                </div>
                <div class="bar">
                  <Button
                    size="compact"
                    disabled={crypto.busy}
                    onclick={() => void crypto.exportKey(key)}
                  >
                    {m.mail_crypto_export()}
                  </Button>
                  {#if protocol === "openpgp" && !key.secret && key.state === "valid"}
                    <Button
                      size="compact"
                      variant="ghost"
                      disabled={crypto.busy}
                      onclick={() => void crypto.accept(key, !key.accepted)}
                    >
                      {key.accepted ? m.mail_crypto_unaccept() : m.mail_crypto_accept()}
                    </Button>
                  {/if}
                  {#if !key.secret}
                    {#if removing === key.fingerprint}
                      <Button
                        size="compact"
                        variant="danger"
                        disabled={crypto.busy}
                        onclick={() => {
                          removing = null;
                          void crypto.remove(key);
                        }}
                      >
                        {m.mail_crypto_remove_confirm()}
                      </Button>
                      <Button size="compact" variant="ghost" onclick={() => (removing = null)}>
                        {m.mail_settings_cancel()}
                      </Button>
                    {:else}
                      <Button
                        size="compact"
                        variant="ghost"
                        disabled={crypto.busy}
                        onclick={() => (removing = key.fingerprint)}
                      >
                        {m.mail_crypto_remove()}
                      </Button>
                    {/if}
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
          {#if crypto.keys[protocol].length > SHOWN && !query.trim()}
            <p class="muted">
              {m.mail_crypto_more({ count: crypto.keys[protocol].length - SHOWN })}
            </p>
          {/if}
        {/if}
      </section>
    {/each}
    {#if protocols.some((p) => p === "openpgp")}
      <p class="muted">{m.mail_crypto_accept_hint()}</p>
    {/if}
  {/if}

  <div aria-live="polite">
    {#if crypto.imported}
      <p class="muted" role="status">
        {m.mail_crypto_imported({
          imported: crypto.imported.imported,
          unchanged: crypto.imported.unchanged,
        })}
      </p>
    {/if}
    {#if crypto.failure}
      <p class="bad" role="alert">{m.mail_notice_failed({ reason: reasonText(crypto.failure) })}</p>
    {/if}
  </div>
</section>

<style>
  .crypto {
    display: grid;
    gap: 12px;
    padding: 16px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
  }

  h3 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
  }

  h4 {
    margin: 0;
    font-size: var(--text-body);
    font-weight: 600;
  }

  p {
    margin: 0;
  }

  .protocol,
  .paste {
    display: grid;
    gap: 8px;
  }

  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    gap: 8px;
    padding-block: 6px;
    border-block-end: 1px solid var(--color-border);
  }

  .who {
    display: grid;
    gap: 2px;
    min-inline-size: 0;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .fingerprint {
    color: var(--color-muted);
    font-family: var(--font-mono);
    font-size: var(--text-label);
    overflow-wrap: anywhere;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .tag {
    padding: 0 6px;
    border-radius: var(--radius-control-compact);
    background: var(--color-fill);
    font-size: var(--text-label);
  }

  .tag.warn {
    color: var(--color-warning);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .muted {
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .bad {
    color: var(--color-danger);
    font-size: var(--text-body);
  }
</style>
