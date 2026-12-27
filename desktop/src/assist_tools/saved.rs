//! Tools for bookmarks and the reading list (`docs/fork-ai-tools.md`). No tool yet: every name is
//! refused.

use std::sync::Arc;

use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    AppTools, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

pub(super) const ROWS: &[Row] = &[];

pub(crate) struct SavedTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl SavedTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    Vec::new()
}

impl AppTools for SavedTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        let _ = (&self.app, &self.store, request);
        Box::pin(async { Err(ToolRefusal::Invalid) })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        let _ = (&self.app, &self.store, request);
        Box::pin(async { Err(ToolRefusal::Invalid) })
    }
}
