//! Fork (T-953): actor-side accessors for `reading_list` via `Cmd::AssistMeta`.

use super::{Cmd, SqliteStore};
use zephium_core::ids::ProfileId;
use zephium_core::reading_list::ReadingListItem;

impl SqliteStore {
    pub(super) fn ask_list_reading_list(&self, profile: ProfileId) -> Option<Vec<ReadingListItem>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.list_reading_list(profile));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_add_reading_list_item(
        &self,
        profile: ProfileId,
        url: String,
        title: String,
        added_at: i64,
    ) -> Option<ReadingListItem> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.add_reading_list_item(profile, &url, &title, added_at));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_mark_reading_list_item(
        &self,
        profile: ProfileId,
        id: i64,
        read_at: Option<i64>,
    ) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.mark_reading_list_item(profile, id, read_at));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_remove_reading_list_item(&self, profile: ProfileId, id: i64) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.remove_reading_list_item(profile, id));
            }))
        })
        .flatten()
    }
}
