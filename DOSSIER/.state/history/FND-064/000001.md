<!-- dossier-format: 1 -->
# FND-064 · Fork change: Mail IPC

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail IPC

`desktop/src/mail.rs` (commands `mail_*`, event `zephium:mail-changed`); small edits in `desktop/src/lib.rs` (`mod mail;`, command and event lists) and `desktop/Cargo.toml` (`zephium-mail`, `zeroize`). Gated by app setting `mail.enabled` (explicit `false` disables every command). Remote images: `mail_fetch_remote_images` (policy and bounds in `crates/zephium-mail/src/remote_images.rs`, one `PublicHttps` client in `mail.rs` (each hop resolved here and refused unless every address is public, a direct connection pinned to those addresses, then sent through the system proxy when one is set; redirects followed by hand with `remote_images::next_hop`)). Account order: `mail_set_account_order` + app setting `mail.account_order` (ids, applied by `mail_accounts`, no store migration) Extras (T-0036): `mail_contacts(prefix, limit)` (cache only, no network), `mail_rules` / `mail_set_rules` (app setting `mail.rules`, JSON map account id → rules, at most 56 KiB); a rule has `enabled` (serde default on, T-695) and a switched-off rule never runs; Filter rules opens over the reading pane from the account menu and the folder-pane button (T-702), `mail_parse_mailto`, event `zephium:mail-compose`. Rules run in `refresh_folders` on new Inbox mail (best effort, never fail a sync). Narrow hook in `desktop/src/lib.rs` engine event sink: a user-clicked `mailto:` `ExternalAppRequested` goes to `mail::route_mailto`, which opens Mail's compose when `mail.enabled` and an account exists and the link parses, else passes the event on to the shell unchanged. Registering Zephium as the system mail handler is not done Invitations (T-0045): `MailBodyV1.invitations`, `mail_invitation_bytes` (base64 of one calendar part, bounded), `MailDraftV1.calendar`. The calendar side stays in `desktop/src/calendar.rs` `mail::install` (called from `lib.rs`) keeps one inbox watcher per account while `mail.enabled` is on, stops them all when it is switched off and at shutdown, and checks every 15 s; `mail_delete` takes `permanent`; the autoconfig fetch uses the same client. Watcher failures back off up to 1 h; a refused sign-in (`AuthFailed`/`Credentials`) stops the watcher and sets `sign_in_failed` on the account DTO until the account is updated or the person refreshes. Aliases (T-063): app setting `mail.aliases` (JSON map account id to at most 10 addresses cleaned by `zephium_mail::model::clean_aliases`), `aliases` on `MailAccountV1` and `MailAccountUpdateV1`; used only as own addresses for invitations. Signature formats (T-699): app setting `mail.signature_formats` (JSON map account id to `plain`\|`markdown`\|`html`, absent = plain), `MailSignatureFormatV1` and `signature_format` on `MailAccountV1` and `MailAccountUpdateV1`, forgotten with the account. `mail_clear_cache` (forgets the key, then deletes every cached message); `mail_save_attachments(account, folder, uid, parts)` (T-708: at most 50 parts, folder picker, names cleaned with `mime::sanitize_filename`, numbered and never overwriting) and `mail_attachment_preview` (at most 10 MiB, PNG/JPEG/GIF/WebP/PDF decided from the bytes, SVG and other types refused); `mail_export_eml(account, folder, uid, subject)` (T-709: the raw message through `MailEngine::raw_message`, bounded by `MAX_MESSAGE_BYTES`, saved where the person picks under the cleaned subject); `mail_attach_dropped(path)` (T-704) reads only a path from the latest native window drop, at most 60 s old and 15 MiB, recorded by `mail::note_dropped` from a one-line hook in the `WindowEvent::DragDrop` handler of `desktop/src/lib.rs`; every `mail_*` command answers `private` while the private window is in front (`private_window::private_in_front`, a one-function edit to the upstream `desktop/src/private_window.rs`), and a `mailto` click there is not taken over.

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
