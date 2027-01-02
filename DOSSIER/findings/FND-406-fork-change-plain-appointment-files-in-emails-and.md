<!-- dossier-format: 1 -->
# FND-406 · Fork change: plain appointment files in emails and event locations in Google Maps

- kind: finding
- status: approved
- created: 2027-01-02T02:12:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T02:12:40+01:00 by reynan
- valid-from: 2027-01-02T02:12:40+01:00
- task: T-1596
- topic: upstream-sync
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: created
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: approved

## Observation

zephium-calendar invite.rs also takes files with METHOD PUBLISH or none; InvitationCard.svelte shows them with one Add to calendar button (command calendar_invitation_import), without answer buttons. EventDetails.svelte and lib/place.ts open an event's location in Google Maps (DEC-157).

## Evidence

commits 52085e7a8, 68e493c39
