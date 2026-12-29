//! Mail and calendar handlers for the same identity as the browser. Windows
//! offers an app as the default for `mailto:`, `webcal:`, `webcals:` links and
//! `.ics` files only when the app has registered a handler for them, so these
//! keys sit beside the browser's own in the current user's registry hive.

use super::write_string;

/// The three handler ProgIDs derived from the browser's ProgID: mail links,
/// calendar links and calendar files. A browser ProgID ends in "URL", which is
/// replaced by the suffix, so the names keep the same length.
fn ids(prog_id: &str) -> (String, String, String) {
    let stem = prog_id.strip_suffix("URL").unwrap_or(prog_id);
    (
        format!("{stem}MTO"),
        format!("{stem}CAL"),
        format!("{stem}ICS"),
    )
}

/// Whether Windows' effective default for `mailto:` links is Zephium's mail
/// handler.
pub(crate) fn mail_is_default() -> bool {
    let (mail, _, _) = ids(&super::registration().prog_id);
    super::query::all_ours(&super::query::current_defaults(&["mailto"]), &mail)
}

/// Whether Windows' effective defaults for `.ics` files and for `webcal:` and
/// `webcals:` links are Zephium's calendar handlers.
pub(crate) fn calendar_is_default() -> bool {
    let (_, calendar, ics) = ids(&super::registration().prog_id);
    calendar_ours(
        &super::query::current_defaults(&[".ics", "webcal", "webcals"]),
        &calendar,
        &ics,
    )
}

/// The calendar comparison on its own. The answers come in the order `.ics`,
/// `webcal`, `webcals`: the first must be the file handler and the other two
/// the calendar link handler. Any other number of answers, or any missing
/// answer, is not ours.
fn calendar_ours(answers: &[Option<String>], calendar: &str, ics: &str) -> bool {
    match answers {
        [file, webcal, webcals] => {
            file.as_deref() == Some(ics)
                && webcal.as_deref() == Some(calendar)
                && webcals.as_deref() == Some(calendar)
        }
        _ => false,
    }
}

/// Writes the handler classes and the associations that point at them, under
/// the browser's capabilities key. Returns true only when every write succeeded.
pub(super) fn register(client: &str, prog_id: &str, capabilities: &str, exe: &str) -> bool {
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let (mail, calendar, ics) = ids(prog_id);
    let handlers = [
        (&mail, format!("{client} Mail Link"), true),
        (&calendar, format!("{client} Calendar Link"), true),
        (&ics, format!("{client} Calendar File"), false),
    ];
    let mut entries: Vec<(String, &str, String)> = Vec::new();
    for (id, name, url_protocol) in handlers {
        let class = format!(r"Software\Classes\{id}");
        entries.push((class.clone(), "", name));
        if url_protocol {
            entries.push((class.clone(), "URL Protocol", String::new()));
        }
        entries.push((format!(r"{class}\DefaultIcon"), "", icon.clone()));
        entries.push((format!(r"{class}\shell\open\command"), "", open.clone()));
    }
    entries.extend([
        (
            format!(r"{capabilities}\URLAssociations"),
            "mailto",
            mail.clone(),
        ),
        (
            format!(r"{capabilities}\URLAssociations"),
            "webcal",
            calendar.clone(),
        ),
        (
            format!(r"{capabilities}\URLAssociations"),
            "webcals",
            calendar.clone(),
        ),
        (
            format!(r"{capabilities}\FileAssociations"),
            ".ics",
            ics.clone(),
        ),
        (
            r"Software\Classes\.ics\OpenWithProgids".to_owned(),
            ics.as_str(),
            String::new(),
        ),
    ]);
    entries
        .iter()
        .all(|(key, name, value)| write_string(key, name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_the_browser_prog_id() {
        assert_eq!(
            ids("ZephiumURL"),
            (
                "ZephiumMTO".to_owned(),
                "ZephiumCAL".to_owned(),
                "ZephiumICS".to_owned()
            )
        );
    }

    fn answers(values: &[Option<&str>]) -> Vec<Option<String>> {
        values
            .iter()
            .copied()
            .map(|value| value.map(str::to_owned))
            .collect()
    }

    #[test]
    fn calendar_is_default_when_every_answer_is_ours() {
        let (_, calendar, ics) = ids("ZephiumURL");
        assert!(calendar_ours(
            &answers(&[Some("ZephiumICS"), Some("ZephiumCAL"), Some("ZephiumCAL")]),
            &calendar,
            &ics
        ));
    }

    #[test]
    fn calendar_is_not_default_when_one_answer_is_missing_or_too_few() {
        let (_, calendar, ics) = ids("ZephiumURL");
        assert!(!calendar_ours(
            &answers(&[Some("ZephiumICS"), None, Some("ZephiumCAL")]),
            &calendar,
            &ics
        ));
        assert!(!calendar_ours(
            &answers(&[Some("ZephiumICS"), Some("ZephiumCAL")]),
            &calendar,
            &ics
        ));
        assert!(!calendar_ours(&[], &calendar, &ics));
    }

    #[test]
    fn calendar_is_not_default_when_webcal_belongs_to_another_app() {
        let (_, calendar, ics) = ids("ZephiumURL");
        assert!(!calendar_ours(
            &answers(&[Some("ZephiumICS"), Some("ChromeHTML"), Some("ZephiumCAL")]),
            &calendar,
            &ics
        ));
    }

    #[test]
    fn ids_of_a_full_length_prog_id_stay_within_the_limit() {
        let prog_id = format!("{}URL", "Z".repeat(36));
        assert_eq!(prog_id.len(), 39);
        let (mail, calendar, ics) = ids(&prog_id);
        for id in [mail, calendar, ics] {
            assert!(id.len() <= 39, "{id}");
        }
    }
}
