//! Fork (T-954): actor-side accessors for `archived_tabs` via `Cmd::AssistMeta`.

use super::{Cmd, SqliteStore};
use zephium_core::archive::ArchivedTabRecord;
use zephium_core::ids::{ProfileId, SpaceId};

impl SqliteStore {
    pub(super) fn ask_add_archived_tab(
        &self,
        profile: ProfileId,
        space: SpaceId,
        url: String,
        title: String,
        archived_at: i64,
    ) -> Option<i64> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.add_archived_tab(profile, space, &url, &title, archived_at));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_list_archived_tabs(
        &self,
        profile: ProfileId,
        query: String,
        limit: u16,
    ) -> Option<Vec<ArchivedTabRecord>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.list_archived_tabs(profile, &query, limit));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_get_archived_tab(
        &self,
        profile: ProfileId,
        id: i64,
    ) -> Option<ArchivedTabRecord> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.get_archived_tab(profile, id));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_remove_archived_tab(&self, profile: ProfileId, id: i64) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.remove_archived_tab(profile, id));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_clear_archived_tabs(&self, profile: ProfileId) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.clear_archived_tabs(profile));
            }))
        })
        .flatten()
    }
}
