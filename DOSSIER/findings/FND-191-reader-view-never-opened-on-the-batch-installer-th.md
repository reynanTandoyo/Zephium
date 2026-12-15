<!-- dossier-format: 1 -->
# FND-191 · Reader view never opened on the batch installer: the extract sent the tab list c

- kind: finding
- status: approved
- created: 2026-12-15T02:12:29+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T02:12:29+01:00 by reynan
- valid-from: 2026-12-15T02:12:29+01:00
- task: T-947
- topic: modes
- history: 2026-12-15T02:12:29+01:00 reynan via reynan-claude: created
- history: 2026-12-15T02:12:29+01:00 reynan via reynan-claude: approved

## Observation

Reader view never opened on the batch installer: the extract sent the tab list counter as the document epoch, and the cover request was refused as an unlisted tracked operation

## Evidence

Live QA 2026-12-15 on 3567e6921: reader: extract_engine_err on every page, no reader: cover line. page_assist TabEntry.epoch is a local counter; the engine compares committed presentation ids (committed_epoch). Command::ReaderCover was not in tracked_operation_command. Fixed in d2e1a4ad3.
