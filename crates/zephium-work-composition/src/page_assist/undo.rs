//! Bounded per-session undo journal for reversible Ask Change tools (T-633),
//! and the end of a stopped call: the part that runs is finished and noted, and
//! no further part starts (T-1416).

use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use super::port::BoxFuture;

/// A created event: calendar, uid and the revision it was left at.
pub type CalendarCreated = (String, String, String);

/// An earlier state: calendar, the event as iCalendar text, the revision the
/// call left (empty when the event is gone) and, for one date of a series, its
/// recurrence id.
pub type CalendarBefore = (String, String, String, Option<String>);

/// The most text one calendar record holds.
pub const MAX_CALENDAR_UNDO_BYTES: usize = 32 * 1024;

/// The Undo of a calendar change; `None` when there is nothing to put back or
/// the record is too large. A record is never cut.
pub fn calendar_change(
    delete: Vec<CalendarCreated>,
    restore: Vec<CalendarBefore>,
) -> Option<UndoAction> {
    let bytes: usize =
        delete
            .iter()
            .map(|(a, b, c)| a.len() + b.len() + c.len())
            .chain(restore.iter().map(|(a, b, c, d)| {
                a.len() + b.len() + c.len() + d.as_ref().map_or(0, String::len)
            }))
            .sum();
    let empty = delete.is_empty() && restore.is_empty();
    (!empty && bytes <= MAX_CALENDAR_UNDO_BYTES)
        .then_some(UndoAction::CalendarChange { delete, restore })
}

/// Puts a calendar change back. Nothing is written when an event was changed
/// since the call.
pub trait CalendarRestorer {
    fn restore_calendar<'a>(
        &'a self,
        delete: &'a [CalendarCreated],
        restore: &'a [CalendarBefore],
    ) -> BoxFuture<'a, bool>;
}

/// Ids are unique across chats, so one chat's id never names another's record.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Maximum undo records retained per conversation in memory.
pub const MAX_UNDO_RECORDS: usize = 64;

/// Mail moved from `from` to `to`; `places` are the message numbers in `to`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MovedMail {
    pub account: String,
    pub from: String,
    pub to: String,
    pub places: Vec<u32>,
}

/// Messages whose seen (or, with `flagged`, flagged) mark was `before`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailFlags {
    pub account: String,
    pub folder: String,
    pub uids: Vec<u32>,
    pub flagged: bool,
    pub before: bool,
}

/// What one finished part of a mail call changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MailChange {
    Moved(MovedMail),
    Flags(MailFlags),
}

/// The changes of the parts of one call that have finished. It is shared, so it
/// is still there when the run fails halfway or is dropped.
pub type MailChanges = Arc<Mutex<Vec<MailChange>>>;

/// Adds one part's change; parts of the same folders are one entry.
pub fn add_mail_change(log: &MailChanges, change: MailChange) {
    let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
    for known in log.iter_mut() {
        match (known, &change) {
            (MailChange::Moved(a), MailChange::Moved(b))
                if a.account == b.account && a.from == b.from && a.to == b.to =>
            {
                a.places.extend_from_slice(&b.places);
                return;
            }
            (MailChange::Flags(a), MailChange::Flags(b))
                if a.account == b.account
                    && a.folder == b.folder
                    && a.flagged == b.flagged
                    && a.before == b.before =>
            {
                a.uids.extend_from_slice(&b.uids);
                return;
            }
            _ => {}
        }
    }
    log.push(change);
}

/// The Undo of what `log` holds. One call either moves or marks.
pub fn mail_undo(log: &MailChanges) -> Option<UndoAction> {
    let log = log.lock().unwrap_or_else(PoisonError::into_inner);
    let mut moves = Vec::new();
    let mut flags = Vec::new();
    for change in log.iter() {
        match change {
            MailChange::Moved(moved) => moves.push(moved.clone()),
            MailChange::Flags(marked) => flags.push(marked.clone()),
        }
    }
    if !moves.is_empty() {
        Some(UndoAction::MovedMail { moves })
    } else if !flags.is_empty() {
        Some(UndoAction::MailFlags { flags })
    } else {
        None
    }
}

/// The longest a stopped call waits for the part that runs. A part that takes
/// longer still runs to its end, but the answer no longer waits for it.
pub const PART_WAIT: Duration = Duration::from_secs(5);

/// The parts of one call. A call inside another one also counts for that one.
#[derive(Default)]
struct Parts {
    stopped: AtomicBool,
    running: AtomicUsize,
    outer: Option<Arc<Parts>>,
}

impl Parts {
    fn chain(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |parts| parts.outer.as_deref())
    }

    fn is_stopped(&self) -> bool {
        self.chain()
            .any(|parts| parts.stopped.load(Ordering::Relaxed))
    }

    fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed) > 0
    }
}

/// Counts one part as running for as long as it is held.
struct RunningPart(Arc<Parts>);

impl RunningPart {
    fn new(parts: Arc<Parts>) -> Self {
        for parts in parts.chain() {
            parts.running.fetch_add(1, Ordering::Relaxed);
        }
        Self(parts)
    }
}

impl Drop for RunningPart {
    fn drop(&mut self) {
        for parts in self.0.chain() {
            parts.running.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

tokio::task_local! {
    static PARTS: Arc<Parts>;
}

/// Runs one part of a call: the change and the note of what it changed. Once it
/// has started it is finished, also when the call is stopped. In a stopped call
/// it never starts, and the call ends there.
pub async fn run_part<T>(work: impl Future<Output = T>) -> T {
    let Ok(parts) = PARTS.try_with(Arc::clone) else {
        return work.await;
    };
    if parts.is_stopped() {
        return std::future::pending().await;
    }
    let _running = RunningPart::new(parts);
    work.await
}

/// A call that may work in parts ([`run_part`]) and can be stopped after the
/// part that runs.
pub struct PartedRun<'a, T> {
    work: Option<BoxFuture<'a, T>>,
    parts: Arc<Parts>,
    /// Finishes the running part of a dropped call in a task of its own.
    keep: Option<fn(BoxFuture<'a, T>, Arc<Parts>)>,
}

impl<'a, T> PartedRun<'a, T> {
    /// A call that ends when it is dropped, also inside a part.
    pub fn new(work: impl Future<Output = T> + Send + 'a) -> Self {
        let parts = Arc::new(Parts {
            outer: PARTS.try_with(Arc::clone).ok(),
            ..Parts::default()
        });
        Self {
            work: Some(Box::pin(PARTS.scope(Arc::clone(&parts), work))),
            parts,
            keep: None,
        }
    }

    /// Whether a part has started and not finished.
    pub fn in_part(&self) -> bool {
        self.work.is_some() && self.parts.is_running()
    }

    /// The result of the whole call. Dropping this future loses nothing.
    pub async fn finish(&mut self) -> T {
        poll_fn(|cx| self.poll_work(cx)).await
    }

    /// Stops the call: no further part starts, and the running one is waited
    /// for, at most [`PART_WAIT`]. The result, when the call ended with it.
    pub async fn stop(&mut self) -> Option<T> {
        self.parts.stopped.store(true, Ordering::Relaxed);
        tokio::time::timeout(PART_WAIT, poll_fn(|cx| self.poll_last_part(cx)))
            .await
            .ok()
            .flatten()
    }

    fn poll_work(&mut self, cx: &mut Context<'_>) -> Poll<T> {
        let Some(work) = self.work.as_mut() else {
            return Poll::Pending;
        };
        let polled = work.as_mut().poll(cx);
        if polled.is_ready() {
            self.work = None;
        }
        polled
    }

    /// Ready when no part runs. Parts only start and end while the work is
    /// polled, so nothing else has to wake this.
    fn poll_last_part(&mut self, cx: &mut Context<'_>) -> Poll<Option<T>> {
        if !self.in_part() {
            return Poll::Ready(None);
        }
        match self.poll_work(cx) {
            Poll::Ready(result) => Poll::Ready(Some(result)),
            Poll::Pending if self.in_part() => Poll::Pending,
            Poll::Pending => Poll::Ready(None),
        }
    }
}

impl<T: Send + 'static> PartedRun<'static, T> {
    /// A call whose running part is finished even when the call is dropped.
    pub fn kept(work: impl Future<Output = T> + Send + 'static) -> Self {
        let mut run = Self::new(work);
        run.keep = Some(finish_part);
        run
    }
}

/// Runs `work` to the end of its running part, in a task of its own.
fn finish_part<T: Send + 'static>(work: BoxFuture<'static, T>, parts: Arc<Parts>) {
    parts.stopped.store(true, Ordering::Relaxed);
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let mut rest = PartedRun {
        work: Some(work),
        parts,
        keep: None,
    };
    runtime.spawn(async move {
        poll_fn(|cx| rest.poll_last_part(cx)).await;
    });
}

impl<T> Drop for PartedRun<'_, T> {
    fn drop(&mut self) {
        if !self.in_part() {
            return;
        }
        if let (Some(work), Some(keep)) = (self.work.take(), self.keep) {
            keep(work, Arc::clone(&self.parts));
        }
    }
}

/// Whether a mail call names a list of messages, so that it can always say how
/// many of them are done, also none.
pub fn counts_messages(args: &serde_json::Value) -> bool {
    ["refs", "ids"]
        .iter()
        .any(|key| args.get(key).is_some_and(serde_json::Value::is_array))
}

/// A tab as it stood before a call grouped, moved or closed it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlacedTab {
    pub tab: String,
    pub space: String,
    pub group: Option<String>,
    /// The tab listed after it in its Space, and that tab's group.
    pub behind: Option<(String, Option<String>)>,
    /// In the open tabs of the sidebar, where its order can be put back.
    pub today: bool,
    /// The closed-tab id, when the call closed it.
    pub closed: Option<String>,
}

/// The tabs of one call in sidebar order, and the names of their groups.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TabLayout {
    pub tabs: Vec<PlacedTab>,
    pub groups: Vec<(String, String)>,
}

/// A removed bookmark, so it can be made again. The address is kept only here
/// and is never printed.
#[derive(Clone, Eq, PartialEq)]
pub struct RemovedBookmark {
    pub title: String,
    pub url: String,
    pub parent: Option<i64>,
    pub index: u32,
}

impl std::fmt::Debug for RemovedBookmark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemovedBookmark").finish_non_exhaustive()
    }
}

/// A bookmark or folder, and the folder and place it had before a move.
pub type BookmarkPlace = (i64, Option<i64>, u32);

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
    BookmarkRemove(RemovedBookmark),
    /// The title before.
    BookmarkRename {
        id: i64,
        title: String,
    },
    /// In the order the call moved them.
    BookmarkMove {
        moved: Vec<BookmarkPlace>,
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
    MovedMail {
        moves: Vec<MovedMail>,
    },
    MailFlags {
        flags: Vec<MailFlags>,
    },
    Tabs(TabLayout),
    /// Undo writes back `restore` first, then deletes `delete`.
    CalendarChange {
        delete: Vec<CalendarCreated>,
        restore: Vec<CalendarBefore>,
    },
}

impl UndoAction {
    pub fn tool_name(&self) -> &'static str {
        match self {
            Self::SettingsChange { .. } => "settings_change",
            Self::BookmarkAdd { .. } => "bookmark_add",
            Self::BookmarkRemove(_) => "bookmark_remove",
            Self::BookmarkRename { .. } => "bookmark_rename",
            Self::BookmarkMove { .. } => "bookmark_move",
            Self::NoteCreate { .. } => "note_create",
            Self::TaskCreate { .. } => "task_create",
            Self::FocusTab { .. } => "focus_tab",
            Self::NoteDelete { .. } => "note_delete",
            Self::TaskDelete { .. } => "task_delete",
            Self::MovedMail { .. } => "mail_move",
            Self::MailFlags { .. } => "mail_flag",
            Self::Tabs(_) => "tabs_change",
            Self::CalendarChange { .. } => "calendar_change",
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
    /// Makes a removed bookmark again, in the top folder if its folder is gone.
    fn restore_bookmark(&self, removed: &RemovedBookmark) -> bool;
    fn rename_bookmark(&self, id: i64, title: &str) -> bool;
    /// Moves back, to the top folder where the old folder is gone.
    fn move_bookmarks_back(&self, moved: &[BookmarkPlace]) -> bool;
    fn delete_note(&self, id: &str) -> bool;
    fn delete_task(&self, id: &str) -> bool;
    fn focus_tab(&self, tab_id: &str) -> bool;
    /// Takes a deleted note back out of the trash.
    fn restore_note(&self, id: &str) -> bool;
    /// Takes a deleted task back out of the trash.
    fn restore_task(&self, id: &str) -> bool;
    /// Moves mail back where it came from; `true` when all of it came back.
    fn move_mail_back(&self, moves: &[MovedMail]) -> bool;
    fn restore_mail_flags(&self, flags: &[MailFlags]) -> bool;
    /// Puts grouped, moved and closed tabs back; tabs that are gone are left out.
    fn restore_tabs(&self, layout: &TabLayout) -> bool;
    fn restore_calendar(&self, delete: &[CalendarCreated], restore: &[CalendarBefore]) -> bool;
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
        UndoAction::BookmarkRemove(removed) => executor.restore_bookmark(removed),
        UndoAction::BookmarkRename { id, title } => executor.rename_bookmark(*id, title),
        UndoAction::BookmarkMove { moved } => executor.move_bookmarks_back(moved),
        UndoAction::NoteCreate { id } => executor.delete_note(id),
        UndoAction::TaskCreate { id } => executor.delete_task(id),
        UndoAction::FocusTab { previous_tab } => executor.focus_tab(previous_tab),
        UndoAction::NoteDelete { id } => executor.restore_note(id),
        UndoAction::TaskDelete { id } => executor.restore_task(id),
        UndoAction::MovedMail { moves } => executor.move_mail_back(moves),
        UndoAction::MailFlags { flags } => executor.restore_mail_flags(flags),
        UndoAction::Tabs(layout) => executor.restore_tabs(layout),
        UndoAction::CalendarChange { delete, restore } => {
            executor.restore_calendar(delete, restore)
        }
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

    #[test]
    fn a_calendar_record_over_the_limit_is_no_undo() {
        let one = |text: String| {
            calendar_change(
                Vec::new(),
                vec![("c".to_owned(), text, String::new(), None)],
            )
        };
        assert!(one("x".repeat(100)).is_some());
        assert_eq!(one("x".repeat(MAX_CALENDAR_UNDO_BYTES)), None);
        assert_eq!(calendar_change(Vec::new(), Vec::new()), None);
    }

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
        fn restore_bookmark(&self, removed: &RemovedBookmark) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("restore-bookmark:{}", removed.title));
            true
        }
        fn rename_bookmark(&self, id: i64, title: &str) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("rename:{id}:{title}"));
            true
        }
        fn move_bookmarks_back(&self, moved: &[BookmarkPlace]) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("move-bookmarks:{}", moved.len()));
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
        fn restore_calendar(&self, delete: &[CalendarCreated], restore: &[CalendarBefore]) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("calendar:{}:{}", delete.len(), restore.len()));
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
        fn move_mail_back(&self, moves: &[MovedMail]) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("move:{}", moves.len()));
            true
        }
        fn restore_mail_flags(&self, flags: &[MailFlags]) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("flags:{}", flags.len()));
            true
        }
        fn restore_tabs(&self, layout: &TabLayout) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push(format!("tabs:{}", layout.tabs.len()));
            true
        }
    }

    /// A call of two parts of 50. The first waits for `lookup` after its move.
    async fn two_parts(done: Arc<AtomicUsize>, lookup: Arc<tokio::sync::Notify>) {
        for _ in 0..2 {
            run_part(async {
                lookup.notified().await;
                done.fetch_add(50, Ordering::Relaxed);
            })
            .await;
            tokio::task::yield_now().await;
        }
    }

    /// Polls `run` once, which starts its first part.
    async fn start(run: &mut PartedRun<'_, ()>) {
        tokio::select! {
            biased;
            () = run.finish() => panic!("the first part waits"),
            () = std::future::ready(()) => {}
        }
    }

    #[tokio::test]
    async fn a_stopped_call_finishes_its_part_and_starts_no_other() {
        let (done, lookup) = (Arc::default(), Arc::default());
        let mut run = PartedRun::new(two_parts(Arc::clone(&done), Arc::clone(&lookup)));
        start(&mut run).await;
        assert!(run.in_part());
        lookup.notify_one();
        assert_eq!(run.stop().await, None);
        assert!(!run.in_part());
        assert_eq!(done.load(Ordering::Relaxed), 50);
    }

    #[tokio::test]
    async fn a_dropped_call_still_finishes_and_counts_its_part() {
        let (done, lookup) = (Arc::default(), Arc::default());
        let mut run = PartedRun::kept(two_parts(Arc::clone(&done), Arc::clone(&lookup)));
        start(&mut run).await;
        drop(run);
        lookup.notify_one();
        // The task that finishes the part ends and lets go of the counter.
        tokio::time::timeout(Duration::from_secs(5), async {
            while Arc::strong_count(&done) > 1 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the part ends");
        assert_eq!(done.load(Ordering::Relaxed), 50);
    }

    #[tokio::test]
    async fn stopping_the_outer_call_waits_for_a_part_of_the_inner_one() {
        let (done, lookup) = (Arc::default(), Arc::default());
        let inner = two_parts(Arc::clone(&done), Arc::clone(&lookup));
        let mut run = PartedRun::new(async move { PartedRun::kept(inner).finish().await });
        start(&mut run).await;
        assert!(run.in_part());
        lookup.notify_one();
        assert_eq!(run.stop().await, None);
        assert_eq!(done.load(Ordering::Relaxed), 50);
    }

    #[test]
    fn parts_of_the_same_folders_are_one_move() {
        let log = MailChanges::default();
        assert_eq!(mail_undo(&log), None);
        let part = |to: &str, place| {
            MailChange::Moved(MovedMail {
                account: "a".into(),
                from: "INBOX".into(),
                to: to.into(),
                places: vec![place],
            })
        };
        for change in [part("Trash", 1), part("Trash", 2), part("Old", 3)] {
            add_mail_change(&log, change);
        }
        let Some(UndoAction::MovedMail { moves }) = mail_undo(&log) else {
            panic!("a move");
        };
        assert_eq!(moves.len(), 2);
        assert_eq!(moves[0].places, [1, 2]);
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
    fn each_bookmark_change_is_undone_once_and_never_prints_the_address() {
        let removed = UndoAction::BookmarkRemove(RemovedBookmark {
            title: "T".into(),
            url: "https://example.com/secret".into(),
            parent: None,
            index: 0,
        });
        assert!(!format!("{removed:?}").contains("secret"));
        let mut stack = UndoStack::default();
        let exec = FakeExecutor::default();
        for action in [
            removed,
            UndoAction::BookmarkRename {
                id: 3,
                title: "Old".into(),
            },
            UndoAction::BookmarkMove {
                moved: vec![(3, Some(1), 0)],
            },
        ] {
            let id = stack.push(action);
            apply_undo(&stack.take(&id).unwrap(), &exec).unwrap();
            assert_eq!(stack.take(&id), Err(UndoError::AlreadyUndone));
        }
        assert_eq!(
            *exec.calls.lock().unwrap(),
            ["restore-bookmark:T", "rename:3:Old", "move-bookmarks:1"]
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
