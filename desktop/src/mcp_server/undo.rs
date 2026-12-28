//! Undo for the changes of outside AI apps (T-1074): read or unread, flags and
//! moved mail,
//! a created event and grouped, moved or closed tabs. The operation that puts things back is stored in the activity row and
//! runs once, only when the person asks for it.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use tauri::AppHandle;
use zephium_core::bookmarks::{BookmarkReply, BookmarkRequest};
use zephium_core::ids::ProfileId;
use zephium_core::mcp_server::{McpActivity, MAX_MCP_UNDO_BYTES};
use zephium_core::ports::store::Store as _;
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::undo::{
    mail_undo, BookmarkPlace, CalendarBefore, CalendarCreated, CalendarRestorer as _, MailChanges,
    MailFlags, MovedMail, PlacedTab, RemovedBookmark, TabLayout, UndoAction,
};

use crate::mail::AskOrg;

/// What puts one call back. `read` and `flagged` are the values to restore.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum UndoOp {
    MarkRead {
        #[serde(serialize_with = "pack", deserialize_with = "unpack")]
        refs: Vec<MailRefV1>,
        read: bool,
    },
    Flag {
        #[serde(serialize_with = "pack", deserialize_with = "unpack")]
        refs: Vec<MailRefV1>,
        flagged: bool,
    },
    DeleteCreated {
        calendar: String,
        uid: String,
        /// The call made a repeating event: the whole series is deleted.
        #[serde(default)]
        series: bool,
        /// The revision the event was made with; older rows have none.
        #[serde(default)]
        revision: Option<String>,
    },
    /// See `UndoAction::CalendarChange`.
    CalendarChange {
        delete: Vec<CalendarCreated>,
        restore: Vec<CalendarBefore>,
    },
    /// Account, folder before, folder after and the numbers there as ranges.
    MovedMail {
        moves: Vec<(String, String, String, String)>,
    },
    /// See `UndoAction::BookmarkRemove`. The address is only in this text.
    BookmarkRemove {
        title: String,
        url: String,
        parent: Option<i64>,
        index: u32,
    },
    BookmarkRename {
        id: i64,
        title: String,
    },
    BookmarkMove {
        moved: Vec<BookmarkPlace>,
    },
    /// The tabs of a call as they stood, and their groups' names.
    Tabs {
        tabs: Vec<StoredTab>,
        groups: Vec<(String, String)>,
    },
}

/// A [`PlacedTab`] without field names, so a full call fits in the row.
type StoredTab = (
    String,
    String,
    Option<String>,
    Option<(String, Option<String>)>,
    bool,
    Option<String>,
);

/// The Undo text of what a tool recorded: tabs, bookmarks, moved mail or a
/// calendar change.
pub(super) fn tabs(action: &UndoAction) -> Option<String> {
    let layout = match action {
        UndoAction::Tabs(layout) => layout,
        UndoAction::CalendarChange { delete, restore } => {
            return UndoOp::CalendarChange {
                delete: delete.clone(),
                restore: restore.clone(),
            }
            .to_text();
        }
        // A deleted draft: it was moved to Trash.
        UndoAction::MovedMail { moves } => return moved_mail(moves.clone()).to_text(),
        UndoAction::BookmarkRemove(removed) => {
            return UndoOp::BookmarkRemove {
                title: removed.title.clone(),
                url: removed.url.clone(),
                parent: removed.parent,
                index: removed.index,
            }
            .to_text();
        }
        UndoAction::BookmarkRename { id, title } => {
            return UndoOp::BookmarkRename {
                id: *id,
                title: title.clone(),
            }
            .to_text();
        }
        UndoAction::BookmarkMove { moved } => {
            return UndoOp::BookmarkMove {
                moved: moved.clone(),
            }
            .to_text();
        }
        _ => return None,
    };
    UndoOp::Tabs {
        tabs: layout
            .tabs
            .iter()
            .cloned()
            .map(|t| (t.tab, t.space, t.group, t.behind, t.today, t.closed))
            .collect(),
        groups: layout.groups.clone(),
    }
    .to_text()
}

/// Sorted numbers as `1-50,60`: moved mail mostly gets numbers in a row.
fn to_ranges(places: &[u32]) -> String {
    let mut sorted = places.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for place in sorted {
        match ranges.last_mut() {
            Some((_, end)) if end.checked_add(1) == Some(place) => *end = place,
            _ => ranges.push((place, place)),
        }
    }
    ranges
        .into_iter()
        .map(|(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Reads [`to_ranges`] back; a part that is not valid is left out, and no more
/// numbers than one call moves are read.
fn from_ranges(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|range| {
            let (start, end) = range.split_once('-').unwrap_or((range, range));
            Some(start.parse::<u32>().ok()?..=end.parse::<u32>().ok()?)
        })
        .flatten()
        .filter(|place| *place != 0)
        .take(MAX_UNDO_MESSAGES)
        .collect()
}

/// Most messages one call changes.
const MAX_UNDO_MESSAGES: usize = 500;

/// The Undo text of what the finished parts of a mail call changed.
pub(super) fn noted(changed: &MailChanges) -> Option<String> {
    let moves = match mail_undo(changed)? {
        UndoAction::MovedMail { moves } => moves,
        UndoAction::MailFlags { flags } => return marked(flags)?.to_text(),
        _ => return None,
    };
    moved_mail(moves).to_text()
}

fn moved_mail(moves: Vec<MovedMail>) -> UndoOp {
    UndoOp::MovedMail {
        moves: moves
            .into_iter()
            .map(|moved| {
                let places = to_ranges(&moved.places);
                (moved.account, moved.from, moved.to, places)
            })
            .collect(),
    }
}

/// The marks to restore. One call sets one mark to one value.
fn marked(flags: Vec<MailFlags>) -> Option<UndoOp> {
    let (flagged, before) = flags.first().map(|marks| (marks.flagged, marks.before))?;
    let refs = flags
        .into_iter()
        .flat_map(|marks| {
            let (account, folder) = (marks.account, marks.folder);
            marks.uids.into_iter().map(move |uid| MailRefV1 {
                account: account.clone(),
                folder: folder.clone(),
                uid,
            })
        })
        .collect();
    Some(if flagged {
        UndoOp::Flag {
            refs,
            flagged: before,
        }
    } else {
        UndoOp::MarkRead { refs, read: before }
    })
}

impl UndoOp {
    /// The text for the activity row; `None` (no Undo) when it is too long.
    pub(super) fn to_text(&self) -> Option<String> {
        serde_json::to_string(self)
            .ok()
            .filter(|text| text.len() <= MAX_MCP_UNDO_BYTES)
    }

    fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// Account, folder and the uids of its messages.
type Group = (String, String, Vec<u32>);

fn grouped(refs: &[MailRefV1]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for reference in refs {
        match groups.iter_mut().find(|(account, folder, _)| {
            *account == reference.account && *folder == reference.folder
        }) {
            Some((_, _, uids)) => uids.push(reference.uid),
            None => groups.push((
                reference.account.clone(),
                reference.folder.clone(),
                vec![reference.uid],
            )),
        }
    }
    groups
}

/// Stores the refs grouped, so a full call on one folder fits in the row.
fn pack<S: Serializer>(refs: &[MailRefV1], serializer: S) -> Result<S::Ok, S::Error> {
    grouped(refs).serialize(serializer)
}

/// Reads grouped refs, or the one-by-one form of older rows.
fn unpack<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<MailRefV1>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Grouped(Vec<Group>),
        Single(Vec<MailRefV1>),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Single(refs) => refs,
        Stored::Grouped(groups) => groups
            .into_iter()
            .flat_map(|(account, folder, uids)| {
                uids.into_iter().map(move |uid| MailRefV1 {
                    account: account.clone(),
                    folder: folder.clone(),
                    uid,
                })
            })
            .collect(),
    })
}

/// The line `calendar_create` ends its answer with.
const CREATED_REF: &str = "\nevent-ref: ";

/// Splits the event reference off a `calendar_create` answer: the text without
/// it, and the Undo that deletes that event.
pub(super) fn created(content: &str) -> (&str, Option<UndoOp>) {
    let Some((text, named)) = content.rsplit_once(CREATED_REF) else {
        return (content, None);
    };
    let op = serde_json::from_str::<(String, String, bool, String)>(named)
        .map(|(calendar, uid, series, revision)| (calendar, uid, series, Some(revision)))
        .or_else(|_| {
            serde_json::from_str::<(String, String, bool)>(named)
                .map(|(calendar, uid, series)| (calendar, uid, series, None))
        })
        .or_else(|_| {
            serde_json::from_str::<(String, String)>(named)
                .map(|(calendar, uid)| (calendar, uid, false, None))
        })
        .ok()
        .map(|(calendar, uid, series, revision)| UndoOp::DeleteCreated {
            calendar,
            uid,
            series,
            revision,
        });
    (text, op)
}

/// The refs whose state differs from `target`. A message whose state is not
/// known is left out.
fn changing(states: &[(MailRefV1, Option<bool>)], target: bool) -> Vec<MailRefV1> {
    let mut out: Vec<MailRefV1> = Vec::new();
    for (reference, state) in states {
        if state.is_some_and(|state| state != target) && !out.contains(reference) {
            out.push(reference.clone());
        }
    }
    out
}

/// The Undo of a call of the MCP tool `tool`, read before it runs.
pub(super) async fn before(tool: &str, args: &Value) -> Option<UndoOp> {
    let (key, flag) = match tool {
        "mail_mark_read" => ("read", false),
        "mail_flag" => ("flagged", true),
        _ => return None,
    };
    let target = args.get(key)?.as_bool()?;
    let refs: Vec<MailRefV1> = serde_json::from_value(args.get("refs")?.clone()).ok()?;
    // The tool takes no more than this; do not read the cache for a longer list.
    if refs.len() > MAX_UNDO_MESSAGES {
        return None;
    }
    let mut states = Vec::with_capacity(refs.len());
    // One at a time: the answer names a uid only, which two folders may share.
    for reference in refs {
        let found = crate::mail::ask_tools::ask_flag_state(std::slice::from_ref(&reference))
            .await
            .ok()?;
        let state = found
            .first()
            .map(|(_, seen, flagged)| if flag { *flagged } else { *seen });
        states.push((reference, state));
    }
    let refs = changing(&states, target);
    if refs.is_empty() {
        return None;
    }
    Some(if flag {
        UndoOp::Flag {
            refs,
            flagged: !target,
        }
    } else {
        UndoOp::MarkRead {
            refs,
            read: !target,
        }
    })
}

/// Finds row `id` and takes its Undo through `take`, which clears it, so a
/// second call gets `None`.
pub(super) fn claim(
    id: i64,
    rows: &[McpActivity],
    take: impl FnOnce(i64) -> Option<Option<String>>,
) -> Option<(McpActivity, UndoOp)> {
    let row = rows.iter().find(|row| row.id == id)?.clone();
    let op = UndoOp::from_text(&take(id)??)?;
    Some((row, op))
}

async fn organize(app: &AppHandle, refs: &[MailRefV1], action: AskOrg) -> bool {
    let mut ok = true;
    for (account, folder, uids) in grouped(refs) {
        // A failed group does not stop the others from being put back.
        for part in uids.chunks(crate::mcp_server::tools::mail::PART) {
            ok &= crate::mail::ask_tools::ask_organize(app, &account, &folder, part, &action)
                .await
                .is_ok();
        }
    }
    ok
}

/// Deletes exactly the event `uid` of `calendar`, unless it has since gained
/// guests or, when it was made as a single event, a repeat. With a revision,
/// any later change refuses it.
async fn delete_created(
    app: &AppHandle,
    calendar: &str,
    uid: &str,
    series: bool,
    revision: Option<&str>,
) -> bool {
    if !crate::calendar::ask_enabled() {
        return false;
    }
    let Ok(service) = crate::calendar::ask_service(app) else {
        return false;
    };
    let plain = service
        .find_by_uid(uid)
        .into_iter()
        .find(|item| item.calendar_id == calendar)
        .is_some_and(|item| {
            let event = item.event;
            let single = !event.is_recurring()
                && event.recurrence_id.is_none()
                && event.overrides.is_empty();
            (series || single) && event.attendees.is_empty()
        });
    if !plain {
        return false;
    }
    if let Some(revision) = revision {
        let delete = [(calendar.to_owned(), uid.to_owned(), revision.to_owned())];
        let host = crate::assist_v2::CalendarUndoHost(app.clone());
        return host.restore_calendar(&delete, &[]).await;
    }
    if service.delete_event(calendar, uid).await.is_err() {
        return false;
    }
    crate::calendar::ask_changed(app);
    true
}

/// Runs bookmark requests off the async runtime, then has an open panel read again.
async fn bookmarks(
    app: &AppHandle,
    profile: ProfileId,
    work: impl FnOnce(&mut dyn FnMut(BookmarkRequest) -> BookmarkReply) -> bool + Send + 'static,
) -> bool {
    let Some(store) = crate::page_assist::store() else {
        return false;
    };
    let done =
        tokio::task::spawn_blocking(move || work(&mut |request| store.bookmarks(profile, request)))
            .await
            .unwrap_or(false);
    // A failed step may still have written something.
    crate::announce_saved(app, "bookmarks");
    done
}

/// Runs `op`. `true` when everything was put back; tabs that are gone since are
/// left out and do not make it fail.
pub(super) async fn apply(app: &AppHandle, profile: ProfileId, op: &UndoOp) -> bool {
    match op {
        UndoOp::MarkRead { refs, read } => organize(app, refs, AskOrg::MarkRead(*read)).await,
        UndoOp::Flag { refs, flagged } => organize(app, refs, AskOrg::Flag(*flagged)).await,
        UndoOp::DeleteCreated {
            calendar,
            uid,
            series,
            revision,
        } => delete_created(app, calendar, uid, *series, revision.as_deref()).await,
        UndoOp::CalendarChange { delete, restore } => {
            crate::assist_v2::CalendarUndoHost(app.clone())
                .restore_calendar(delete, restore)
                .await
        }
        UndoOp::MovedMail { moves } => {
            let (mut back, mut all) = (0, 0);
            for (account, from, to, ranges) in moves {
                let places = from_ranges(ranges);
                all += places.len();
                back +=
                    crate::mail::ask_tools::ask_move_back(app, account, from, to, &places).await;
            }
            back == all
        }
        UndoOp::BookmarkRemove {
            title,
            url,
            parent,
            index,
        } => {
            let removed = RemovedBookmark {
                title: title.clone(),
                url: url.clone(),
                parent: *parent,
                index: *index,
            };
            bookmarks(app, profile, move |ask| {
                crate::assist_v2::restore_bookmark(ask, &removed)
            })
            .await
        }
        UndoOp::BookmarkRename { id, title } => {
            let (id, title) = (*id, title.clone());
            bookmarks(app, profile, move |ask| {
                matches!(
                    ask(BookmarkRequest::Rename { id, title }),
                    BookmarkReply::Done
                )
            })
            .await
        }
        UndoOp::BookmarkMove { moved } => {
            let moved = moved.clone();
            bookmarks(app, profile, move |ask| {
                crate::assist_v2::move_bookmarks_back(ask, &moved)
            })
            .await
        }
        UndoOp::Tabs { tabs, groups } => {
            let layout = TabLayout {
                tabs: tabs
                    .iter()
                    .cloned()
                    .map(|(tab, space, group, behind, today, closed)| PlacedTab {
                        tab,
                        space,
                        group,
                        behind,
                        today,
                        closed,
                    })
                    .collect(),
                groups: groups.clone(),
            };
            crate::assist_tools::restore_tabs(app, profile, &layout)
                .await
                .is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn reference(folder: &str, uid: u32) -> MailRefV1 {
        MailRefV1 {
            account: "account".to_owned(),
            folder: folder.to_owned(),
            uid,
        }
    }

    #[test]
    fn an_op_round_trips_within_the_limit() {
        let ops = [
            UndoOp::MarkRead {
                refs: vec![reference("INBOX", 1)],
                read: false,
            },
            UndoOp::Flag {
                refs: vec![reference("INBOX", 2)],
                flagged: true,
            },
            UndoOp::DeleteCreated {
                calendar: "cal".to_owned(),
                uid: "uid".to_owned(),
                series: true,
                revision: Some("r".to_owned()),
            },
            UndoOp::CalendarChange {
                delete: vec![("cal".to_owned(), "uid".to_owned(), "r".to_owned())],
                restore: vec![("cal".to_owned(), "ics".to_owned(), String::new(), None)],
            },
        ];
        for op in ops {
            let text = op.to_text().expect("fits");
            assert!(text.len() <= MAX_MCP_UNDO_BYTES);
            assert_eq!(UndoOp::from_text(&text), Some(op));
        }
        let long = UndoOp::MarkRead {
            refs: (1..=100)
                .map(|uid| reference(&format!("{uid}{}", "f".repeat(100)), uid))
                .collect(),
            read: true,
        };
        assert_eq!(long.to_text(), None);
    }

    #[test]
    fn the_three_bookmark_changes_are_recorded() {
        for action in [
            UndoAction::BookmarkRemove(RemovedBookmark {
                title: "T".to_owned(),
                url: "https://example.com/".to_owned(),
                parent: Some(1),
                index: 0,
            }),
            UndoAction::BookmarkRename {
                id: 2,
                title: "Old".to_owned(),
            },
            UndoAction::BookmarkMove {
                moved: vec![(2, None, 3)],
            },
        ] {
            let text = tabs(&action).expect("fits");
            assert!(UndoOp::from_text(&text).is_some());
        }
    }

    #[test]
    fn fifty_refs_of_one_folder_fit() {
        let op = UndoOp::Flag {
            refs: (0..50)
                .map(|uid| reference(&"f".repeat(256), u32::MAX - uid))
                .collect(),
            flagged: true,
        };
        let text = op.to_text().expect("fits");
        assert_eq!(UndoOp::from_text(&text), Some(op));
    }

    #[test]
    fn moved_mail_is_grouped_stored_as_ranges_and_bounded() {
        use zephium_work_composition::page_assist::undo::{add_mail_change, MailChange};
        let changed = MailChanges::default();
        assert_eq!(noted(&changed), None);
        for part in [(1..=50).collect::<Vec<u32>>(), (51..=100).collect()] {
            add_mail_change(
                &changed,
                MailChange::Moved(MovedMail {
                    account: "account".to_owned(),
                    from: "INBOX".to_owned(),
                    to: "Trash".to_owned(),
                    places: part,
                }),
            );
        }
        let text = noted(&changed).expect("fits");
        assert_eq!(
            UndoOp::from_text(&text),
            Some(UndoOp::MovedMail {
                moves: vec![(
                    "account".to_owned(),
                    "INBOX".to_owned(),
                    "Trash".to_owned(),
                    "1-100".to_owned(),
                )],
            })
        );
        // The worst case of one call: 500 numbers with gaps between them.
        let apart: Vec<u32> = (0..500).map(|index| 1_000_000 + index * 2).collect();
        let ranges = to_ranges(&apart);
        assert_eq!(from_ranges(&ranges), apart);
        assert!(ranges.len() < MAX_MCP_UNDO_BYTES);
        assert_eq!(from_ranges("0,x,3-4,9-1"), [3, 4]);
        assert_eq!(from_ranges("1-4000000000").len(), MAX_UNDO_MESSAGES);
    }

    #[test]
    fn a_deleted_draft_is_put_back() {
        let action = UndoAction::MovedMail {
            moves: vec![MovedMail {
                account: "account".to_owned(),
                from: "Drafts".to_owned(),
                to: "Trash".to_owned(),
                places: vec![4],
            }],
        };
        assert_eq!(
            UndoOp::from_text(&tabs(&action).expect("fits")),
            Some(UndoOp::MovedMail {
                moves: vec![(
                    "account".to_owned(),
                    "Drafts".to_owned(),
                    "Trash".to_owned(),
                    "4".to_owned(),
                )],
            })
        );
    }

    #[test]
    fn marks_the_finished_parts_noted_are_put_back() {
        use zephium_work_composition::page_assist::undo::{add_mail_change, MailChange};
        let changed = MailChanges::default();
        add_mail_change(
            &changed,
            MailChange::Flags(MailFlags {
                account: "account".to_owned(),
                folder: "INBOX".to_owned(),
                uids: vec![3],
                flagged: false,
                before: false,
            }),
        );
        assert_eq!(
            UndoOp::from_text(&noted(&changed).expect("fits")),
            Some(UndoOp::MarkRead {
                refs: vec![reference("INBOX", 3)],
                read: false,
            })
        );
    }

    #[test]
    fn an_old_row_is_still_read() {
        let old =
            r#"{"MarkRead":{"refs":[{"account":"account","folder":"INBOX","uid":3}],"read":true}}"#;
        assert_eq!(
            UndoOp::from_text(old),
            Some(UndoOp::MarkRead {
                refs: vec![reference("INBOX", 3)],
                read: true,
            })
        );
    }

    #[test]
    fn a_created_event_carries_an_undo_of_exactly_that_uid() {
        assert!(include_str!("../assist_tools/calendar_write.rs")
            .contains(r#"const CREATED_REF: &str = "event-ref: ";"#));
        let (text, op) = created("Event created.\nevent-ref: [\"cal-1\",\"a\\\"b@zephium\"]");
        assert_eq!(text, "Event created.");
        assert_eq!(
            op,
            Some(UndoOp::DeleteCreated {
                calendar: "cal-1".to_owned(),
                uid: "a\"b@zephium".to_owned(),
                series: false,
                revision: None,
            })
        );
        let (_, checked) = created("Event created.\nevent-ref: [\"c\",\"u\",false,\"r\"]");
        assert!(matches!(
            checked,
            Some(UndoOp::DeleteCreated {
                revision: Some(_),
                ..
            })
        ));
        let (_, series) = created("Event created.\nevent-ref: [\"c\",\"u\",true]");
        assert!(matches!(
            series,
            Some(UndoOp::DeleteCreated { series: true, .. })
        ));
        assert_eq!(created("Event created."), ("Event created.", None));
    }

    #[test]
    fn a_calendar_record_is_stored_whole_or_not_at_all() {
        let action = |text: String| UndoAction::CalendarChange {
            delete: Vec::new(),
            restore: vec![("cal".to_owned(), text, String::new(), None)],
        };
        assert!(tabs(&action("x".to_owned())).is_some());
        assert_eq!(tabs(&action("x".repeat(MAX_MCP_UNDO_BYTES))), None);
    }

    #[test]
    fn a_second_undo_of_the_same_row_gets_nothing() {
        let op = UndoOp::Flag {
            refs: vec![reference("INBOX", 1)],
            flagged: false,
        };
        let stored = Mutex::new(op.to_text());
        let rows = [McpActivity {
            id: 7,
            profile: ProfileId::from(1),
            at: 0,
            app_id: "app".to_owned(),
            area: "mail".to_owned(),
            tool: "mail_flag".to_owned(),
            risk: "change".to_owned(),
            result: "ok".to_owned(),
            duration_ms: 0,
            undo: None,
        }];
        let take = |_: i64| Some(stored.lock().unwrap().take());
        assert_eq!(claim(7, &rows, take).map(|(_, op)| op), Some(op));
        assert!(claim(7, &rows, take).is_none());
        assert!(claim(8, &rows, take).is_none());
    }

    #[test]
    fn refs_whose_state_does_not_change_are_left_out() {
        let states = [
            (reference("INBOX", 1), Some(false)),
            (reference("INBOX", 2), Some(true)),
            (reference("INBOX", 3), None),
            (reference("Other", 1), Some(false)),
            (reference("INBOX", 1), Some(false)),
        ];
        assert_eq!(
            changing(&states, true),
            [reference("INBOX", 1), reference("Other", 1)]
        );
    }
}
