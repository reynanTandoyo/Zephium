<!-- dossier-format: 1 -->
# FND-160 · Fork change: Mail conversation view as cards, inline cid pictures (T-799)

- kind: finding
- status: approved
- created: 2026-12-12T23:08:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T23:08:48+01:00 by reynan
- valid-from: 2026-12-12T23:08:48+01:00
- task: T-799
- topic: upstream-sync
- history: 2026-12-12T23:08:48+01:00 reynan via reynan-claude: created
- history: 2026-12-12T23:08:48+01:00 reynan via reynan-claude: approved

## Observation

Fork-only (extends FND-067): ReadingPane.svelte shows the subject once and one rounded card per message in date order (open message last, header directly above its own body); the HTML body grows to its content, no inner scroll (sanitiser, shadow root, CSP and remote-image blocking unchanged). New fork files frame/src/features/mail/components/AttachmentList.svelte (aligned chips), Recipients.svelte (three names + 'and N more'), lib/attachments.ts (hides a picture only when the body draws it by cid:), lib/sender.ts (initials, avatar colour); docs/fork-mail-reading-pane.md updated. Rust fork crate zephium-mail: imap.rs try_fetch_message_parts fetches small cid: pictures with the body (existing size/count bounds) and marks them inline; mime.rs is_safe_inline_image shared. Keys mail_images_shown, mail_recipients_more, mail_recipients_fewer. No upstream files edited.

## Evidence

Worker commit c8e3407b1, merge c5349f7bf, keys fcf3e1b2b on fix/batch17, 2026-12-12.
