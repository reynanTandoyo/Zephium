<!-- dossier-format: 1 -->
# FND-410 · Small window: its shell actions are refused because Command::Mini is not a tracked operation

- kind: finding
- status: approved
- created: 2027-01-02T04:02:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T04:02:46+01:00 by reynan
- valid-from: 2027-01-02T04:02:46+01:00
- task: T-1624
- topic: modes
- history: 2027-01-02T04:02:46+01:00 reynan via reynan-claude: created
- history: 2027-01-02T04:02:46+01:00 reynan via reynan-claude: approved

## Observation

tracked_operation_command in crates/zephium-app/src/actor/mod.rs lists every command dispatch_operation may carry. Command::Mini is missing there, in upstream too, so X, Back, Reload, Keep on top and Open in Zephium of the small window were always refused; the shell tests did not see it because they call the shell directly. A new command sent with dispatch_operation needs its entry in that list.

## Evidence

live check of build 88691c65: mini_action close, reload, keep_on_top and open_in_main all returned accepted false; minimize and maximize worked
