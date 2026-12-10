//! A focus phase that ends while another app is in front says so through the
//! system's notifications; in front, chrome's own notice is enough.

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::atomic::{AtomicBool, Ordering};

    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSBundle, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
        UNNotificationSound, UNUserNotificationCenter,
    };

    static ASKED: AtomicBool = AtomicBool::new(false);

    /// The notification center exists only for a bundled app; an unbundled
    /// development binary raises on first touch instead of returning nothing.
    fn bundled() -> bool {
        let bundle = NSBundle::mainBundle();
        bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
    }

    /// Asked once, when the first session starts, so the prompt arrives with
    /// the action it is for rather than at launch.
    pub fn ask() {
        if !bundled() || ASKED.swap(true, Ordering::AcqRel) {
            return;
        }
        let done = RcBlock::new(|_granted: Bool, _error: *mut NSError| {});
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &done,
            );
    }

    /// One identifier per subject, so a newer alert replaces the last
    /// instead of stacking a column of stale ones.
    pub fn post(identifier: &str, title: &str, body: &str) {
        if !bundled() {
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(identifier),
            &content,
            None,
        );
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    }
}

pub(crate) type OnClick = std::sync::Arc<dyn Fn(&tauri::AppHandle) + Send + Sync>;

/// Fork (T-607): one button on a toast, besides a click on its body. The
/// label is plain text in the interface language; the click runs `on_click`
/// and never carries a page or event address in the toast itself.
#[derive(Clone)]
pub(crate) struct ToastAction {
    pub(crate) label: String,
    pub(crate) on_click: OnClick,
    /// A quiet button does its work without bringing Zephium forward
    /// (T-710: Mark all read).
    pub(crate) quiet: bool,
}

/// What the toast's button reports as its argument; a click on the body
/// reports none.
#[cfg(any(test, target_os = "windows"))]
const ACTION_ARGUMENT: &str = "action";

/// Longest button label kept.
const ACTION_LABEL_MAX: usize = 40;

/// Which handler a toast activation runs: the button's for its own argument,
/// the body's for anything else. A button that was never added runs nothing,
/// so a stray argument cannot fall through to the body.
#[cfg(any(test, target_os = "windows"))]
fn pick_click<'a>(
    arguments: &str,
    body: Option<&'a OnClick>,
    action: Option<&'a OnClick>,
) -> Option<&'a OnClick> {
    if arguments == ACTION_ARGUMENT {
        action
    } else {
        body
    }
}

/// Keeps the notification click runtime alive on Windows.
pub(crate) fn install(app: &tauri::AppHandle) {
    #[cfg(target_os = "windows")]
    windows::install(app);
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

/// The session started: the moment to ask for permission to notify.
pub fn session_started() {
    ask_to_notify();
}

/// Asks once for permission to notify, when the first alert is near.
pub(crate) fn ask_to_notify() {
    #[cfg(target_os = "macos")]
    macos::ask();
}

/// Posts a system notification; a later one with the same identifier replaces it.
pub(crate) fn notify(identifier: &str, title: &str, body: &str, on_click: Option<OnClick>) {
    notify_with_action(identifier, title, body, on_click, None);
}

/// [`notify`] with an optional button. Windows shows it; macOS ignores clicks
/// and so the button too.
pub(crate) fn notify_with_action(
    identifier: &str,
    title: &str,
    body: &str,
    on_click: Option<OnClick>,
    action: Option<ToastAction>,
) {
    #[cfg(target_os = "macos")]
    {
        let _ = (on_click, action);
        macos::post(identifier, title, body);
    }
    #[cfg(target_os = "windows")]
    windows::post(identifier, title, body, on_click, action);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = (identifier, title, body, on_click, action);
}

#[cfg(target_os = "windows")]
fn activate(app: &tauri::AppHandle, click: Option<OnClick>, forward: bool) {
    if crate::shutdown_started(app) {
        return;
    }
    if forward {
        crate::external_links::bring_forward(app);
    }
    if let Some(click) = click {
        click(app);
    }
}

/// Takes Zephium's taskbar and notification identity; called once at launch.
pub(crate) fn claim_identity(identifier: &str) {
    #[cfg(target_os = "windows")]
    windows::claim(identifier);
    #[cfg(not(target_os = "windows"))]
    let _ = identifier;
}

#[cfg(target_os = "windows")]
mod windows {
    use std::sync::{Mutex, OnceLock};

    use windows::core::{IInspectable, Interface, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::System::Com::{
        CoIncrementMTAUsage, CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_AppsFolder, IShellItem, SHCreateItemInKnownFolder,
        SetCurrentProcessExplicitAppUserModelID, KF_FLAG_DEFAULT,
    };
    use windows::UI::Notifications::{
        ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
    };

    static APP_ID: OnceLock<HSTRING> = OnceLock::new();
    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    static SHOWN: Mutex<super::Retained<ToastNotification>> = Mutex::new(super::Retained::new());

    pub fn install(app: &tauri::AppHandle) {
        if APP.set(app.clone()).is_ok() {
            // SAFETY: keeps the process MTA alive so toasts kept for their
            // click handler stay valid after the toast thread uninitializes COM.
            let _ = unsafe { CoIncrementMTAUsage() };
        }
    }

    fn clicked(click: Option<super::OnClick>, forward: bool) {
        if let Some(app) = APP.get().cloned() {
            tauri::async_runtime::spawn(async move {
                super::activate(&app, click, forward);
            });
        }
    }

    /// Takes the identity the installer gives Zephium's shortcuts, so the
    /// taskbar groups with a pinned one and a toast is shown under its name.
    pub fn claim(identifier: &str) {
        let id = HSTRING::from(identifier);
        // SAFETY: a process-wide setting, made before any window exists.
        if unsafe { SetCurrentProcessExplicitAppUserModelID(&id) }.is_ok() {
            let _ = APP_ID.set(id);
        }
    }

    /// Windows shows a toast for any app ID, even one nothing installed
    /// carries. Only an ID an installed shortcut gives Start is used, so a
    /// development or performance build posts none.
    fn installed(app: &HSTRING) -> bool {
        // SAFETY: a lookup by name in the Apps folder on this thread's own
        // apartment; the item is released when dropped.
        unsafe {
            SHCreateItemInKnownFolder::<_, IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, app)
        }
        .is_ok()
    }

    /// The argument string a toast activation carries: the button's, or empty
    /// for a click on the body.
    fn launch_arguments(args: Option<&IInspectable>) -> String {
        args.and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
            .and_then(|args| args.Arguments().ok())
            .map(|arguments| arguments.to_string())
            .unwrap_or_default()
    }

    pub fn post(
        identifier: &str,
        title: &str,
        body: &str,
        on_click: Option<super::OnClick>,
        action: Option<super::ToastAction>,
    ) {
        let Some(app) = APP_ID.get() else {
            return;
        };
        let (tag, xml) = (
            super::toast_tag(identifier),
            super::toast_xml_with_action(
                title,
                body,
                action.as_ref().map(|action| action.label.as_str()),
            ),
        );
        let show = move || -> windows::core::Result<()> {
            if !installed(app) {
                return Ok(());
            }
            let document = XmlDocument::new()?;
            document.LoadXml(&HSTRING::from(xml))?;
            let toast = ToastNotification::CreateToastNotification(&document)?;
            toast.SetTag(&HSTRING::from(&tag))?;
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, args| {
                    let arguments = launch_arguments(args.as_ref());
                    let click = super::pick_click(
                        &arguments,
                        on_click.as_ref(),
                        action.as_ref().map(|action| &action.on_click),
                    );
                    let quiet = arguments == super::ACTION_ARGUMENT
                        && action.as_ref().is_some_and(|action| action.quiet);
                    clicked(click.cloned(), !quiet);
                    Ok(())
                },
            ))?;
            if let Ok(mut kept) = SHOWN.lock() {
                kept.keep(tag, toast.clone());
            }
            ToastNotificationManager::CreateToastNotifierWithId(app)?.Show(&toast)
        };
        // The Apps folder lookup needs COM, which the caller's thread may not
        // have; a short-lived thread owns its own apartment.
        let spawned = std::thread::Builder::new()
            .name("toast".into())
            .spawn(move || {
                // SAFETY: balanced below on this same thread.
                let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                if let Err(error) = show() {
                    eprintln!("notifications: the toast was not shown: {error}");
                }
                if joined {
                    // SAFETY: pairs the successful CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
            });
        if spawned.is_err() {
            eprintln!("notifications: the toast was not shown");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_an_app_id_start_knows_may_post() {
            // SAFETY: balanced below on this test's thread.
            let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            assert!(installed(&HSTRING::from("Microsoft.Windows.Explorer")));
            assert!(!installed(&HSTRING::from("app.zephium.never-installed")));
            if joined {
                // SAFETY: pairs the CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
        }
    }
}

/// Text only, escaped, with no image or link a toast could fetch.
#[cfg(test)]
fn toast_xml(title: &str, body: &str) -> String {
    toast_xml_with_action(title, body, None)
}

/// [`toast_xml`] with, when `action` names a label, one foreground button that
/// reports [`ACTION_ARGUMENT`]. The label is escaped text; nothing else a toast
/// could fetch or launch is added.
#[cfg(any(test, target_os = "windows"))]
fn toast_xml_with_action(title: &str, body: &str, action: Option<&str>) -> String {
    let actions = action.map_or_else(String::new, |label| {
        format!(
            "<actions><action content=\"{}\" arguments=\"{ACTION_ARGUMENT}\" activationType=\"foreground\"/></actions>",
            xml_text(label)
        )
    });
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{actions}</toast>",
        xml_text(title),
        xml_text(body)
    )
}

#[cfg(any(test, target_os = "windows"))]
fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            // A character XML cannot carry would fail the whole toast.
            c if c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A toast tag holds at most 64 characters; one subject keeps one tag, so
/// its newer toast replaces the last.
#[cfg(any(test, target_os = "windows"))]
fn toast_tag(identifier: &str) -> String {
    let hash = identifier
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

#[cfg(any(test, target_os = "windows"))]
const RETAINED_TOASTS: usize = 32;

#[cfg(any(test, target_os = "windows"))]
struct Retained<T> {
    items: std::collections::VecDeque<(String, T)>,
}

#[cfg(any(test, target_os = "windows"))]
impl<T> Retained<T> {
    const fn new() -> Self {
        Self {
            items: std::collections::VecDeque::new(),
        }
    }

    fn keep(&mut self, tag: String, item: T) {
        self.items.retain(|(existing, _)| existing != &tag);
        self.items.push_back((tag, item));
        while self.items.len() > RETAINED_TOASTS {
            self.items.pop_front();
        }
    }
}

/// One of Zephium's windows is in front, so chrome's own notice is enough.
pub(crate) fn in_front(app: &tauri::AppHandle) -> bool {
    use tauri::Manager;
    [crate::MAIN_LABEL, crate::overlay::PANEL_LABEL]
        .iter()
        .any(|label| {
            app.get_webview_window(label)
                .is_some_and(|window| window.is_focused().unwrap_or(false))
        })
}

/// `alert` is the shell's `focus.alert=` value.
pub fn phase_ended(app: &tauri::AppHandle, alert: &str) {
    if in_front(app) {
        return;
    }
    let (title, body) = match alert {
        "finished" => (
            "Focus complete",
            "Your round is done. Shut sites are open again.",
        ),
        "break" => (
            "Time for a break",
            "Shut sites are open until the next round.",
        ),
        "focus" => ("Back to focus", "A new round has started."),
        _ => return,
    };
    notify("app.zephium.focus", title, body, None);
}

/// One identifier for every mail batch: a newer batch replaces the last
/// toast rather than stacking a column of counts.
const MAIL_ALERT: &str = "app.zephium.mail";
/// Longest title or body a mail toast may carry; a count sentence is far shorter.
const MAIL_TEXT_MAX: usize = 120;

/// A toast for a batch of new mail. The frame counts the batch and words it
/// in the person's language; this only checks the text is a short line. No
/// sender, subject or message body ever reaches this function.
#[tauri::command]
#[specta::specta]
///
/// `count` is the number the frame's batch adds up to. The backend keeps the
/// batch's UIDs and gives the toast one Mark all read button for exactly
/// those messages (T-710, DEC-066); the button never brings Zephium forward.
pub(crate) fn mail_notify_new(
    caller: tauri::WebviewWindow,
    title: String,
    body: String,
    count: u32,
) {
    if !super::authorize(&caller, super::CallerPolicy::Main, "mail_notify_new") {
        return;
    }
    let Some((title, body)) = mail_toast(&title, &body) else {
        return;
    };
    let batch = crate::mail::take_arrivals(count);
    let action = (!batch.is_empty()).then(|| ToastAction {
        label: mark_read_label(&crate::menu_text::message(
            "mail_toast_mark_read",
            "Mark all read",
        )),
        on_click: std::sync::Arc::new(move |app: &tauri::AppHandle| {
            crate::mail::mark_batch_read_from_toast(app, &batch);
        }),
        quiet: true,
    });
    ask_to_notify();
    notify_with_action(
        MAIL_ALERT,
        &title,
        &body,
        Some(std::sync::Arc::new(crate::mail::show_inbox_from_toast) as OnClick),
        action,
    );
}

/// The Mark all read label as one short line.
fn mark_read_label(text: &str) -> String {
    calendar_line(text)
        .unwrap_or_else(|| "Mark all read".to_owned())
        .chars()
        .take(ACTION_LABEL_MAX)
        .collect()
}

/// The toast a mail batch shows, or nothing when the text is empty, too long
/// or carries a line break a single-line toast cannot show.
fn mail_toast(title: &str, body: &str) -> Option<(String, String)> {
    let line = |text: &str| {
        // A carriage return or line feed anywhere is refused, not trimmed away.
        let fits = !text.contains(['\n', '\r']) && text.chars().count() <= MAIL_TEXT_MAX;
        let text = text.trim();
        (fits && !text.is_empty()).then(|| text.to_owned())
    };
    Some((line(title)?, line(body)?))
}

/// Longest title or body a calendar toast carries.
const CALENDAR_TEXT_MAX: usize = 120;

/// A toast for one calendar reminder (or for a count of missed ones). `key`
/// names it, so each reminder keeps its own toast. The title and body are the
/// event's text, already in the interface language; they are shown as one
/// line each. No description or attendee ever reaches this function.
pub(crate) fn calendar_reminder(
    key: &str,
    title: &str,
    body: &str,
    on_click: OnClick,
    join: Option<ToastAction>,
) {
    let (Some(title), Some(body)) = (calendar_line(title), calendar_line(body)) else {
        return;
    };
    // A Join button needs a readable label; without one the toast is plain.
    let join = join.and_then(|join| {
        let label = calendar_line(&join.label)?;
        Some(ToastAction {
            label: label.chars().take(ACTION_LABEL_MAX).collect(),
            on_click: join.on_click,
            quiet: false,
        })
    });
    ask_to_notify();
    notify_with_action(
        &format!("app.zephium.calendar.{key}"),
        &title,
        &body,
        Some(on_click),
        join,
    );
}

/// One line of toast text: control characters become spaces, the ends are
/// trimmed and the text is cut to [`CALENDAR_TEXT_MAX`] characters. Empty
/// text yields nothing.
fn calendar_line(text: &str) -> Option<String> {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line: String = flat.trim().chars().take(CALENDAR_TEXT_MAX).collect();
    (!line.is_empty()).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_batch_is_one_short_count_line_and_nothing_else() {
        assert_eq!(
            mail_toast("New mail", "3 new messages"),
            Some(("New mail".into(), "3 new messages".into()))
        );
        // One toast per batch: every batch shares the one identifier.
        assert_eq!(toast_tag(MAIL_ALERT), toast_tag(MAIL_ALERT));
        assert_ne!(toast_tag(MAIL_ALERT), toast_tag("app.zephium.focus"));
    }

    #[test]
    fn empty_long_or_multiline_mail_text_posts_nothing() {
        assert_eq!(mail_toast("", "1 new message"), None);
        assert_eq!(mail_toast("New mail", "   "), None);
        assert_eq!(mail_toast("New mail", "1 new message\nFrom: someone"), None);
        assert_eq!(mail_toast("New mail\r", "1 new message"), None);
        let long = "n".repeat(MAIL_TEXT_MAX + 1);
        assert_eq!(mail_toast("New mail", &long), None);
        let exact = "n".repeat(MAIL_TEXT_MAX);
        assert_eq!(
            mail_toast("New mail", &exact),
            Some(("New mail".into(), exact))
        );
    }

    #[test]
    fn a_mail_toast_is_escaped_text_only() {
        let (title, body) = mail_toast("New mail", "2 new messages <b>&</b>").expect("short line");
        assert_eq!(
            toast_xml(&title, &body),
            concat!(
                "<toast><visual><binding template=\"ToastGeneric\">",
                "<text>New mail</text>",
                "<text>2 new messages &lt;b&gt;&amp;&lt;/b&gt;</text>",
                "</binding></visual></toast>"
            )
        );
    }

    #[test]
    fn a_mail_toast_with_mark_all_read_carries_a_count_and_one_button_only() {
        let (title, body) = mail_toast("New mail", "3 new messages").expect("short line");
        let label = mark_read_label("Mark all read");
        assert_eq!(
            toast_xml_with_action(&title, &body, Some(&label)),
            concat!(
                "<toast><visual><binding template=\"ToastGeneric\">",
                "<text>New mail</text><text>3 new messages</text>",
                "</binding></visual>",
                "<actions><action content=\"Mark all read\" ",
                "arguments=\"action\" activationType=\"foreground\"/></actions>",
                "</toast>"
            )
        );
        // A translated label is one bounded line; an empty one falls back.
        assert_eq!(mark_read_label("  Alle\nlesen "), "Alle lesen");
        assert_eq!(mark_read_label("   "), "Mark all read");
        assert_eq!(
            mark_read_label(&"x".repeat(200)).chars().count(),
            ACTION_LABEL_MAX
        );
    }

    #[test]
    fn toast_text_is_escaped_and_nothing_else_is_added() {
        assert_eq!(
            toast_xml(
                "Work needs you",
                "Sign in to <img src=\"http://x\"/>&'y'\u{0}\u{7} now"
            ),
            concat!(
                "<toast><visual><binding template=\"ToastGeneric\">",
                "<text>Work needs you</text>",
                "<text>Sign in to &lt;img src=&quot;http://x&quot;/&gt;&amp;&apos;y&apos; now</text>",
                "</binding></visual></toast>"
            )
        );
    }

    #[test]
    fn a_toast_action_is_one_escaped_foreground_button_and_no_address() {
        assert_eq!(
            toast_xml_with_action("Standup", "10:00, Room 4", Some("Join <now> & go")),
            concat!(
                "<toast><visual><binding template=\"ToastGeneric\">",
                "<text>Standup</text><text>10:00, Room 4</text>",
                "</binding></visual>",
                "<actions><action content=\"Join &lt;now&gt; &amp; go\" ",
                "arguments=\"action\" activationType=\"foreground\"/></actions>",
                "</toast>"
            )
        );
        // No button: the plain toast, byte for byte.
        assert_eq!(
            toast_xml_with_action("Standup", "10:00", None),
            toast_xml("Standup", "10:00")
        );
        assert!(!toast_xml_with_action("T", "B", Some("Join")).contains("http"));
    }

    #[test]
    fn the_button_and_the_body_run_their_own_handlers_only() {
        let body: OnClick = std::sync::Arc::new(|_| {});
        let join: OnClick = std::sync::Arc::new(|_| {});
        let same = |picked: Option<&OnClick>, expected: &OnClick| {
            picked.is_some_and(|picked| std::sync::Arc::ptr_eq(picked, expected))
        };
        assert!(same(pick_click("", Some(&body), Some(&join)), &body));
        assert!(same(pick_click("other", Some(&body), Some(&join)), &body));
        assert!(same(
            pick_click(ACTION_ARGUMENT, Some(&body), Some(&join)),
            &join
        ));
        // A button argument with no button added never runs the body's handler.
        assert!(pick_click(ACTION_ARGUMENT, Some(&body), None).is_none());
        assert!(pick_click("", None, Some(&join)).is_none());
    }

    #[test]
    fn one_subject_keeps_one_short_tag() {
        let long = format!("app.zephium.work.{}", "k".repeat(200));
        assert_eq!(toast_tag(&long), toast_tag(&long.clone()));
        assert_ne!(toast_tag("app.zephium.focus"), toast_tag(&long));
        assert!(toast_tag(&long).len() <= 64);
    }

    #[test]
    fn a_calendar_toast_is_one_trimmed_line_of_bounded_text() {
        assert_eq!(
            calendar_line("  Team sync\n room 4\t"),
            Some("Team sync  room 4".into())
        );
        assert_eq!(calendar_line(" \r\n "), None);
        let long = "m".repeat(CALENDAR_TEXT_MAX + 30);
        assert_eq!(
            calendar_line(&long).map(|line| line.chars().count()),
            Some(CALENDAR_TEXT_MAX)
        );
        // Each reminder has its own toast; a missed-count toast is another.
        assert_ne!(
            toast_tag("app.zephium.calendar.calendar|a|u|-|t1"),
            toast_tag("app.zephium.calendar.calendar|a|u|-|t2")
        );
        assert_ne!(
            toast_tag("app.zephium.calendar.missed"),
            toast_tag("app.zephium.calendar.calendar|a|u|-|t1")
        );
    }

    #[test]
    fn retained_toasts_replace_by_tag_and_stay_bounded() {
        let mut retained = Retained::new();
        retained.keep("a".into(), 1);
        retained.keep("a".into(), 2);
        assert_eq!(retained.items.len(), 1);
        assert_eq!(retained.items[0], ("a".into(), 2));

        let mut bounded = Retained::new();
        for index in 0..40 {
            bounded.keep(format!("t{index}"), index);
        }
        assert_eq!(bounded.items.len(), RETAINED_TOASTS);
        for missing in 0..8 {
            let tag = format!("t{missing}");
            assert!(!bounded.items.iter().any(|(existing, _)| existing == &tag));
        }
    }
}
