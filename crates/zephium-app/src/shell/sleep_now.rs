//! Fork (T-983): put a background tab to sleep from its menu, now rather than after the sleep timer. Same path and safety rules as automatic sleep (DEC-080).

use super::*;

impl Shell {
    pub(super) fn operation_sleep_tab(&mut self, id: ItemId) -> OperationDisposition {
        if !self.residency.sleeping {
            crate::diagnostic!("sleep: manual outcome=refused reason=off");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        if self.discard_protected_leaves().contains(&id) {
            crate::diagnostic!("sleep: manual outcome=refused reason=shown");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        let Some(tab) = self.items.tab(id) else {
            crate::diagnostic!("sleep: manual outcome=refused reason=missing");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        };
        let has_view = tab.has_view();
        let loading = tab.loading;
        let has_url = tab.url.is_some();
        let is_web = tab.content == zephium_core::item::TabContent::Web;
        if !has_view || self.residency.sleep_now.contains(&id) || self.shows_frozen(id) {
            crate::diagnostic!("sleep: manual outcome=unchanged");
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        if loading || !has_url || !is_web {
            crate::diagnostic!("sleep: manual outcome=refused reason=no_page");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        if self.keeps_running(id) {
            crate::diagnostic!("sleep: manual outcome=refused reason=running");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        if self.chosen_kept_awake(id) {
            crate::diagnostic!("sleep: manual outcome=refused reason=kept_awake");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        self.residency.sleep_now.insert(id);
        self.residency.suspend_refused.remove(&id);
        self.maintain_views();
        crate::diagnostic!("sleep: manual outcome=accepted");
        operation_result(OperationOutcome::Applied, OperationReason::MutationApplied)
    }
}
