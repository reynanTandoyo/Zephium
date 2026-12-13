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

/// What the toast's first button reports as its argument; later buttons add
/// their place (`action1`, `action2`), and a click on the body reports none.
#[cfg(any(test, target_os = "windows"))]
const ACTION_ARGUMENT: &str = "action";

/// Longest button label kept.
const ACTION_LABEL_MAX: usize = 40;

/// Windows shows at most five buttons on a toast, the snooze one included.
const MAX_ACTIONS: usize = 5;

/// T-725/T-726: a Snooze button with a choice of minutes beside it. The
/// choice is read back from the toast and must be one that was offered.
#[derive(Clone)]
pub(crate) struct ToastSnooze {
    pub(crate) label: String,
    /// Minutes with their label, in the order shown.
    pub(crate) choices: Vec<(u32, String)>,
    /// The minutes picked when the person does not choose.
    pub(crate) default: u32,
    pub(crate) on_snooze: OnSnooze,
}

pub(crate) type OnSnooze = std::sync::Arc<dyn Fn(&tauri::AppHandle, u32) + Send + Sync>;

/// What the Snooze button reports, and the id of its choice of minutes.
#[cfg(any(test, target_os = "windows"))]
const SNOOZE_ARGUMENT: &str = "snooze";
#[cfg(any(test, target_os = "windows"))]
const SNOOZE_INPUT: &str = "snoozeTime";

/// The argument of the button at `index`.
#[cfg(any(test, target_os = "windows"))]
fn action_argument(index: usize) -> String {
    if index == 0 {
        ACTION_ARGUMENT.to_owned()
    } else {
        format!("{ACTION_ARGUMENT}{index}")
    }
}

/// The button an argument names, if it names one a toast can carry.
#[cfg(any(test, target_os = "windows"))]
fn action_index(arguments: &str) -> Option<usize> {
    if arguments == ACTION_ARGUMENT {
        return Some(0);
    }
    let rest = arguments.strip_prefix(ACTION_ARGUMENT)?;
    let index = rest.parse::<usize>().ok()?;
    (rest == index.to_string() && (1..MAX_ACTIONS).contains(&index)).then_some(index)
}

/// Which handler a toast activation runs: a button's for its own argument,
/// the body's for an empty one. A button that was never added, the Snooze
/// argument and anything unknown run nothing, so a stray argument cannot fall
/// through to the body.
#[cfg(any(test, target_os = "windows"))]
fn pick_click<'a>(
    arguments: &str,
    body: Option<&'a OnClick>,
    actions: &'a [ToastAction],
) -> Option<&'a OnClick> {
    match action_index(arguments) {
        Some(index) => actions.get(index).map(|action| &action.on_click),
        None if arguments.is_empty() => body,
        None => None,
    }
}

/// The minutes a snooze activation chose: only one of those offered.
#[cfg(any(test, target_os = "windows"))]
fn snooze_minutes(snooze: &ToastSnooze, picked: Option<&str>) -> Option<u32> {
    let Some(picked) = picked else {
        return Some(snooze.default);
    };
    let minutes = picked.parse::<u32>().ok()?;
    (picked == minutes.to_string()
        && snooze
            .choices
            .iter()
            .any(|(offered, _)| *offered == minutes))
    .then_some(minutes)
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
    notify_with_actions(
        identifier,
        title,
        body,
        on_click,
        action.into_iter().collect(),
        None,
    );
}

/// [`notify`] with buttons and an optional Snooze choice; at most
/// [`MAX_ACTIONS`] buttons in all are kept. Windows shows them; macOS ignores
/// clicks and so the buttons too.
pub(crate) fn notify_with_actions(
    identifier: &str,
    title: &str,
    body: &str,
    on_click: Option<OnClick>,
    mut actions: Vec<ToastAction>,
    snooze: Option<ToastSnooze>,
) {
    actions.truncate(MAX_ACTIONS - usize::from(snooze.is_some()));
    #[cfg(target_os = "macos")]
    {
        let _ = (on_click, actions, snooze);
        macos::post(identifier, title, body);
    }
    #[cfg(target_os = "windows")]
    windows::post(identifier, title, body, on_click, actions, snooze);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = (identifier, title, body, on_click, actions, snooze);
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
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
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
    static SHOWN: Mutex<super::Retained<Shown>> = Mutex::new(super::Retained::new());
    /// Fork (T-817): the last click handled, so the same click reported by
    /// both the banner and the activator runs once.
    static LAST_CLICK: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
    const SAME_CLICK: std::time::Duration = std::time::Duration::from_secs(3);

    /// A toast kept with what its clicks run.
    struct Shown {
        _toast: ToastNotification,
        handlers: std::sync::Arc<Handlers>,
    }

    struct Handlers {
        on_click: Option<super::OnClick>,
        actions: Vec<super::ToastAction>,
        snooze: Option<super::ToastSnooze>,
    }

    pub fn install(app: &tauri::AppHandle) {
        if APP.set(app.clone()).is_ok() {
            // SAFETY: keeps the process MTA alive so toasts kept for their
            // click handler stay valid after the toast thread uninitializes COM.
            let _ = unsafe { CoIncrementMTAUsage() };
            if let Some(id) = APP_ID.get() {
                crate::toast_activator::register(&id.to_string(), from_center);
            }
        }
    }

    /// False when this click was already handled moments ago.
    fn first_report(arguments: &str) -> bool {
        let Ok(mut last) = LAST_CLICK.lock() else {
            return true;
        };
        let now = std::time::Instant::now();
        if last
            .as_ref()
            .is_some_and(|(seen, at)| seen == arguments && now.duration_since(*at) < SAME_CLICK)
        {
            return false;
        }
        *last = Some((arguments.to_owned(), now));
        true
    }

    /// Runs what a click on a toast asks for: Snooze with the picked minutes,
    /// a button, or the body.
    fn dispatch(argument: &str, picked: Option<String>, handlers: &Handlers) {
        if argument == super::SNOOZE_ARGUMENT {
            // Snoozing stays in the background.
            let minutes = handlers.snooze.as_ref().and_then(|snooze| {
                super::snooze_minutes(snooze, picked.as_deref())
                    .map(|minutes| (snooze.on_snooze.clone(), minutes))
            });
            if let Some((on_snooze, minutes)) = minutes {
                let click: super::OnClick = std::sync::Arc::new(move |app| on_snooze(app, minutes));
                clicked(Some(click), false);
            }
            return;
        }
        let click = super::pick_click(argument, handlers.on_click.as_ref(), &handlers.actions);
        let quiet = super::action_index(argument)
            .and_then(|index| handlers.actions.get(index))
            .is_some_and(|action| action.quiet);
        clicked(click.cloned(), !quiet);
    }

    /// Fork (T-817): a click Windows handed over through the activator, from
    /// the notification center or a banner. The toast's handlers are found by
    /// its tag; a toast from an earlier session has none, and a click on its
    /// body only brings Zephium forward.
    fn from_center(arguments: &str, inputs: Vec<(String, String)>) {
        if !first_report(arguments) {
            return;
        }
        let (argument, tag) = super::split_tag(arguments);
        let handlers = tag.and_then(|tag| {
            SHOWN.lock().ok().and_then(|shown| {
                shown
                    .items
                    .iter()
                    .find(|(kept, _)| kept == tag)
                    .map(|(_, shown)| shown.handlers.clone())
            })
        });
        match handlers {
            Some(handlers) => {
                let picked = inputs
                    .into_iter()
                    .find(|(key, _)| key == super::SNOOZE_INPUT)
                    .map(|(_, value)| value);
                dispatch(argument, picked, &handlers);
            }
            None if argument.is_empty() => clicked(None, true),
            None => {}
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

    /// The value the person picked in the toast's input `id`, if any.
    fn user_input(args: Option<&IInspectable>, id: &str) -> Option<String> {
        let args = args?.cast::<ToastActivatedEventArgs>().ok()?;
        let value = args.UserInput().ok()?.Lookup(&HSTRING::from(id)).ok()?;
        let text = value.cast::<IPropertyValue>().ok()?.GetString().ok()?;
        Some(text.to_string())
    }

    pub fn post(
        identifier: &str,
        title: &str,
        body: &str,
        on_click: Option<super::OnClick>,
        actions: Vec<super::ToastAction>,
        snooze: Option<super::ToastSnooze>,
    ) {
        let Some(app) = APP_ID.get() else {
            crate::write_diagnostic(format_args!("notifications: no app id, toast skipped"));
            return;
        };
        let labels: Vec<&str> = actions.iter().map(|action| action.label.as_str()).collect();
        let tag = super::toast_tag(identifier);
        let xml = super::toast_xml_tagged(title, body, &labels, snooze.as_ref(), Some(&tag));
        let handlers = std::sync::Arc::new(Handlers {
            on_click,
            actions,
            snooze,
        });
        let show = move || -> windows::core::Result<bool> {
            if !installed(app) {
                crate::write_diagnostic(format_args!(
                    "notifications: app id not known to Start, toast skipped"
                ));
                return Ok(false);
            }
            let document = XmlDocument::new()?;
            document.LoadXml(&HSTRING::from(xml))?;
            let toast = ToastNotification::CreateToastNotification(&document)?;
            toast.SetTag(&HSTRING::from(&tag))?;
            let on_banner = handlers.clone();
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, args| {
                    let arguments = launch_arguments(args.as_ref());
                    if !first_report(&arguments) {
                        return Ok(());
                    }
                    let (argument, _) = super::split_tag(&arguments);
                    let picked = user_input(args.as_ref(), super::SNOOZE_INPUT);
                    dispatch(argument, picked, &on_banner);
                    Ok(())
                },
            ))?;
            if let Ok(mut kept) = SHOWN.lock() {
                kept.keep(
                    tag,
                    Shown {
                        _toast: toast.clone(),
                        handlers,
                    },
                );
            }
            ToastNotificationManager::CreateToastNotifierWithId(app)?.Show(&toast)?;
            Ok(true)
        };
        // The Apps folder lookup needs COM, which the caller's thread may not
        // have; a short-lived thread owns its own apartment.
        let spawned = std::thread::Builder::new()
            .name("toast".into())
            .spawn(move || {
                // SAFETY: balanced below on this same thread.
                let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                match show() {
                    // The HRESULT only: never the toast's text.
                    Err(error) => crate::write_diagnostic(format_args!(
                        "notifications: toast refused hr={:#010x}",
                        error.code().0
                    )),
                    Ok(true) => crate::write_diagnostic(format_args!("notifications: toast shown")),
                    Ok(false) => {}
                }
                if joined {
                    // SAFETY: pairs the successful CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
            });
        if spawned.is_err() {
            crate::write_diagnostic(format_args!("notifications: toast thread not started"));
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
#[cfg(test)]
fn toast_xml_with_action(title: &str, body: &str, action: Option<&str>) -> String {
    toast_xml_with_actions(title, body, &action.into_iter().collect::<Vec<_>>(), None)
}

/// [`toast_xml`] with one foreground button per label (arguments from
/// [`action_argument`]) and, with `snooze`, a choice of minutes and a Snooze
/// button after them. Labels are escaped text; nothing else a toast could
/// fetch or launch is added.
#[cfg(test)]
fn toast_xml_with_actions(
    title: &str,
    body: &str,
    labels: &[&str],
    snooze: Option<&ToastSnooze>,
) -> String {
    toast_xml_tagged(title, body, labels, snooze, None)
}

/// Fork (T-817): what separates an argument from the toast's tag.
#[cfg(any(test, target_os = "windows"))]
const TAG_MARK: char = '#';

/// An argument that also names its toast, so a click Windows hands over from
/// the notification center (with no toast object) finds that toast's handlers.
/// The tag is an opaque hash of the alert's identifier: nothing readable.
#[cfg(any(test, target_os = "windows"))]
fn tagged(argument: &str, tag: Option<&str>) -> String {
    match tag {
        Some(tag) => format!("{argument}{TAG_MARK}{tag}"),
        None => argument.to_owned(),
    }
}

/// The argument and the toast tag a click reports; an argument without a
/// tag (an older toast) has none.
#[cfg(any(test, target_os = "windows"))]
fn split_tag(arguments: &str) -> (&str, Option<&str>) {
    match arguments.rsplit_once(TAG_MARK) {
        Some((argument, tag))
            if tag.len() == 16 && tag.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            (argument, Some(tag))
        }
        _ => (arguments, None),
    }
}

/// [`toast_xml_with_actions`] whose body click and buttons also carry `tag`.
#[cfg(any(test, target_os = "windows"))]
fn toast_xml_tagged(
    title: &str,
    body: &str,
    labels: &[&str],
    snooze: Option<&ToastSnooze>,
    tag: Option<&str>,
) -> String {
    let mut inner = String::new();
    if let Some(snooze) = snooze {
        inner.push_str(&format!(
            "<input id=\"{SNOOZE_INPUT}\" type=\"selection\" defaultInput=\"{}\">",
            snooze.default
        ));
        for (minutes, label) in &snooze.choices {
            inner.push_str(&format!(
                "<selection id=\"{minutes}\" content=\"{}\"/>",
                xml_text(label)
            ));
        }
        inner.push_str("</input>");
    }
    for (index, label) in labels.iter().enumerate() {
        inner.push_str(&format!(
            "<action content=\"{}\" arguments=\"{}\" activationType=\"foreground\"/>",
            xml_text(label),
            xml_text(&tagged(&action_argument(index), tag))
        ));
    }
    if let Some(snooze) = snooze {
        inner.push_str(&format!(
            "<action content=\"{}\" arguments=\"{}\" hint-inputId=\"{SNOOZE_INPUT}\" activationType=\"foreground\"/>",
            xml_text(&snooze.label),
            xml_text(&tagged(SNOOZE_ARGUMENT, tag))
        ));
    }
    let actions = if inner.is_empty() {
        String::new()
    } else {
        format!("<actions>{inner}</actions>")
    };
    let launch = tag
        .map(|tag| format!(" launch=\"{}\"", xml_text(&tagged("", Some(tag)))))
        .unwrap_or_default();
    format!(
        "<toast{launch}><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{actions}</toast>",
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
        crate::write_diagnostic(format_args!("notifications: mail toast text refused"));
        return;
    };
    crate::write_diagnostic(format_args!(
        "notifications: mail toast requested count={count}"
    ));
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
///
/// A reminder of one event (T-726) also gets an Open button, which does what a
/// click on the toast does, and a Snooze choice; buttons without a readable
/// label are left out.
pub(crate) fn calendar_reminder(
    key: &str,
    title: &str,
    body: &str,
    on_click: OnClick,
    join: Option<ToastAction>,
    open: Option<String>,
    snooze: Option<ToastSnooze>,
) {
    let (Some(title), Some(body)) = (calendar_line(title), calendar_line(body)) else {
        return;
    };
    let button = |label: &str| {
        calendar_line(label).map(|label| label.chars().take(ACTION_LABEL_MAX).collect::<String>())
    };
    let mut actions = Vec::new();
    if let Some(join) = join {
        if let Some(label) = button(&join.label) {
            actions.push(ToastAction {
                label,
                on_click: join.on_click,
                quiet: false,
            });
        }
    }
    if let Some(label) = open.as_deref().and_then(button) {
        actions.push(ToastAction {
            label,
            on_click: on_click.clone(),
            quiet: false,
        });
    }
    let snooze = snooze.and_then(|snooze| {
        let label = button(&snooze.label)?;
        let choices: Vec<(u32, String)> = snooze
            .choices
            .into_iter()
            .filter_map(|(minutes, label)| Some((minutes, button(&label)?)))
            .collect();
        choices
            .iter()
            .any(|(minutes, _)| *minutes == snooze.default)
            .then_some(ToastSnooze {
                label,
                choices,
                default: snooze.default,
                on_snooze: snooze.on_snooze,
            })
    });
    ask_to_notify();
    notify_with_actions(
        &format!("app.zephium.calendar.{key}"),
        &title,
        &body,
        Some(on_click),
        actions,
        snooze,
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
        let button = |on_click: &OnClick| ToastAction {
            label: "B".into(),
            on_click: on_click.clone(),
            quiet: false,
        };
        let join: OnClick = std::sync::Arc::new(|_| {});
        let open: OnClick = std::sync::Arc::new(|_| {});
        let actions = [button(&join), button(&open)];
        let same = |picked: Option<&OnClick>, expected: &OnClick| {
            picked.is_some_and(|picked| std::sync::Arc::ptr_eq(picked, expected))
        };
        assert!(same(pick_click("", Some(&body), &actions), &body));
        assert!(same(
            pick_click(ACTION_ARGUMENT, Some(&body), &actions),
            &join
        ));
        assert!(same(pick_click("action1", Some(&body), &actions), &open));
        // Unknown arguments, Snooze and buttons never added run nothing, the
        // body's handler included.
        for stray in ["other", "action2", "action01", "action9", SNOOZE_ARGUMENT] {
            assert!(
                pick_click(stray, Some(&body), &actions).is_none(),
                "{stray}"
            );
        }
        assert!(pick_click(ACTION_ARGUMENT, Some(&body), &[]).is_none());
        assert!(pick_click("", None, &actions).is_none());
    }

    fn snooze() -> ToastSnooze {
        ToastSnooze {
            label: "Snooze".into(),
            choices: vec![
                (5, "5 minutes".into()),
                (15, "15 minutes".into()),
                (60, "1 hour".into()),
            ],
            default: 15,
            on_snooze: std::sync::Arc::new(|_, _| {}),
        }
    }

    #[test]
    fn a_reminder_toast_has_its_buttons_then_a_snooze_choice() {
        assert_eq!(
            toast_xml_with_actions("Standup", "10:00", &["Join", "Open"], Some(&snooze())),
            concat!(
                "<toast><visual><binding template=\"ToastGeneric\">",
                "<text>Standup</text><text>10:00</text>",
                "</binding></visual><actions>",
                "<input id=\"snoozeTime\" type=\"selection\" defaultInput=\"15\">",
                "<selection id=\"5\" content=\"5 minutes\"/>",
                "<selection id=\"15\" content=\"15 minutes\"/>",
                "<selection id=\"60\" content=\"1 hour\"/></input>",
                "<action content=\"Join\" arguments=\"action\" activationType=\"foreground\"/>",
                "<action content=\"Open\" arguments=\"action1\" activationType=\"foreground\"/>",
                "<action content=\"Snooze\" arguments=\"snooze\" hint-inputId=\"snoozeTime\" ",
                "activationType=\"foreground\"/></actions></toast>"
            )
        );
    }

    #[test]
    fn a_shown_toast_names_its_tag_on_the_body_and_every_button() {
        let tag = toast_tag("app.zephium.calendar.reminder");
        let xml = toast_xml_tagged("Standup", "10:00", &["Join"], Some(&snooze()), Some(&tag));
        assert!(xml.starts_with(&format!("<toast launch=\"#{tag}\">")));
        assert!(xml.contains(&format!("arguments=\"action#{tag}\"")));
        assert!(xml.contains(&format!("arguments=\"snooze#{tag}\"")));
        // The tag is an opaque hash: no title, time or address in it.
        assert!(tag.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn a_click_is_split_into_its_argument_and_tag() {
        let tag = toast_tag("app.zephium.mail");
        assert_eq!(split_tag(&tagged("", Some(&tag))), ("", Some(tag.as_str())));
        assert_eq!(
            split_tag(&tagged("action1", Some(&tag))),
            ("action1", Some(tag.as_str()))
        );
        assert_eq!(
            split_tag(&tagged(SNOOZE_ARGUMENT, Some(&tag))),
            (SNOOZE_ARGUMENT, Some(tag.as_str()))
        );
        // Untagged (older toasts) and malformed tags keep the whole argument.
        for plain in ["", "action", "snooze", "action#xyz", "action#0123", "#"] {
            assert_eq!(split_tag(plain), (plain, None), "{plain:?}");
        }
        // A split argument still runs only what pick_click allows.
        let body: OnClick = std::sync::Arc::new(|_| {});
        let (argument, _) = split_tag("action9#0123456789abcdef");
        assert!(pick_click(argument, Some(&body), &[]).is_none());
    }

    #[test]
    fn only_an_offered_snooze_time_is_taken() {
        let snooze = snooze();
        assert_eq!(snooze_minutes(&snooze, Some("5")), Some(5));
        assert_eq!(snooze_minutes(&snooze, Some("60")), Some(60));
        // Nothing picked: the default.
        assert_eq!(snooze_minutes(&snooze, None), Some(15));
        for refused in ["", "7", "05", "-5", "15 ", "99999999999"] {
            assert_eq!(snooze_minutes(&snooze, Some(refused)), None, "{refused:?}");
        }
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
