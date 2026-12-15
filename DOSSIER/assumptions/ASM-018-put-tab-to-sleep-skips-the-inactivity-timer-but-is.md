<!-- dossier-format: 1 -->
# ASM-018 · 'Put tab to sleep' skips the inactivity timer but is refused for the tab in fron

- kind: assumption
- status: approved
- created: 2026-12-15T23:15:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T23:15:30+01:00 by reynan
- valid-from: 2026-12-15T23:15:30+01:00
- state: open
- task: T-983
- topic: modes
- settle-by: reynan's reaction in the T-983 live check
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: created
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: approved

## Assumption

'Put tab to sleep' skips the inactivity timer but is refused for the tab in front, visible split panes, tabs playing sound or using camera/microphone/picture-in-picture, kept-awake sites, and when Sleeping tabs is off (then the item is hidden).

## Reason

T-983 planning: rules chosen by the planner to match DEC-080 and the automatic sleep
