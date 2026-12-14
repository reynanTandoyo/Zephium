//! Fork (T-837): the processes of every page environment, with their roles
//! and the tabs their renderers host, for the Resources tool.

use super::EngineHost;
use crate::process_use::ProcessOwner;

impl EngineHost {
    /// Calls `done` once with every process of every page environment, or
    /// with none where the platform cannot tell. Windows asks each profile's
    /// WebView2 environment and answers when all admitted ones have; an
    /// environment that never answers leaves `done` unrun, and the caller's
    /// own timeout ends the wait.
    pub(crate) fn process_owners(&self, done: Box<dyn FnOnce(Vec<ProcessOwner>) + Send>) {
        #[cfg(target_os = "windows")]
        self.windows_process_owners(done);
        #[cfg(not(target_os = "windows"))]
        done(Vec::new());
    }

    #[cfg(target_os = "windows")]
    fn windows_process_owners(&self, done: Box<dyn FnOnce(Vec<ProcessOwner>) + Send>) {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use std::rc::Rc;
        use wry::WebViewExtWindows;

        use crate::platform::imp::{list_processes, main_frame_id, tab_title};

        struct Gather {
            listed: Vec<(u32, crate::process_use::ProcessRole, Vec<u32>)>,
            pages: HashMap<u32, (zephium_core::ids::ItemId, String)>,
            left: usize,
            done: Option<Box<dyn FnOnce(Vec<ProcessOwner>) + Send>>,
        }
        fn settle(gather: &Rc<RefCell<Gather>>) {
            let finished = {
                let mut gather = gather.borrow_mut();
                if gather.left > 0 {
                    return;
                }
                gather.done.take().map(|done| {
                    let listed = std::mem::take(&mut gather.listed);
                    (done, crate::process_use::owners_from(listed, &gather.pages))
                })
            };
            if let Some((done, owners)) = finished {
                done(owners);
            }
        }

        let mut pages = HashMap::new();
        for (id, view) in &self.views {
            if let Some(frame) = main_frame_id(&view.view) {
                // A private tab is named by its own window only: its title
                // never reaches another window's list.
                let private = matches!(
                    self.partitions.get(id),
                    Some(zephium_core::ports::engine::Partition::Ephemeral(_))
                );
                let title = if private {
                    String::new()
                } else {
                    tab_title(&view.view.webview())
                };
                pages.insert(frame, (*id, title));
            }
        }
        let gather = Rc::new(RefCell::new(Gather {
            listed: Vec::new(),
            pages,
            left: self.environments.len(),
            done: Some(done),
        }));
        for environment in self.environments.values() {
            let answered = gather.clone();
            let admitted = list_processes(environment, move |listed| {
                {
                    let mut gather = answered.borrow_mut();
                    gather.listed.extend(listed);
                    gather.left = gather.left.saturating_sub(1);
                }
                settle(&answered);
            });
            if !admitted {
                let mut state = gather.borrow_mut();
                state.left = state.left.saturating_sub(1);
            }
        }
        settle(&gather);
    }
}
