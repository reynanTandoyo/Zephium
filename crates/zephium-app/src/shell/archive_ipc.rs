//! Fork (T-954): shell handling of `ArchiveCall` (list, restore, remove, clear)
//! on the store-read worker.

use super::*;

use crate::api::ArchiveCompletion;
use crate::store_reads::ArchiveSurfaceReply;
use zephium_ipc::{ArchiveCall, ArchiveError, ArchiveResponse, ArchivedTabView, IconSurface};

const MAX_PENDING_ARCHIVE_CALLS: usize = 8;

#[derive(Default)]
pub(super) struct ArchiveState {
    pending: std::collections::HashMap<u64, ArchiveCompletion>,
    next_token: u64,
}

impl Shell {
    fn archive_writable(&self, profile: ProfileId) -> bool {
        self.profiles
            .get(profile)
            .is_some_and(|p| p.kind != zephium_core::profiles::ProfileKind::Incognito)
            && !self.degraded_storage_profiles.contains(&profile)
            && !self.profile_deletion_quarantines(profile)
    }

    pub(super) fn archive_call(
        &mut self,
        expected_profile: ProfileId,
        call: ArchiveCall,
        done: ArchiveCompletion,
    ) {
        let focused = self
            .windows
            .focused()
            .is_some_and(|window| window.profile == expected_profile);
        if !focused || !call.validate() {
            done.finish(ArchiveResponse::Error {
                error: ArchiveError::Invalid,
            });
            return;
        }
        if !self.archive_writable(expected_profile) {
            done.finish(ArchiveResponse::Error {
                error: ArchiveError::Unavailable,
            });
            return;
        }
        if self.archive.pending.len() >= MAX_PENDING_ARCHIVE_CALLS {
            done.finish(ArchiveResponse::Error {
                error: ArchiveError::Capacity,
            });
            return;
        }
        let Some(reads) = &self.store_reads else {
            done.finish(ArchiveResponse::Error {
                error: ArchiveError::Unavailable,
            });
            return;
        };
        self.archive.next_token = self.archive.next_token.wrapping_add(1);
        let token = self.archive.next_token;
        if !reads.request_archive(token, expected_profile, call) {
            done.finish(ArchiveResponse::Error {
                error: ArchiveError::Unavailable,
            });
            return;
        }
        self.archive.pending.insert(token, done);
    }

    pub(super) fn on_archive_read(
        &mut self,
        token: u64,
        profile: ProfileId,
        reply: ArchiveSurfaceReply,
    ) {
        let Some(done) = self.archive.pending.remove(&token) else {
            return;
        };
        let response = match reply {
            ArchiveSurfaceReply::List(records) => {
                let items: Vec<ArchivedTabView> = records
                    .into_iter()
                    .map(|record| ArchivedTabView {
                        id: record.id.to_string(),
                        space: record.space.to_string(),
                        icon: self.icon_ref_for_url(IconSurface::Chrome, profile, &record.url),
                        url: record.url,
                        title: record.title,
                        archived_at: record.archived_at.to_string(),
                    })
                    .collect();
                ArchiveResponse::List { items }
            }
            ArchiveSurfaceReply::Restore(Some(record)) => {
                let opened = self.restore_archived_record(profile, &record);
                if opened {
                    ArchiveResponse::Restored
                } else {
                    ArchiveResponse::Error {
                        error: ArchiveError::Invalid,
                    }
                }
            }
            ArchiveSurfaceReply::Restore(None) => ArchiveResponse::Error {
                error: ArchiveError::NotFound,
            },
            ArchiveSurfaceReply::Removed(true) => ArchiveResponse::Removed,
            ArchiveSurfaceReply::Removed(false) => ArchiveResponse::Error {
                error: ArchiveError::NotFound,
            },
            ArchiveSurfaceReply::Cleared => ArchiveResponse::Cleared,
            ArchiveSurfaceReply::Unavailable => ArchiveResponse::Error {
                error: ArchiveError::Unavailable,
            },
        };
        done.finish(response);
    }

    fn restore_archived_record(
        &mut self,
        profile: ProfileId,
        record: &zephium_core::archive::ArchivedTabRecord,
    ) -> bool {
        let Ok(url) = url::Url::parse(&record.url) else {
            return false;
        };
        if !zephium_core::navigation::is_allowed(&url) {
            return false;
        }
        let target_space = if self
            .spaces
            .get(record.space)
            .is_some_and(|space| space.profile == profile)
        {
            record.space
        } else if let Some(focused) = self
            .windows
            .focused()
            .filter(|window| window.profile == profile)
            .map(|window| window.space)
        {
            focused
        } else {
            return false;
        };
        if self
            .windows
            .focused()
            .is_some_and(|w| w.space != target_space)
        {
            let _ = self.switch_space(target_space);
        }
        matches!(
            self.operation_open_url(record.url.clone(), true).outcome,
            OperationOutcome::Applied | OperationOutcome::Deferred
        )
    }
}
