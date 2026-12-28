//! Asks Windows itself which program is the effective default for each web
//! scheme, so Settings' answer is what Zephium reports rather than a copy of
//! the choice that could differ from it.

use windows::core::HSTRING;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::UI::Shell::{
    ApplicationAssociationRegistration, IApplicationAssociationRegistration, AL_EFFECTIVE,
    AT_FILEEXTENSION, AT_URLPROTOCOL,
};

/// The effective default ProgID for each name: a URL scheme such as `https`,
/// or a file extension starting with a dot. Each entry is `None` where Windows
/// gives no answer.
pub(super) fn current_defaults(names: &[&str]) -> Vec<Option<String>> {
    // SAFETY: initializes COM on this thread; CoUninitialize runs below only
    // when this call succeeded.
    let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let answers = {
        let api: windows::core::Result<IApplicationAssociationRegistration> =
            // SAFETY: the class id is a shell constant and the call returns an
            // owned interface, released when `api` drops at the end of this block.
            unsafe {
                CoCreateInstance(
                    &ApplicationAssociationRegistration,
                    None,
                    CLSCTX_INPROC_SERVER,
                )
            };
        names
            .iter()
            .map(|name| query_one(api.as_ref().ok(), name))
            .collect()
    };
    if joined {
        // SAFETY: pairs the successful CoInitializeEx above; every COM interface
        // taken on this thread was released before this point.
        unsafe { CoUninitialize() };
    }
    answers
}

/// One query against the registration; any failure, including a missing
/// registration object, gives `None`.
fn query_one(api: Option<&IApplicationAssociationRegistration>, name: &str) -> Option<String> {
    let api = api?;
    let kind = if name.starts_with('.') {
        AT_FILEEXTENSION
    } else {
        AT_URLPROTOCOL
    };
    let query = HSTRING::from(name);
    // SAFETY: `query` and `api` outlive the call; the returned string is
    // allocated by COM and freed below.
    let answer = unsafe { api.QueryCurrentDefault(&query, kind, AL_EFFECTIVE) }.ok()?;
    // SAFETY: `answer` is a valid, NUL-terminated string returned by the call
    // above and is read before it is freed.
    let text = unsafe { answer.to_string() }.ok();
    // SAFETY: frees the string COM allocated for `answer`; freed exactly once.
    unsafe { CoTaskMemFree(Some(answer.0.cast())) };
    text
}

/// Whether every answer names Zephium's own ProgID. An empty list or a missing
/// answer is never "ours".
pub(super) fn all_ours(answers: &[Option<String>], ours: &str) -> bool {
    !answers.is_empty() && answers.iter().all(|answer| answer.as_deref() == Some(ours))
}

#[cfg(test)]
mod tests {
    use super::all_ours;

    fn answers(values: &[Option<&str>]) -> Vec<Option<String>> {
        values
            .iter()
            .copied()
            .map(|value| value.map(str::to_owned))
            .collect()
    }

    #[test]
    fn both_schemes_ours_is_default() {
        assert!(all_ours(
            &answers(&[Some("ZephiumURL"), Some("ZephiumURL")]),
            "ZephiumURL"
        ));
    }

    #[test]
    fn one_scheme_ours_and_one_other_is_not_default() {
        assert!(!all_ours(
            &answers(&[Some("ZephiumURL"), Some("ChromeHTML")]),
            "ZephiumURL"
        ));
    }

    #[test]
    fn no_scheme_ours_is_not_default() {
        assert!(!all_ours(
            &answers(&[Some("ChromeHTML"), Some("MSEdgeHTM")]),
            "ZephiumURL"
        ));
    }

    #[test]
    fn a_missing_answer_is_not_default() {
        assert!(!all_ours(
            &answers(&[Some("ZephiumURL"), None]),
            "ZephiumURL"
        ));
    }

    #[test]
    fn an_empty_list_is_not_default() {
        assert!(!all_ours(&[], "ZephiumURL"));
    }
}
