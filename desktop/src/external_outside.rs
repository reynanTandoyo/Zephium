//! Fork (T-1538): launch arguments that name a mail link, a webcal link or an
//! `.ics` file. This module only classifies; nothing opens yet. A path counts
//! only when it is absolute and ends in `.ics`, so a relative name never makes
//! Zephium read a file the launch did not name.

/// What a launch argument asks Zephium to open.
// Expected dead until the next task calls `classify`; see that function.
#[cfg_attr(not(test), expect(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outside {
    /// A `mailto:` link, as given (trimmed).
    Mail(String),
    /// A `webcal:` or `webcals:` link with a host, as given (trimmed).
    Webcal(String),
    /// An absolute path to an `.ics` file.
    Ics(std::path::PathBuf),
}

/// Classifies one launch argument. Returns `None` for anything else, including
/// `http` and `https` links, which stay with `external_target`.
///
/// Not called yet, so it is expected dead in a non-test build. The expectations
/// on this function and on `Outside` end when the next task calls `classify`.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn classify(argument: &str) -> Option<Outside> {
    /// Longest argument taken, in bytes. Longer input is refused before parsing.
    const MAX_ARGUMENT_BYTES: usize = 8192;

    let argument = argument.trim();
    if argument.is_empty() || argument.len() > MAX_ARGUMENT_BYTES || argument.starts_with('-') {
        return None;
    }
    if zephium_mail::mailto::is_mailto(argument) {
        return Some(Outside::Mail(argument.to_owned()));
    }
    if let Ok(url) = tauri::Url::parse(argument) {
        if matches!(url.scheme(), "webcal" | "webcals")
            && url.host_str().is_some_and(|host| !host.is_empty())
        {
            return Some(Outside::Webcal(argument.to_owned()));
        }
    }
    let path = std::path::Path::new(argument);
    (path.is_absolute() && crate::calendar::files::is_ics(path))
        .then(|| Outside::Ics(path.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_mail_link_is_mail_in_any_case() {
        assert_eq!(
            classify("mailto:a@example.com"),
            Some(Outside::Mail("mailto:a@example.com".to_owned()))
        );
        assert_eq!(
            classify("MailTo:a@example.com"),
            Some(Outside::Mail("MailTo:a@example.com".to_owned()))
        );
        assert_eq!(
            classify("  mailto:a@example.com  "),
            Some(Outside::Mail("mailto:a@example.com".to_owned()))
        );
    }

    #[test]
    fn a_webcal_link_with_a_host_is_webcal() {
        assert_eq!(
            classify("webcal://example.com/work.ics"),
            Some(Outside::Webcal("webcal://example.com/work.ics".to_owned()))
        );
        assert_eq!(
            classify("webcals://example.com/work"),
            Some(Outside::Webcal("webcals://example.com/work".to_owned()))
        );
        assert_eq!(
            classify("WEBCAL://example.com/work"),
            Some(Outside::Webcal("WEBCAL://example.com/work".to_owned()))
        );
        assert_eq!(classify("webcal:work"), None);
    }

    #[test]
    fn an_absolute_ics_path_is_ics_in_any_case() {
        assert_eq!(
            classify(r"C:\x\a.ics"),
            Some(Outside::Ics(PathBuf::from(r"C:\x\a.ics")))
        );
        assert_eq!(
            classify(r"C:\x\A.ICS"),
            Some(Outside::Ics(PathBuf::from(r"C:\x\A.ICS")))
        );
    }

    #[test]
    fn everything_else_is_none() {
        for argument in [
            "",
            "   ",
            "a.ics",
            "a.ics.exe",
            "https://example.com/a.ics",
            "http://example.com/",
            "--qa-control",
            "webcal:work",
        ] {
            assert_eq!(classify(argument), None, "{argument}");
        }
        let long_path = format!(r"C:\{}.ics", "a".repeat(9000));
        assert_eq!(classify(&long_path), None);
        assert_eq!(classify(&"x".repeat(9000)), None);
    }
}
