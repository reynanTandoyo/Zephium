//! Tools for calendar files and public holidays (`docs/fork-ai-tools.md`, T-1372):
//! `calendar_import` (an `.ics` mail attachment or a finished download),
//! `calendar_export` (into Downloads) and `calendar_holidays`. The model never
//! names a path: a file is found by a message and part or by a download id.

use std::sync::Arc;

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_calendar::jiff::{tz::TimeZone, Timestamp};
use zephium_calendar::model::Event;
use zephium_calendar::{ical, CalendarError, CalendarService};
use zephium_core::downloads::{DownloadState, DownloadStoreCall, DownloadStoreReply};
use zephium_core::ids::{DownloadId, ProfileId};
use zephium_core::ports::store::Store as _;
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{feature_gate, join_bounded, one_line, private_now, spec};
use super::mail_read::{mail_gate, parse_ref, refusal_of};
use crate::calendar::files;

const IMPORT: &str = "calendar_import";
const EXPORT: &str = "calendar_export";
const HOLIDAYS: &str = "calendar_holidays";
const MAX_ID: usize = 256;
/// Most events one import writes, as in the calendar service.
const MAX_EVENTS: usize = 500;
/// Most event titles the import card shows.
const SHOWN_TITLES: usize = 5;
const STORE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "calendar_manage",
        action: "import",
        inner: IMPORT,
        outside: true,
    },
    Row {
        group: "calendar_manage",
        action: "export",
        inner: EXPORT,
        outside: true,
    },
    Row {
        group: "calendar_find",
        action: "holidays",
        inner: HOLIDAYS,
        outside: true,
    },
];

pub(crate) struct CalendarFilesTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl CalendarFilesTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

/// Where an import reads its file from.
#[derive(Clone, Debug, PartialEq)]
enum Origin {
    Mail { reference: MailRefV1, part: u32 },
    Download(DownloadId),
}

#[derive(Clone, Debug, PartialEq)]
enum Plan {
    Import { calendar: String, from: Origin },
    Export { calendar: String },
    Holidays { country: String, year: i16 },
}

/// The years `calendar_holidays` answers for, around `now`.
const YEARS_BACK: i16 = 1;
const YEARS_AHEAD: i16 = 5;

fn this_year() -> i16 {
    Timestamp::now().to_zoned(TimeZone::system()).year()
}

/// The asked year; this year when left out.
fn year_arg(args: &Value) -> Result<i16, ToolRefusal> {
    let now = this_year();
    let Some(value) = args.get("year") else {
        return Ok(now);
    };
    value
        .as_i64()
        .and_then(|year| i16::try_from(year).ok())
        .filter(|year| (now - YEARS_BACK..=now + YEARS_AHEAD).contains(year))
        .ok_or(ToolRefusal::Argument("year"))
}

fn text_arg(args: &Value, key: &'static str) -> Result<String, ToolRefusal> {
    str_arg(args, key, MAX_ID).ok_or(ToolRefusal::Argument(key))
}

/// The checked call. No gate, no store.
fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        IMPORT => &["to_calendar", "mail", "part", "download"],
        EXPORT => &["calendar"],
        HOLIDAYS => &["country", "year"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        IMPORT => {
            let calendar = text_arg(args, "to_calendar")?;
            let from = match (args.get("mail"), args.get("download")) {
                (Some(mail), None) => Origin::Mail {
                    reference: parse_ref(mail)?,
                    part: args
                        .get("part")
                        .and_then(Value::as_u64)
                        .and_then(|part| u32::try_from(part).ok())
                        .ok_or(ToolRefusal::Argument("part"))?,
                },
                (None, Some(_)) if args.get("part").is_none() => {
                    let text = text_arg(args, "download")?;
                    Origin::Download(
                        DownloadId::parse(&text)
                            .filter(|id| id.to_string() == text)
                            .ok_or(ToolRefusal::Argument("download"))?,
                    )
                }
                _ => return Err(ToolRefusal::Argument("mail")),
            };
            Plan::Import { calendar, from }
        }
        EXPORT => Plan::Export {
            calendar: text_arg(args, "calendar")?,
        },
        _ => {
            let country = text_arg(args, "country")?.to_ascii_uppercase();
            if country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(ToolRefusal::Argument("country"));
            }
            Plan::Holidays {
                country,
                year: year_arg(args)?,
            }
        }
    })
}

/// Gates first (private window, Calendar off, and Mail off for a mail file),
/// then the arguments.
fn check(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    private_now()?;
    feature_gate(crate::calendar::ask_enabled())?;
    let plan = plan(tool, args)?;
    if matches!(
        plan,
        Plan::Import {
            from: Origin::Mail { .. },
            ..
        }
    ) {
        mail_gate(false, crate::mail::ask_tools::ask_enabled())?;
    }
    Ok(plan)
}

fn calendar_refusal(error: CalendarError) -> ToolRefusal {
    match error {
        CalendarError::NotFound => ToolRefusal::NotFound,
        CalendarError::TooLarge => ToolRefusal::TooLarge,
        CalendarError::InvalidInput | CalendarError::Forbidden => ToolRefusal::Invalid,
        _ => ToolRefusal::Unavailable,
    }
}

/// The name of the calendar `id`; an import also needs it to be writable.
fn calendar_name(
    service: &CalendarService,
    id: &str,
    writing: bool,
) -> Result<String, ToolRefusal> {
    let calendar = service
        .calendars()
        .into_iter()
        .find(|calendar| calendar.id == id)
        .ok_or(ToolRefusal::NotFound)?;
    if writing && calendar.read_only {
        return Err(ToolRefusal::Invalid);
    }
    Ok(calendar.name)
}

/// The number of events an import would write and the card that says so.
fn import_card(calendar: &str, events: &[Event]) -> Result<ToolPreview, ToolRefusal> {
    if events.is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    let count = events.len().min(MAX_EVENTS);
    let mut rows = vec![
        ("Calendar".to_owned(), one_line(calendar, 100)),
        ("Events".to_owned(), count.to_string()),
    ];
    rows.extend(
        events
            .iter()
            .take(SHOWN_TITLES)
            .map(|event| ("Title".to_owned(), one_line(&event.summary, 80))),
    );
    Ok(ToolPreview {
        label: "Import a calendar file".to_owned(),
        rows,
        body: None,
        items: u32::try_from(count).unwrap_or(u32::MAX),
    })
}

impl CalendarFilesTools {
    fn service(&self) -> Result<Arc<CalendarService>, ToolRefusal> {
        crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)
    }

    /// The path of a finished `.ics` download of this profile.
    async fn download_path(
        &self,
        profile: ProfileId,
        id: DownloadId,
    ) -> Result<std::path::PathBuf, ToolRefusal> {
        let (send, receive) = tokio::sync::oneshot::channel();
        let asked = self.store.download_call(
            profile,
            DownloadStoreCall::Get(id),
            Box::new(move |reply| {
                let _ = send.send(reply);
            }),
        );
        if !asked {
            return Err(ToolRefusal::Unavailable);
        }
        match tokio::time::timeout(STORE_WAIT, receive).await {
            Ok(Ok(DownloadStoreReply::Record(record))) => record
                .filter(|record| record.state == DownloadState::Completed)
                .and_then(|record| record.destination)
                .filter(|path| files::is_ics(path))
                .ok_or(ToolRefusal::NotFound),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// The checked text of the file an import names.
    async fn file_text(&self, profile: ProfileId, from: &Origin) -> Result<String, ToolRefusal> {
        match from {
            Origin::Mail { reference, part } => {
                let bytes = crate::mail::invitation_part(
                    &reference.account,
                    &reference.folder,
                    reference.uid,
                    *part,
                )
                .await
                .map_err(|error| refusal_of(error.into()))?;
                let text = String::from_utf8(bytes).map_err(|_| ToolRefusal::Invalid)?;
                Ok(text.trim_start_matches('\u{feff}').to_owned())
            }
            Origin::Download(id) => {
                let path = self.download_path(profile, *id).await?;
                tokio::task::spawn_blocking(move || files::read_ics(&path))
                    .await
                    .map_err(|_| ToolRefusal::Unavailable)?
                    .map_err(calendar_refusal)
            }
        }
    }

    async fn preview_of(&self, request: &ToolRequest) -> Result<ToolPreview, ToolRefusal> {
        let plan = check(&request.name, &request.args)?;
        match plan {
            Plan::Import { calendar, from } => {
                let name = calendar_name(self.service()?.as_ref(), &calendar, true)?;
                let text = self.file_text(request.profile, &from).await?;
                let events = ical::parse_calendar(&text).map_err(calendar_refusal)?;
                import_card(&name, &events)
            }
            Plan::Export { calendar } => {
                let name = calendar_name(self.service()?.as_ref(), &calendar, false)?;
                Ok(ToolPreview {
                    label: "Export a calendar".to_owned(),
                    rows: vec![
                        ("Calendar".to_owned(), one_line(&name, 100)),
                        ("File".to_owned(), files::export_name(&name)),
                        ("Folder".to_owned(), "Downloads".to_owned()),
                    ],
                    body: None,
                    items: 1,
                })
            }
            Plan::Holidays { country, year } => Ok(ToolPreview {
                label: "Look up public holidays".to_owned(),
                rows: vec![
                    ("Country".to_owned(), country),
                    ("Year".to_owned(), year.to_string()),
                ],
                body: None,
                items: 0,
            }),
        }
    }

    async fn run_of(&self, request: &ToolRequest) -> Result<ToolOutput, ToolRefusal> {
        let content = match check(&request.name, &request.args)? {
            Plan::Import { calendar, from } => {
                let service = self.service()?;
                calendar_name(&service, &calendar, true)?;
                let text = self.file_text(request.profile, &from).await?;
                let outcome = files::import_text(&self.app, &service, &calendar, &text)
                    .await
                    .map_err(calendar_refusal)?;
                format!(
                    "Imported {} event(s), skipped {}.",
                    outcome.added, outcome.skipped
                )
            }
            Plan::Export { calendar } => {
                let service = self.service()?;
                let name = calendar_name(&service, &calendar, false)?;
                let text = service
                    .export_calendar(&calendar)
                    .map_err(calendar_refusal)?;
                let folder = self
                    .app
                    .path()
                    .download_dir()
                    .map_err(|_| ToolRefusal::Unavailable)?;
                let file = files::export_name(&name);
                let written = tokio::task::spawn_blocking(move || {
                    files::write_new_file(&folder, &file, &text)
                })
                .await
                .map_err(|_| ToolRefusal::Unavailable)?
                .map_err(calendar_refusal)?;
                format!("Saved in Downloads as {}", one_line(&written, 120))
            }
            Plan::Holidays { country, year } => {
                let holidays = crate::calendar::public_holidays(&country, i32::from(year))
                    .await
                    .map_err(calendar_refusal)?;
                if holidays.is_empty() {
                    "No public holidays found.".to_owned()
                } else {
                    join_bounded(
                        &holidays
                            .iter()
                            .map(|day| {
                                format!("{} {}", one_line(&day.date, 10), one_line(&day.name, 100))
                            })
                            .collect::<Vec<_>>(),
                    )
                }
            }
        };
        Ok(ToolOutput {
            content,
            undo: None,
        })
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let id = json!({"type": "string", "maxLength": MAX_ID});
    vec![
        spec(
            IMPORT,
            "Import an .ics file into a calendar, from a mail attachment (mail, part) or a download.",
            json!({
                "to_calendar": id.clone(),
                "mail": {
                    "type": "object",
                    "properties": {
                        "account": {"type": "string", "maxLength": 64},
                        "folder": {"type": "string", "maxLength": MAX_ID},
                        "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
                    },
                    "required": ["account", "folder", "uid"],
                    "additionalProperties": false
                },
                "part": {"type": "integer", "minimum": 0, "maximum": u32::MAX},
                "download": id.clone(),
            }),
            &["to_calendar"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            EXPORT,
            "Save a calendar as an .ics file in Downloads.",
            json!({"calendar": id}),
            &["calendar"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            HOLIDAYS,
            "List the public holidays of a country (two-letter code); this year, or a year from last year to five years ahead.",
            json!({
                "country": {"type": "string", "maxLength": 2},
                "year": {"type": "integer", "maximum": 9999}
            }),
            &["country"],
            Source::Calendar,
            Risk::Read,
        ),
    ]
}

impl AppTools for CalendarFilesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(self.preview_of(request))
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(self.run_of(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_unknown_keys_are_refused() {
        for args in [
            json!({"to_calendar": "c", "path": "C:/a.ics"}),
            json!({"to_calendar": "c", "download": "C:/a.ics"}),
        ] {
            assert!(plan(IMPORT, &args).is_err(), "{args}");
        }
        assert!(plan(EXPORT, &json!({"calendar": "c", "path": "x"})).is_err());
    }

    #[test]
    fn missing_wrong_and_long_arguments_are_refused() {
        let long = "x".repeat(MAX_ID + 1);
        let mail = json!({"account": "a", "folder": "INBOX", "uid": 1});
        for (tool, args) in [
            (IMPORT, json!({})),
            (IMPORT, json!({"to_calendar": "c"})),
            (
                IMPORT,
                json!({"to_calendar": long, "mail": mail, "part": 2}),
            ),
            (IMPORT, json!({"to_calendar": "c", "mail": mail})),
            (
                IMPORT,
                json!({"to_calendar": "c", "mail": mail, "part": "2"}),
            ),
            (
                IMPORT,
                json!({"to_calendar": "c", "mail": mail, "part": 2, "download": "d"}),
            ),
            (EXPORT, json!({})),
            (EXPORT, json!({"calendar": 1})),
            (HOLIDAYS, json!({})),
            (HOLIDAYS, json!({"country": "DEU"})),
            (HOLIDAYS, json!({"country": "1!"})),
        ] {
            assert!(plan(tool, &args).is_err(), "{tool} {args}");
        }
    }

    #[test]
    fn good_calls_are_planned() {
        let mail = json!({"account": "a", "folder": "INBOX", "uid": 1});
        assert!(matches!(
            plan(
                IMPORT,
                &json!({"to_calendar": "c", "mail": mail, "part": 2})
            ),
            Ok(Plan::Import {
                from: Origin::Mail { part: 2, .. },
                ..
            })
        ));
        assert_eq!(
            plan(HOLIDAYS, &json!({"country": "de"})),
            Ok(Plan::Holidays {
                country: "DE".to_owned(),
                year: this_year()
            })
        );
    }

    #[test]
    fn holidays_are_a_look_and_take_a_bounded_year() {
        let spec = tool_specs()
            .into_iter()
            .find(|spec| spec.def.name == HOLIDAYS)
            .expect("spec");
        assert_eq!(spec.risk, Risk::Read);
        assert!(ROWS
            .iter()
            .any(|row| row.inner == HOLIDAYS && row.group == "calendar_find"));
        let now = this_year();
        for year in [now - 1, now + 1, now + 5] {
            assert_eq!(
                plan(HOLIDAYS, &json!({"country": "de", "year": year})),
                Ok(Plan::Holidays {
                    country: "DE".to_owned(),
                    year
                })
            );
        }
        for year in [json!(now - 2), json!(now + 6), json!("2027"), json!(null)] {
            assert_eq!(
                plan(HOLIDAYS, &json!({"country": "de", "year": year})),
                Err(ToolRefusal::Argument("year"))
            );
        }
    }

    #[test]
    fn the_import_card_counts_events_and_shows_five_titles() {
        let mut text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n".to_owned();
        for n in 0..7 {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{n}@x\r\nDTSTART:20260113T100000Z\r\nSUMMARY:E{n}\r\nEND:VEVENT\r\n"
            ));
        }
        text.push_str("END:VCALENDAR\r\n");
        let events = ical::parse_calendar(&text).expect("parse");
        let card = import_card("Work", &events).expect("card");
        assert_eq!(card.items, 7);
        assert_eq!(card.rows.len(), 2 + SHOWN_TITLES);
        assert_eq!(import_card("Work", &[]), Err(ToolRefusal::Invalid));
    }
}
