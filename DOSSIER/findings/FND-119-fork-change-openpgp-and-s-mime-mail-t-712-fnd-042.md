<!-- dossier-format: 1 -->
# FND-119 · Fork change: OpenPGP and S/MIME mail (T-712, FND-042)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-712
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: OpenPGP and S/MIME mail (T-712, FND-042)

`crates/zephium-mail/src/crypto/` (`mod.rs` types and the `Crypto` trait, `gnupg.rs` running the system `gpg`/`gpgsm` as child processes (no in-process crypto crate: Sequoia is LGPL, rpgp needs `rsa` with RUSTSEC-2023-0071; MSYS builds get POSIX `--homedir` paths, `--batch --no-tty --status-fd 2`, `--no-auto-key-retrieve`, bounded output and deadlines, without dirmngr `gpgsm` runs `--disable-crl-checks` and such signatures never count as trusted), `colons.rs`, `status.rs`, `keys.rs` (`KeyPlan`: own key always a recipient, a key is used when valid and fully trusted or accepted by the person), `mime.rs` (RFC 3156 PGP/MIME and RFC 8551 S/MIME: sign, encrypt, sign then encrypt; reading multipart/signed, multipart/encrypted, pkcs7-mime and inline PGP, at most two nested layers, `matches_sender`), `roundtrip.rs` tests with real GnuPG that skip without it); `MessageBody.security` and `Draft.protection` (serde default), `MailError::{MissingKey, CryptoUnavailable, CryptoFailed}`, `ask_text::html_to_text` public, engine `with_crypto`/`set_accepted_keys`/`key_plan`, `message()` opens protected bodies (opened raw kept for at most 256 messages for attachments), `send()` protects the composed raw. Store: `mail_body_search_v11.sql` (`FORK_META` v11: contentless FTS5 `mail_body_search` with a trigger on `mail_search_map` delete), `mail_cache.rs` `index_decrypted_body` (at most 256 KiB), `clear_decrypted_index`, search matches header or decrypted-body words. Desktop: `desktop/src/mail_crypto.rs` (child module `mail::crypto`: settings `mail.crypto.accepted` (fingerprints) and `mail.crypto.search` (off by default; switching off empties the index), `mail_crypto_tools`, `_keys`, `_import_file`, `_import_text` (1 MiB), `_export`, `_delete` (refused for a key with a secret part), `_accept`, `_key_status`, `_set_search`, DTOs `MailProtectionV1`, `MailMessageSecurityV1` and friends); `desktop/src/mail.rs` (error mapping, `MailBodyV1.security`, `MailDraftV1.protection`, a protected body is never cached, the Ask panel gets headers only for encrypted mail, remote images refused for encrypted mail). Frame: `domain/mail/crypto.svelte.ts` (`MailCrypto`, `loadCryptoTools`, `protectionOf`/`protectionChoice`), `ComposeSession.protection`/`keyStatus`/`protect`/`checkKeys` (drafts are stored unprotected; a protected message does not move to its own window), the lazy `ComposeLock.svelte` menu in a fixed 28px slot of `ComposePane.svelte` with a missing-key line, the lazy `SecurityBanner.svelte` in `ReadingPane.svelte` (Load images hidden for encrypted mail), the lazy `EncryptionSettings.svelte` in `MailSettings.svelte`, three `reasonText` cases, 65 `mail_crypto_*`/`mail_error_*` messages; tests `MailCrypto.component.test.ts` and a `mailCryptoTools` mock in `MailCalendarChoices.component.test.ts`. Edits to upstream files: the nine commands in the `desktop/src/lib.rs` list, regenerated `bindings.ts`. Keys, passphrases and pinentry stay with GnuPG; nothing is installed by Zephium

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
