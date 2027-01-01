<!-- dossier-format: 1 -->
# FND-398 · An appointment file without an invitation method is shown as an invitation that could not be read

- kind: finding
- status: approved
- created: 2027-01-02T00:11:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T00:11:27+01:00 by reynan
- valid-from: 2027-01-02T00:11:27+01:00
- task: T-1596
- topic: mail
- history: 2027-01-02T00:11:27+01:00 reynan via reynan-claude: created
- history: 2027-01-02T00:11:27+01:00 reynan via reynan-claude: approved

## Observation

Only METHOD REQUEST, CANCEL, REPLY and COUNTER are accepted. A confirmation with PUBLISH or no METHOD ends as Unsupported and the card says the invitation could not be read. Likely cause for the email of 2027-01-02; its file was not looked at.

## Evidence

reynan's picture 2027-01-02; crates/zephium-calendar/src/invite.rs parse()
