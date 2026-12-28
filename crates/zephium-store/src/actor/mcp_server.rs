//! Fork (T-989): actor-side accessors for connected AI apps and their activity
//! log via `Cmd::AssistMeta`.

use super::{Cmd, SqliteStore};
use zephium_core::ids::ProfileId;
use zephium_core::mcp_server::{McpActivity, McpApp, McpPast, McpRight};

impl SqliteStore {
    pub(super) fn ask_list_mcp_apps(&self, profile: ProfileId) -> Option<Vec<McpApp>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.list_mcp_apps(profile));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_find_mcp_app(&self, id: String) -> Option<Option<McpApp>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.find_mcp_app(&id));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_put_mcp_app(&self, app: McpApp) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.put_mcp_app(&app));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_set_mcp_app_rights(
        &self,
        profile: ProfileId,
        id: String,
        mail: McpRight,
        calendar: McpRight,
        browse: McpRight,
    ) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.set_mcp_app_rights(profile, &id, mail, calendar, browse));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_set_mcp_app_past(
        &self,
        profile: ProfileId,
        id: String,
        past: McpPast,
    ) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.set_mcp_app_past(profile, &id, past));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_touch_mcp_app(
        &self,
        profile: ProfileId,
        id: String,
        at: i64,
    ) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.touch_mcp_app(profile, &id, at));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_remove_mcp_app(&self, profile: ProfileId, id: String) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.remove_mcp_app(profile, &id));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_add_mcp_activity(&self, entry: McpActivity) -> Option<i64> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.add_mcp_activity(&entry));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_list_mcp_activity(
        &self,
        profile: ProfileId,
        limit: usize,
    ) -> Option<Vec<McpActivity>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.list_mcp_activity(profile, limit));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_take_mcp_undo(&self, profile: ProfileId, id: i64) -> Option<Option<String>> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.take_mcp_undo(profile, id));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_clear_mcp_activity(&self, profile: ProfileId) -> Option<bool> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.clear_mcp_activity(profile));
            }))
        })
        .flatten()
    }
}
