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

    #[test]
    fn ids_of_a_full_length_prog_id_stay_within_the_limit() {
        let prog_id = format!("{}URL", "Z".repeat(37));
        assert_eq!(prog_id.len(), 39);
        let (mail, calendar, ics) = ids(&prog_id);
        for id in [mail, calendar, ics] {
            assert!(id.len() <= 39, "{id}");
        }
    }
}
