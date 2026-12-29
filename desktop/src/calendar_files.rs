//! Fork (T-728): importing and exporting `.ics` files. A child module of
//! `calendar`, so it uses the same gate, service and change notice. Paths
//! come only from the system file dialog or from the latest native drop; the
//! frame never reads or names a file on its own.

use super::*;
use crate::external_links::outside::OutsideEventV1;
use std::sync::{Mutex, PoisonError};
use zephium_calendar::api::CalendarImportV1;
use zephium_calendar::service::MAX_IMPORT_BYTES;

/// Longest file name offered in the save dialog.
const MAX_FILE_NAME_CHARS: usize = 80;
/// Events of an outside file shown before the yes, and the length of a title.
const MAX_PREVIEW_EVENTS: usize = 10;
const MAX_PREVIEW_TITLE_CHARS: usize = 200;

/// Fork (T-1541): the text of the latest outside `.ics` file, kept until the
/// person says yes. Nothing is written before that.
static HELD: Mutex<Option<String>> = Mutex::new(None);

/// The number of events in `text` and the first few as title and date;
/// `None` when the text cannot be read or holds no event.
pub(crate) fn preview(text: &str) -> Option<(u32, Vec<(String, String)>)> {
    let events = zephium_calendar::ical::parse_calendar(text).ok()?;
    if events.is_empty() {
        return None;
    }
    let total = u32::try_from(events.len()).unwrap_or(u32::MAX);
    let first = events
        .iter()
        .take(MAX_PREVIEW_EVENTS)
        .map(|event| {
            (
                event
                    .summary
                    .chars()
                    .take(MAX_PREVIEW_TITLE_CHARS)
                    .collect(),
                event.start.local.date().to_string(),
            )
        })
        .collect();
    Some((total, first))
}

/// Reads an outside `.ics` file and keeps its text for
/// [`calendar_import_outside`], replacing an older one. Gives the file name,
/// the event count and the first events.
pub(crate) async fn incoming(
    path: std::path::PathBuf,
) -> Option<(String, u32, Vec<OutsideEventV1>)> {
    let name: String = path
        .file_name()?
        .to_string_lossy()
        .chars()
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    let (text, total, events) = tokio::task::spawn_blocking(move || {
        let text = read_ics(&path).ok()?;
        let (total, events) = preview(&text)?;
        Some((text, total, events))
    })
    .await
    .ok()??;
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
    let events = events
        .into_iter()
        .map(|(title, date)| OutsideEventV1 { title, date })
        .collect();
    Some((name, total, events))
}

/// A file name for an export: the calendar's name without characters a file
/// system refuses, `calendar` when nothing is left.
pub(crate) fn export_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed: String = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('.')
        .chars()
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    let base = if trimmed.trim().is_empty() {
        "calendar".to_owned()
    } else {
        trimmed.trim().to_owned()
    };
    format!("{base}.ics")
}

/// Reads an `.ics` file, refusing anything larger than an import takes or
/// not text.
pub(crate) fn read_ics(path: &std::path::Path) -> Result<String, CalendarError> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path).map_err(|_| CalendarError::NotFound)?;
    if !meta.is_file() || meta.len() > MAX_IMPORT_BYTES as u64 {
        return Err(CalendarError::InvalidInput);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| CalendarError::NotFound)?
        .take(MAX_IMPORT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CalendarError::InvalidInput)?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(CalendarError::InvalidInput);
    }
    let text = String::from_utf8(bytes).map_err(|_| CalendarError::InvalidInput)?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

/// Fork (T-1539): Calendar is switched on in Settings.
pub(crate) fn calendar_on() -> bool {
    enabled()
}

pub(crate) fn is_ics(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ics"))
}

async fn import_path(
    app: &tauri::AppHandle,
    service: Arc<CalendarService>,
    calendar: &str,
    path: std::path::PathBuf,
) -> Result<CalendarImportV1, CalendarError> {
    let text = tokio::task::spawn_blocking(move || read_ics(&path))
        .await
        .map_err(|_| CalendarError::Server)??;
    import_text(app, &service, calendar, &text).await
}

/// Writes the events of a checked `.ics` text into a writable calendar.
pub(crate) async fn import_text(
    app: &tauri::AppHandle,
    service: &CalendarService,
    calendar: &str,
    text: &str,
) -> Result<CalendarImportV1, CalendarError> {
    let outcome = service.import_events(calendar, text).await;
    if outcome.as_ref().is_ok_and(|outcome| outcome.added > 0) {
        changed(app);
    }
    outcome
}

/// Writes `text` as a new file named `name` in `folder`, never over an
/// existing one, and returns the name used.
#[cfg(feature = "work-product")]
pub(crate) fn write_new_file(
    folder: &std::path::Path,
    name: &str,
    text: &str,
) -> Result<String, CalendarError> {
    use std::io::Write as _;
    for index in 0..100 {
        let candidate = zephium_core::downloads::collision_filename(name, index);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(&candidate))
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes())
                    .map_err(|_| CalendarError::Server)?;
                return Ok(candidate);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(CalendarError::Server),
        }
    }
    Err(CalendarError::Server)
}

/// Saves every event of a calendar as an `.ics` file where the person
/// chooses. `false` when they cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_export_ics(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    name: String,
) -> Result<bool, CalendarError> {
    use tauri_plugin_dialog::DialogExt;
    let svc = service(&app, &caller, "calendar_export_ics")?;
    let outcome = async {
        let text = svc.export_calendar(&calendar)?;
        let file = export_name(&name);
        let dialog = app.clone();
        let picked = tokio::task::spawn_blocking(move || {
            dialog
                .dialog()
                .file()
                .add_filter("iCalendar", &["ics"])
                .set_file_name(&file)
                .blocking_save_file()
        })
        .await
        .map_err(|_| CalendarError::Server)?;
        let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
            return Ok(false);
        };
        tokio::task::spawn_blocking(move || std::fs::write(path, text))
            .await
            .map_err(|_| CalendarError::Server)?
            .map_err(|_| CalendarError::Server)?;
        Ok(true)
    }
    .await;
    write_diagnostic(format_args!(
        "calendar: command=export_ics ok={}",
        outcome.is_ok()
    ));
    outcome
}

/// Imports an `.ics` file the person picks into a writable calendar. `None`
/// when they cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_import_ics(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
) -> Result<Option<CalendarImportV1>, CalendarError> {
    use tauri_plugin_dialog::DialogExt;
    let svc = service(&app, &caller, "calendar_import_ics")?;
    let dialog = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        dialog
            .dialog()
            .file()
            .add_filter("iCalendar", &["ics"])
            .blocking_pick_file()
    })
    .await
    .map_err(|_| CalendarError::Server)?;
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        return Ok(None);
    };
    let outcome = import_path(&app, svc, &calendar, path).await;
    write_diagnostic(format_args!(
        "calendar: command=import_ics ok={}",
        outcome.is_ok()
    ));
    outcome.map(Some)
}

/// Imports an `.ics` file dropped on the window into a writable calendar.
/// Only a path of the latest native drop, at most a minute old, is read.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_import_dropped(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    path: String,
) -> Result<CalendarImportV1, CalendarError> {
    let svc = service(&app, &caller, "calendar_import_dropped")?;
    let path = std::path::PathBuf::from(path);
    if !is_ics(&path) || !crate::mail::dropped_recently(&path, std::time::Instant::now()) {
        return Err(CalendarError::InvalidInput);
    }
    let outcome = import_path(&app, svc, &calendar, path).await;
    write_diagnostic(format_args!(
        "calendar: command=import_dropped ok={}",
        outcome.is_ok()
    ));
    outcome
}

/// Imports the outside `.ics` file the person was shown into a writable
/// calendar. The text is kept when the import fails.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_import_outside(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
) -> Result<CalendarImportV1, CalendarError> {
    let svc = service(&app, &caller, "calendar_import_outside")?;
    let text = HELD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or(CalendarError::NotFound)?;
    let outcome = import_text(&app, &svc, &calendar, &text).await;
    if outcome.is_ok() {
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        // A newer file may have arrived while this one was imported.
        if held.as_deref() == Some(text.as_str()) {
            *held = None;
        }
    }
    write_diagnostic(format_args!(
        "calendar: command=import_outside ok={}",
        outcome.is_ok()
    ));
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_is_named_after_its_calendar_in_a_safe_way() {
        assert_eq!(export_name("Work"), "Work.ics");
        assert_eq!(export_name("Team: Q1/Q2 <plan>"), "Team Q1 Q2 plan.ics");
        assert_eq!(export_name("  ..  "), "calendar.ics");
        assert_eq!(export_name("\u{0}\u{7}"), "calendar.ics");
        assert!(export_name(&"x".repeat(300)).chars().count() <= MAX_FILE_NAME_CHARS + 4);
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn an_export_never_overwrites_a_file() {
        let dir = tempfile::tempdir().expect("dir");
        let first = write_new_file(dir.path(), "Work.ics", "a").expect("first");
        let second = write_new_file(dir.path(), "Work.ics", "b").expect("second");
        assert_eq!(first, "Work.ics");
        assert_ne!(first, second);
        assert_eq!(
            std::fs::read_to_string(dir.path().join(first)).expect("read"),
            "a"
        );
    }

    fn document(events: usize) -> String {
        let mut text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n".to_owned();
        for index in 1..=events {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{index}@example.com\r\nSUMMARY:Event {index}\r\n\
                 DTSTART:20261231T100000Z\r\nEND:VEVENT\r\n"
            ));
        }
        text.push_str("END:VCALENDAR\r\n");
        text
    }

    #[test]
    fn a_preview_counts_events_and_lists_their_titles() {
        let (total, events) = preview(&document(2)).expect("preview");
        assert_eq!(total, 2);
        assert_eq!(
            events,
            [
                ("Event 1".to_owned(), "2026-12-31".to_owned()),
                ("Event 2".to_owned(), "2026-12-31".to_owned()),
            ]
        );
    }

    #[test]
    fn a_preview_of_no_events_or_garbage_is_none() {
        assert_eq!(preview(&document(0)), None);
        assert_eq!(preview("not a calendar"), None);
    }

    #[test]
    fn a_preview_lists_only_the_first_ten_events() {
        let (total, events) = preview(&document(12)).expect("preview");
        assert_eq!(total, 12);
        assert_eq!(events.len(), 10);
    }

    #[test]
    fn only_ics_files_are_taken() {
        assert!(is_ics(std::path::Path::new("C:/a/b.ics")));
        assert!(is_ics(std::path::Path::new("C:/a/B.ICS")));
        assert!(!is_ics(std::path::Path::new("C:/a/b.ics.exe")));
        assert!(!is_ics(std::path::Path::new("C:/a/b")));
    }

    #[test]
    fn a_large_or_binary_file_is_refused() {
        let dir = tempfile::tempdir().expect("dir");
        let ok = dir.path().join("ok.ics");
        std::fs::write(&ok, "\u{feff}BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n").expect("write");
        assert!(read_ics(&ok).expect("read").starts_with("BEGIN:VCALENDAR"));
        let binary = dir.path().join("bin.ics");
        std::fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).expect("write");
        assert_eq!(read_ics(&binary), Err(CalendarError::InvalidInput));
        let big = dir.path().join("big.ics");
        std::fs::write(&big, vec![b'a'; MAX_IMPORT_BYTES + 1]).expect("write");
        assert_eq!(read_ics(&big), Err(CalendarError::InvalidInput));
        assert_eq!(
            read_ics(&dir.path().join("missing.ics")),
            Err(CalendarError::NotFound)
        );
    }
}
