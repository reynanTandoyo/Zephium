<!-- dossier-format: 1 -->
# LES-027 · A frame command that sends a large argument (images, files, base64) must stay un

- kind: lesson
- status: draft
- created: 2026-12-17T14:07:21+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: security
- history: 2026-12-17T14:07:21+01:00 reynan via reynan-claude: created

## Statement

A frame command that sends a large argument (images, files, base64) must stay under the vendored wry 64 KiB IPC body limit or be split into pieces; above it the invoke silently never settles

## Valid for

Frame-to-native commands through the vendored wry fork (Windows, current vendor/wry patch set)

## Evidence

T-1132 screenshot Save hang; vendor/wry/src/native_bounds.rs:64 and :104
