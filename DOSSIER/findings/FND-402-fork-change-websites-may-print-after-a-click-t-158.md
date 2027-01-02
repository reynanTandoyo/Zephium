<!-- dossier-format: 1 -->
# FND-402 · Fork change: websites may print after a click (T-1582)

- kind: finding
- status: approved
- created: 2027-01-02T01:01:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T01:01:22+01:00 by reynan
- valid-from: 2027-01-02T01:01:22+01:00
- task: T-1582
- topic: upstream-sync
- history: 2027-01-02T01:01:22+01:00 reynan via reynan-claude: created
- history: 2027-01-02T01:01:22+01:00 reynan via reynan-claude: approved
- history: 2027-01-02T09:25:47+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only crates/zephium-engine/src/host/page_print.rs holds PAGE_PRINT_GUARD_SCRIPT, the per-run secret and the Windows log watch (page print: opened, refused no click, refused busy). Upstream edits: host/scripts.rs (builtin ID 3 uses the guard instead of PAGE_PRINT_DENY_SCRIPT, installed_source fills in the secret, one test added and one adapted), host/mod.rs, host/navigation.rs (watch_page_print beside watch_capture), lib.rs (doc comment), docs/security-model.md. PAGE_PRINT_DENY_SCRIPT stays as upstream has it for the privileged windows. Merge note: if upstream changes PAGE_PRINT_DENY_SCRIPT, carry its execCommand part over into the guard and keep ID 3 on the guard. T-1622: the guard also knows hold and free; host/page_reader.rs (page_act) holds it while the AI acts in a tab, so trusted input of the AI never allows printing and the log says refused no click. A page the AI opens in a new tab may still print itself once.

## Evidence

commit bdf4c5dfc
