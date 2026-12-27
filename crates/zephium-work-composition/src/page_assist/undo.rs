//! Bounded per-session undo journal for reversible Ask Change tools (T-633).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

/// Ids are unique across chats, so one chat's id never names another's record.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Maximum undo records retained per conversation in memory.
pub const MAX_UNDO_RECORDS: usize = 64;

/// Reversible change recorded when a Change-class tool executes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UndoAction {
    SettingsChange {
        key: String,
        previous: Option<String>,
    },
    BookmarkAdd {
        id: String,
    },
    NoteCreate {
        id: String,
    },
    TaskCreate {
        id: String,
    },
    FocusTab {
        previous_tab: String,
    },
    NoteDelete {
        id: String,
    },
    TaskDelete {
        id: String,
    },
}

impl UndoAction {
    pub fn tool_name(&self) -> &'static str {
        match self {
            Self::SettingsChange { .. } => "settings_change",
            Self::BookmarkAdd { .. } => "bookmark_add",
            Self::NoteCreate { .. } => "note_create",
            Self::TaskCreate { .. } => "task_create",
            Self::FocusTab { .. } => "focus_tab",
            Self::NoteDelete { .. } => "note_delete",
            Self::TaskDelete { .. } => "task_delete",
        }
    }
}

/// One recorded undo entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UndoRecord {
    pub id: String,
    pub action: UndoAction,
    pub undone: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UndoError {
    Unknown,
    AlreadyUndone,
    Failed,
}

/// Restores prior state in Rust for a recorded [`UndoAction`].
pub trait UndoExecutor: Send + Sync {
    fn restore_setting(&self, key: &str, previous: Option<&str>) -> bool;
    fn delete_bookmark(&self, id: &str) -> bool;
    fn delete_note(&self, id: &str) -> bool;
    fn delete_task(&self, id: &str) -> bool;
    fn focus_tab(&self, tab_id: &str) -> bool;
    /// Takes a deleted note back out of the trash.
    fn restore_note(&self, id: &str) -> bool;
    /// Takes a deleted task back out of the trash.
    fn restore_task(&self, id: &str) -> bool;
}

/// Bounded in-memory undo stack for a single Ask conversation.
#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    records: VecDeque<UndoRecord>,
}

impl UndoStack {
    /// Records a reversible Change action and returns its opaque undo id.
    pub fn push(&mut self, action: UndoAction) -> String {
        let id = format!("undo-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
        if self.records.len() >= MAX_UNDO_RECORDS {
            self.records.pop_front();
        }
        self.records.push_back(UndoRecord {
            id: id.clone(),
            action,
            undone: false,
        });
        id
    }

    /// Marks `id` as undone and returns its action, refusing unknown or already-undone ids.
    pub fn take(&mut self, id: &str) -> Result<UndoAction, UndoError> {
        let Some(rec) = self.records.iter_mut().find(|r| r.id == id) else {
            return Err(UndoError::Unknown);
        };
        if rec.undone {
            return Err(UndoError::AlreadyUndone);
        }
        rec.undone = true;
        Ok(rec.action.clone())
    }

    pub fn can_undo(&self, id: &str) -> bool {
        self.records.iter().any(|r| r.id == id && !r.undone)
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// Applies `action` against `executor`.
pub fn apply_undo(action: &UndoAction, executor: &dyn UndoExecutor) -> Result<(), UndoError> {
    let ok = match action {
        UndoAction::SettingsChange { key, previous } => {
            executor.restore_setting(key, previous.as_deref())
        }
        UndoAction::BookmarkAdd { id } => executor.delete_bookmark(id),
        UndoAction::NoteCreate { id } => executor.delete_note(id),
        UndoAction::TaskCreate { id } => executor.delete_task(id),
        UndoAction::FocusTab { previous_tab } => executor.focus_tab(previous_tab),
        UndoAction::NoteDelete { id } => executor.restore_note(id),
        UndoAction::TaskDelete { id } => executor.restore_task(id),
    };
    if ok {
        Ok(())
    } else {
        Err(UndoError::Failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeExecutor {
        calls: Mutex<Vec<String>>,
    }

    impl UndoExecutor for FakeExecutor {
        fn restore_setting(&self, key: &str, previous: Option<&str>) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("setting:{key}:{previous:?}"));
            true
        }
        fn delete_bookmark(&self, id: &str) -> bool {
            self.calls.lock().unwrap().push(format!("bookmark:{id}"));
            true
        }
        fn delete_note(&self, id: &str) -> bool {
            self.calls.lock().unwrap().push(format!("note:{id}"));
            true
        }
        fn delete_task(&self, id: &str) -> bool {
            self.calls.lock().unwrap().push(format!("task:{id}"));
            true
        }
        fn focus_tab(&self, tab_id: &str) -> bool {
            self.calls.lock().unwrap().push(format!("tab:{tab_id}"));
            true
        }
        fn restore_note(&self, id: &str) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("restore-note:{id}"));
            true
        }
        fn restore_task(&self, id: &str) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("restore-task:{id}"));
            true
        }
    }

    #[test]
    fn undoing_a_delete_restores_the_note_or_task() {
        let exec = FakeExecutor::default();
        apply_undo(&UndoAction::NoteDelete { id: "n".into() }, &exec).unwrap();
        apply_undo(&UndoAction::TaskDelete { id: "t".into() }, &exec).unwrap();
        assert_eq!(
            *exec.calls.lock().unwrap(),
            ["restore-note:n", "restore-task:t"]
        );
    }

    #[test]
    fn each_change_tool_records_and_restores_prior_state_and_refuses_double_undo() {
        let mut stack = UndoStack::default();
        let exec = FakeExecutor::default();

        let actions = vec![
            UndoAction::SettingsChange {
                key: "mail.enabled".into(),
                previous: Some("false".into()),
            },
            UndoAction::BookmarkAdd { id: "bm-1".into() },
            UndoAction::NoteCreate {
                id: "note-1".into(),
            },
            UndoAction::TaskCreate {
                id: "task-1".into(),
            },
            UndoAction::FocusTab {
                previous_tab: "tab-1".into(),
            },
        ];
        let ids: Vec<String> = actions.into_iter().map(|a| stack.push(a)).collect();
        assert_eq!(stack.len(), 5);

        for id in &ids {
            assert!(stack.can_undo(id));
            let action = stack.take(id).expect("first undo succeeds");
            apply_undo(&action, &exec).expect("executor succeeds");
            assert!(!stack.can_undo(id));
            // Replay / double-undo is refused
            assert_eq!(stack.take(id), Err(UndoError::AlreadyUndone));
        }

        // Unknown id is refused
        assert_eq!(stack.take("undo-999"), Err(UndoError::Unknown));

        let calls = exec.calls.lock().unwrap();
        assert_eq!(
            *calls,
            vec![
                "setting:mail.enabled:Some(\"false\")",
                "bookmark:bm-1",
                "note:note-1",
                "task:task-1",
                "tab:tab-1",
            ]
        );
    }

    #[test]
    fn undo_stack_evicts_oldest_past_max_capacity() {
        let mut stack = UndoStack::default();
        let first_id = stack.push(UndoAction::BookmarkAdd { id: "bm-0".into() });
        for i in 1..=MAX_UNDO_RECORDS {
            stack.push(UndoAction::BookmarkAdd {
                id: format!("bm-{i}"),
            });
        }
        assert_eq!(stack.len(), MAX_UNDO_RECORDS);
        assert_eq!(stack.take(&first_id), Err(UndoError::Unknown));
    }

    #[test]
    fn another_chat_cannot_undo_a_record_and_the_owner_undoes_it_once() {
        let mut mine = UndoStack::default();
        let mut other = UndoStack::default();
        let id = mine.push(UndoAction::BookmarkAdd { id: "1".into() });
        let theirs = other.push(UndoAction::BookmarkAdd { id: "2".into() });
        assert_ne!(id, theirs);
        assert_eq!(other.take(&id), Err(UndoError::Unknown));
        assert!(mine.take(&id).is_ok());
        assert_eq!(mine.take(&id), Err(UndoError::AlreadyUndone));
    }
}
