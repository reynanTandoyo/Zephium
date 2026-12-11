//! Hands an application link the person allowed to the app Windows has
//! registered for its scheme.
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{
    AssocQueryStringW, ShellExecuteW, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_IS_PROTOCOL, ASSOCSTR,
    ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The registered app's display name. None when nothing handles the scheme,
/// including when Windows would only offer its own "Pick an app" chooser.
pub(crate) fn external_app_name(url: &str) -> Option<String> {
    let link = zephium_core::navigation::external_app_link(url)?;
    let scheme = wide(link.scheme());
    let name = association(&scheme, ASSOCSTR_FRIENDLYAPPNAME)?;
    // Fork (T-768): a scheme no app claimed is "handled" by OpenWith.exe,
    // whose name ("Pick an app", translated) is no app to name on a card.
    let executable = association(&scheme, ASSOCSTR_EXECUTABLE);
    names_an_app(&name, executable.as_deref()).then_some(name)
}

/// One association string for a scheme, or None when Windows has none.
fn association(scheme: &[u16], what: ASSOCSTR) -> Option<String> {
    let mut value = [0u16; 260];
    let mut len = value.len() as u32;
    // SAFETY: both buffers outlive the call and `len` is the output capacity.
    unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL | ASSOCF_INIT_IGNOREUNKNOWN,
            what,
            PCWSTR(scheme.as_ptr()),
            PCWSTR::null(),
            Some(windows::core::PWSTR(value.as_mut_ptr())),
            &mut len,
        )
    }
    .ok()
    .ok()?;
    let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
    let value = String::from_utf16_lossy(&value[..end]);
    (!value.trim().is_empty()).then_some(value)
}

/// The English names Windows gives its own app chooser, for a system where
/// the handler's executable cannot be read.
const CHOOSER_NAMES: &[&str] = &["Pick an app", "Choose an app", "Select an app"];

/// Whether an association names a real app rather than Windows' chooser for
/// a scheme no app has claimed.
fn names_an_app(name: &str, executable: Option<&str>) -> bool {
    let name = name.trim();
    !name.is_empty()
        && !executable.is_some_and(is_app_chooser)
        && !CHOOSER_NAMES
            .iter()
            .any(|chooser| name.eq_ignore_ascii_case(chooser))
}

/// OpenWith.exe, by file name in any folder or letter case.
fn is_app_chooser(executable: &str) -> bool {
    executable
        .trim()
        .trim_matches('"')
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case("OpenWith.exe"))
}

pub(crate) fn open_external_app(url: &str) -> bool {
    if zephium_core::navigation::external_app_link(url).is_none() {
        return false;
    }
    let target = wide(url);
    // SAFETY: a validated link as the file argument of a plain "open" verb;
    // ShellExecute reports success as any value above 32.
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    result.0 as isize > 32
}

#[cfg(test)]
mod tests {
    use super::names_an_app;

    #[test]
    fn a_registered_app_is_named() {
        assert!(names_an_app(
            "Outlook",
            Some(r"C:\Program Files\Microsoft Office\root\Office16\OUTLOOK.EXE")
        ));
        assert!(names_an_app("Zoom Meetings", None));
    }

    #[test]
    fn windows_own_chooser_is_no_app() {
        // The executable decides in any display language.
        assert!(!names_an_app(
            "App auswählen",
            Some(r"C:\WINDOWS\system32\OpenWith.exe")
        ));
        assert!(!names_an_app(
            "Pick an app",
            Some(r#""C:\Windows\System32\openwith.exe""#)
        ));
        // Without a readable executable, the English names still count.
        assert!(!names_an_app("Pick an app", None));
        assert!(!names_an_app("  pick an APP ", None));
        assert!(!names_an_app("Choose an app", None));
    }

    #[test]
    fn a_blank_name_is_no_app() {
        assert!(!names_an_app("", None));
        assert!(!names_an_app("   ", Some(r"C:\Apps\mail.exe")));
    }

    #[test]
    fn only_the_chooser_file_itself_counts() {
        assert!(names_an_app(
            "Open With Pro",
            Some(r"C:\Tools\NotOpenWith.exe")
        ));
        assert!(names_an_app("Mailer", Some(r"C:\OpenWith.exe\mailer.exe")));
    }
}
