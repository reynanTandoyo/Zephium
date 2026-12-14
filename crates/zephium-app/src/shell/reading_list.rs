//! Fork (T-953): shell handling of `ReadingListCall` on the store-read worker.

use super::*;

use crate::api::ReadingListCompletion;
use crate::store_reads::ReadingListSurfaceReply;
use zephium_ipc::{
    IconSurface, ReadingListCall, ReadingListError, ReadingListItemView, ReadingListResponse,
};

const MAX_PENDING_READING_LIST_CALLS: usize = 8;

#[derive(Default)]
pub(super) struct ReadingListState {
    pending: std::collections::HashMap<u64, ReadingListCompletion>,
    next_token: u64,
}

impl Shell {
    fn reading_list_writable(&self, profile: ProfileId) -> bool {
        self.profiles
            .get(profile)
            .is_some_and(|p| p.kind != zephium_core::profiles::ProfileKind::Incognito)
            && !self.degraded_storage_profiles.contains(&profile)
            && !self.profile_deletion_quarantines(profile)
    }

    pub(super) fn reading_list_call(
        &mut self,
        expected_profile: ProfileId,
        call: ReadingListCall,
        done: ReadingListCompletion,
    ) {
        let focused = self
            .windows
            .focused()
            .is_some_and(|window| window.profile == expected_profile);
        if !focused || !call.validate() {
            done.finish(ReadingListResponse::Error {
                error: ReadingListError::Invalid,
            });
            return;
        }
        if !self.reading_list_writable(expected_profile) {
            done.finish(ReadingListResponse::Error {
                error: ReadingListError::Unavailable,
            });
            return;
        }
        if self.reading_list.pending.len() >= MAX_PENDING_READING_LIST_CALLS {
            done.finish(ReadingListResponse::Error {
                error: ReadingListError::Capacity,
            });
            return;
        }
        let Some(reads) = &self.store_reads else {
            done.finish(ReadingListResponse::Error {
                error: ReadingListError::Unavailable,
            });
            return;
        };
        self.reading_list.next_token = self.reading_list.next_token.wrapping_add(1);
        let token = self.reading_list.next_token;
        if !reads.request_reading_list(token, expected_profile, call) {
            done.finish(ReadingListResponse::Error {
                error: ReadingListError::Unavailable,
            });
            return;
        }
        self.reading_list.pending.insert(token, done);
    }

    pub(super) fn on_reading_list_read(
        &mut self,
        token: u64,
        profile: ProfileId,
        reply: ReadingListSurfaceReply,
    ) {
        let Some(done) = self.reading_list.pending.remove(&token) else {
            return;
        };
        let to_view = |shell: &mut Shell, item: zephium_core::reading_list::ReadingListItem| {
            ReadingListItemView {
                id: item.id.to_string(),
                icon: shell.icon_ref_for_url(IconSurface::Chrome, profile, &item.url),
                url: item.url,
                title: item.title,
                added_at: item.added_at.to_string(),
                read_at: item.read_at.map(|ts| ts.to_string()),
            }
        };
        let response = match reply {
            ReadingListSurfaceReply::List(items) => ReadingListResponse::List {
                items: items.into_iter().map(|item| to_view(self, item)).collect(),
            },
            ReadingListSurfaceReply::Added(item) => ReadingListResponse::Added {
                item: to_view(self, *item),
            },
            ReadingListSurfaceReply::Marked(true) => ReadingListResponse::Marked,
            ReadingListSurfaceReply::Marked(false) => ReadingListResponse::Error {
                error: ReadingListError::NotFound,
            },
            ReadingListSurfaceReply::Removed(true) => ReadingListResponse::Removed,
            ReadingListSurfaceReply::Removed(false) => ReadingListResponse::Error {
                error: ReadingListError::NotFound,
            },
            ReadingListSurfaceReply::Unavailable => ReadingListResponse::Error {
                error: ReadingListError::Unavailable,
            },
        };
        done.finish(response);
    }
}
