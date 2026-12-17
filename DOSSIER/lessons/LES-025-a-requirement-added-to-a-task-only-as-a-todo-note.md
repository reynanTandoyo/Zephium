<!-- dossier-format: 1 -->
# LES-025 · A requirement added to a task only as a todo note can be missed by its worker; p

- kind: lesson
- status: draft
- created: 2026-12-17T07:19:57+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: process
- history: 2026-12-17T07:19:57+01:00 reynan via reynan-claude: created

## Statement

A requirement added to a task only as a todo note can be missed by its worker; put requirements found after planning into the task's steps or accept field (todo set) before dispatching

## Valid for

phase dispatch briefs in this repo

## Evidence

T-1004 (2026-12-17): the 429/503 back-off rule was a note added before dispatch, the worker's runtime still maps 429 to a failed download
