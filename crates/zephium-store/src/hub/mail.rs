//! Fork-owned: gives the actor access to the mail cache in the fork database.

use super::*;
use crate::mail_cache::{MailCache, MailSearchHit};

impl Hub {
    /// Runs `job` over the mail cache, or returns `None` while the store is
    /// in read-only recovery.
    pub(crate) fn with_mail_cache<R>(
        &mut self,
        job: impl FnOnce(&mut MailCache<'_>) -> R,
    ) -> Option<R> {
        if self.recovery_required.is_some() {
            return None;
        }
        Some(job(&mut MailCache::new(&mut self.fork)))
    }

    /// Searches cached mail headers locally, or returns `None` while the store
    /// is in read-only recovery.
    pub(crate) fn search_mail_cached(
        &mut self,
        account: Option<&str>,
        folder: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Option<rusqlite::Result<Vec<MailSearchHit>>> {
        self.with_mail_cache(|cache| cache.search_cached(account, folder, query, limit))
    }

    #[cfg(test)]
    pub(crate) fn set_recovery_for_test(&mut self, reason: &str) {
        self.recovery_required = Some(reason.to_owned());
    }
}
