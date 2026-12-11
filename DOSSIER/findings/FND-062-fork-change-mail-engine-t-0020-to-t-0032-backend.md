<!-- dossier-format: 1 -->
# FND-062 · Fork change: Mail engine (T-0020 to T-0032 backend)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0020
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail engine (T-0020 to T-0032 backend)

new crate `crates/zephium-mail` (IMAP via `async-imap`, MIME via `mail-parser`, composing via `mail-builder`, SMTP via `lettre`, rustls only, passwords only in the OS vault as `app.zephium.mail\|<account id>`; tests in `tests/` use an in-process fake IMAP server). `lettre`'s own message builder is not enabled: it pulls `quoted_printable` (0BSD), which `deny.toml` does not allow. Root `Cargo.toml` workspace entry; `.gitattributes` keeps `crates/zephium-mail/tests/fixtures/*.eml` as CRLF Mail extras (T-0036): `src/rules.rs` (per-account rules: From/To/Subject contains → move / mark read / flag; `plan_batch`, `MailEngine::apply_rules`, bounded and validated, tested against the fake IMAP server) and `src/mailto.rs` (RFC 6068 parser: only to/cc/bcc/subject/body, bounded, header injection refused). POP3 is not implemented Invitations (T-0045 part 2): `AttachmentInfo.method` and `MessageBody::invitation_parts` (text/calendar parts and `.ics` files, at most 4, at most 1 MiB), `Draft.calendar` (`CalendarBody`) which makes `smtp::compose` write a `multipart/alternative` of the text and `text/calendar; method=REPLY` (REPLY only, no html or attachments) Server reads are bounded (`metered.rs`: a byte budget per command on the IMAP stream, overall deadlines, list and row caps; a connection that overran is dropped), the STARTTLS exchange reads at most 64 untagged lines, folder roles are also found by localized names in the 13 app languages, `delete` without a known Trash returns `NoTrash` unless `permanent`, and SMTP replies map by code (auth codes only to `AuthFailed`, 550/551/553 to `AddressRejected`). `metered.rs` also refuses a literal announcement larger than the command's budget before the client allocates for it. Saved searches (T-701): `src/saved_search.rs` (at most 30, id/name/query/filter/everywhere, a search with neither query nor filter refused, 32 KiB), app setting `mail.saved_searches` with `mail_saved_searches` / `mail_set_saved_searches` (`MailSavedSearchV1`, `MailSearchFilterV1`); frame `MailStore.savedSearches`/`openSavedSearch`/`saveSearch`/`removeSavedSearch` and `listFilter` (the quick filter moved from `MessageList` into the store), entries under All inboxes in `FolderTree.svelte` (menu: Remove saved search), the always-present save button at the end of the filter row (`MessageList.svelte`) and its name prompt in `MailPage.svelte`; an open saved search reads again on new or removed mail. Saved contacts (T-703): `src/address_book.rs` (at most 500, cleaned, suggested first), app setting `mail.contacts` with `mail_saved_contacts` / `mail_set_saved_contacts`, merged ahead of cached addresses in `mail_contacts`; frame `domain/mail/address-book.svelte.ts` and the lazy `ContactsEditor.svelte` in Mail settings. Search operators (T-700): `src/search_query.rs` parses `from:`, `to:`, `subject:`, `has:attachment`, `before:`/`after:YYYY-MM-DD` (bounded words, unknown keys stay text) for `imap::search_command` and, through `desktop/src/mail.rs` `search_filter`, for `MailCache::search_cached_filtered` (`zephium-store` `mail_cache.rs`, FTS column filters plus attachment and date checks, no migration); the frame's All folders switch (`MailStore.searchAll`) searches up to 12 folders per account. Cache sealing (T-055): `src/cache_seal.rs` (AES-256-GCM via `ring`, version byte and random nonce, account/folder/uid as associated data; a 32-byte key in the OS vault as `app.zephium.mail-cache\|key`, created on first use, removed by `mail_clear_cache`); `ring` dependency line.

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
