<!-- dossier-format: 1 -->
# FND-414 · An Extensions tab in the sidebar was missing after a restart

- kind: finding
- status: approved
- created: 2027-01-02T04:03:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T04:03:25+01:00 by reynan
- valid-from: 2027-01-02T04:03:25+01:00
- task: T-1627
- topic: modes
- history: 2027-01-02T04:03:25+01:00 reynan via reynan-claude: created
- history: 2027-01-02T04:03:25+01:00 reynan via reynan-claude: approved
- history: 2027-01-02T09:25:47+01:00 reynan via reynan-claude: changed — section Observation

## Observation

The restart did not lose it. The pictures of the check show the tab 10 s after the restart and then closing: the live script opened a page 3 s after the start, when the sidebar was not fully drawn, took the Extensions row for its own new tab and closed it. Apart from that, a real fault in Zephium: session restore dropped an Extensions tab that sat in a tab group. Both are corrected in T-1627.

## Evidence

screenshots of the live check at 03:41 and 03:56, 2027-01-02
