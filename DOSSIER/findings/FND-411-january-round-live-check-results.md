<!-- dossier-format: 1 -->
# FND-411 · January round live check: results

- kind: finding
- status: approved
- created: 2027-01-02T04:02:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T04:02:46+01:00 by reynan
- valid-from: 2027-01-02T04:02:46+01:00
- task: T-1585
- topic: testing
- history: 2027-01-02T04:02:46+01:00 reynan via reynan-claude: created
- history: 2027-01-02T04:02:46+01:00 reynan via reynan-claude: approved

## Observation

Passed in the installed app: outside links open a tab by default, all printing cases, event location to Google Maps, sidebar sign 0.9 px from the middle, no repeated mail previews in two minutes, appointment file to calendar, open email read in one step, search and move of 60 emails in one step with full Undo, three-day all-day event. Failed: the small window's shell actions (T-1624). Not tested: the Google sign-in box for a missing permission (needs a person signing in) and the Booking.com page itself.

## Evidence

target/live-qa reports of 2027-01-02, build 88691c65
