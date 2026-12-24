//! Fork (T-1161, DEC-124): the `--qa-control` start flag, Windows only.
//!
//! Only a start with this flag opens the WebView2 remote debugging port, on
//! 127.0.0.1 with random free ports, so a live-check script can drive the app
//! through Playwright instead of pixel clicks. A normal start never opens a
//! port. The upstream refusal of WebView2 environment overrides stays as it
//! is (FND-243); this switch is Zephium's own and goes through the browser
//! arguments of the environments Zephium builds itself.
//!
//! Three ports, because each WebView2 browser process binds its own: the main
//! window (`frame_port`), the windows of the panel runtime (`panel_port`:
//! panel, float card, mini and mail windows; all with identical arguments, as
//! one environment requires) and the normal-profile page environments
//! (`page_port`, handed to the engine).
//! `<profile dir>/qa-control.json` tells the runner all three and the process id;
//! it is written after the main window exists and deleted at exit. The
//! profile folder sits in the person's own roaming profile, whose access list
//! the file inherits (the person, SYSTEM and administrators).

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The start flag. An exact match of one argument; nothing else enables it.
const FLAG: &str = "--qa-control";
/// The file the runner reads, inside the profile folder.
const CONTROL_FILE: &str = "qa-control.json";
/// Shown by the main window while the port is open: the visible sign.
const MAIN_WINDOW_TITLE: &str = "Zephium (QA control on)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ports {
    frame: u16,
    page: u16,
    panel: u16,
}

static STATE: OnceLock<Option<Ports>> = OnceLock::new();
static PRIVILEGED_ARGS: OnceLock<String> = OnceLock::new();
static PANEL_ARGS: OnceLock<String> = OnceLock::new();
static PUBLISHED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// True when the flag is one of the arguments after the program name.
fn flag_present<I>(arguments: I) -> bool
where
    I: IntoIterator,
    I::Item: AsRef<std::ffi::OsStr>,
{
    arguments
        .into_iter()
        .skip(1)
        .any(|argument| argument.as_ref() == std::ffi::OsStr::new(FLAG))
}

/// Three different free loopback ports. All listeners are held until all
/// ports are known, so no two can be the same one.
fn pick_ports() -> std::io::Result<Ports> {
    let first = TcpListener::bind(("127.0.0.1", 0))?;
    let second = TcpListener::bind(("127.0.0.1", 0))?;
    let third = TcpListener::bind(("127.0.0.1", 0))?;
    Ok(Ports {
        frame: first.local_addr()?.port(),
        page: second.local_addr()?.port(),
        panel: third.local_addr()?.port(),
    })
}

fn state() -> Option<Ports> {
    *STATE.get_or_init(|| {
        if !flag_present(std::env::args_os()) {
            return None;
        }
        match pick_ports() {
            Ok(ports) => Some(ports),
            Err(_) => {
                crate::write_diagnostic(format_args!("qa: control off: no free loopback port"));
                None
            }
        }
    })
}

/// The privileged windows' browser arguments for a debugging port: the
/// shared constant exactly, plus the port and the loopback address only when
/// one is given.
fn privileged_arguments(debug_port: Option<u16>) -> String {
    let mut arguments = String::from(crate::PRIVILEGED_WEBVIEW2_BROWSER_ARGS);
    if let Some(port) = debug_port {
        arguments.push_str(&format!(
            " --remote-debugging-port={port} --remote-debugging-address=127.0.0.1"
        ));
    }
    arguments
}

/// Reads the flag once, before any window or page view exists: tells the
/// engine its page port and logs one line. Without the flag it does nothing.
pub(crate) fn start() {
    let Some(ports) = state() else {
        return;
    };
    zephium_engine::set_qa_debug_port(Some(ports.page));
    crate::write_diagnostic(format_args!(
        "qa: control on frame_port={} page_port={} panel_port={}",
        ports.frame, ports.page, ports.panel
    ));
}

/// The browser arguments of the main window, built once.
pub(crate) fn privileged_browser_args() -> &'static str {
    PRIVILEGED_ARGS
        .get_or_init(|| privileged_arguments(state().map(|ports| ports.frame)))
        .as_str()
}

/// The browser arguments of every window of the panel runtime, built once.
/// That runtime is its own browser process, so it binds its own port.
pub(crate) fn panel_browser_args() -> &'static str {
    PANEL_ARGS
        .get_or_init(|| privileged_arguments(state().map(|ports| ports.panel)))
        .as_str()
}

/// The main window's title while control is on; `None` for a normal start.
pub(crate) fn main_window_title() -> Option<&'static str> {
    state().map(|_| MAIN_WINDOW_TITLE)
}

fn control_json(ports: Ports, pid: u32) -> String {
    format!(
        "{{\"frame_port\":{},\"page_port\":{},\"panel_port\":{},\"pid\":{}}}",
        ports.frame, ports.page, ports.panel, pid
    )
}

fn write_control_file(directory: &Path, ports: Ports, pid: u32) -> std::io::Result<PathBuf> {
    let path = directory.join(CONTROL_FILE);
    std::fs::write(&path, control_json(ports, pid))?;
    Ok(path)
}

/// Writes `<profile dir>/qa-control.json` for the runner. A stale file of a
/// start without the flag is removed as well, so it never names a dead port.
pub(crate) fn publish(profile_dir: &Path) {
    let Some(ports) = state() else {
        let _ = std::fs::remove_file(profile_dir.join(CONTROL_FILE));
        return;
    };
    match write_control_file(profile_dir, ports, std::process::id()) {
        Ok(path) => {
            *PUBLISHED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(path);
            crate::write_diagnostic(format_args!("qa: control file written"));
        }
        Err(_) => crate::write_diagnostic(format_args!("qa: control file not written")),
    }
}

/// Deletes the file written by [`publish`]; called when the app exits.
pub(crate) fn withdraw() {
    let path = PUBLISHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_flag_after_the_program_name_enables_control() {
        assert!(!flag_present(["zephium.exe"]));
        assert!(!flag_present(["zephium.exe", "https://example.com"]));
        assert!(!flag_present(["zephium.exe", "--qa-control=1"]));
        assert!(!flag_present(["zephium.exe", "--qa-controls"]));
        assert!(!flag_present(["zephium.exe", "qa-control"]));
        assert!(!flag_present(["--qa-control"]));
        assert!(flag_present(["zephium.exe", "--qa-control"]));
        assert!(flag_present([
            "zephium.exe",
            "https://example.com",
            "--qa-control"
        ]));
    }

    #[test]
    fn without_a_port_the_privileged_arguments_are_the_constant_exactly() {
        assert_eq!(
            privileged_arguments(None),
            crate::PRIVILEGED_WEBVIEW2_BROWSER_ARGS
        );
        assert!(!privileged_arguments(None).contains("remote-debugging"));
    }

    #[test]
    fn with_a_port_it_is_added_once_and_only_on_loopback() {
        let arguments = privileged_arguments(Some(45123));
        assert!(arguments.starts_with(crate::PRIVILEGED_WEBVIEW2_BROWSER_ARGS));
        assert_eq!(arguments.matches("--remote-debugging-port=").count(), 1);
        assert!(arguments.contains("--remote-debugging-port=45123"));
        assert_eq!(arguments.matches("--remote-debugging-address=").count(), 1);
        assert!(arguments.contains("--remote-debugging-address=127.0.0.1"));
        assert!(!arguments.contains("0.0.0.0"));
        // The upstream floor's rules still hold with the port added.
        let lower = arguments.to_ascii_lowercase();
        assert!(!lower.contains("no-sandbox"));
        assert_eq!(lower.matches("--enable-features=").count(), 1);
        assert_eq!(lower.matches("--disable-features=").count(), 1);
    }

    #[test]
    fn a_normal_test_process_has_no_control() {
        // The test runner is not started with the flag.
        assert_eq!(state(), None);
        assert_eq!(main_window_title(), None);
        assert_eq!(
            privileged_browser_args(),
            crate::PRIVILEGED_WEBVIEW2_BROWSER_ARGS
        );
        assert_eq!(panel_browser_args(), privileged_browser_args());
    }

    #[test]
    fn each_runtime_gets_the_shared_arguments_with_only_its_own_port() {
        let ports = pick_ports().expect("loopback ports");
        let main = privileged_arguments(Some(ports.frame));
        let panel = privileged_arguments(Some(ports.panel));
        assert_ne!(main, panel);
        assert_eq!(
            main.replace(&ports.frame.to_string(), &ports.panel.to_string()),
            panel
        );
    }

    #[test]
    fn every_window_of_the_panel_runtime_uses_the_panel_arguments() {
        for source in [
            include_str!("float_card.rs"),
            include_str!("mini.rs"),
            include_str!("mail_window.rs"),
        ] {
            assert!(source.contains("crate::qa_control::panel_browser_args()"));
            assert!(!source.contains("qa_control::privileged_browser_args()"));
        }
        let shell = include_str!("lib.rs");
        assert_eq!(shell.matches("qa_control::panel_browser_args()").count(), 1);
        assert_eq!(
            shell
                .matches("qa_control::privileged_browser_args()")
                .count(),
            1
        );
    }

    #[test]
    fn three_different_loopback_ports_are_picked() {
        let ports = pick_ports().expect("loopback ports");
        assert_ne!(ports.frame, ports.page);
        assert_ne!(ports.frame, 0);
        assert_ne!(ports.page, 0);
        assert_ne!(ports.panel, 0);
        assert_ne!(ports.panel, ports.frame);
        assert_ne!(ports.panel, ports.page);
    }

    #[test]
    fn the_control_file_names_the_ports_and_the_process_then_goes() {
        let ports = Ports {
            frame: 41001,
            page: 41002,
            panel: 41003,
        };
        assert_eq!(
            control_json(ports, 77),
            r#"{"frame_port":41001,"page_port":41002,"panel_port":41003,"pid":77}"#
        );
        let directory = tempfile::tempdir().expect("temp dir");
        let path = write_control_file(directory.path(), ports, 77).expect("written");
        assert_eq!(path, directory.path().join("qa-control.json"));
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            r#"{"frame_port":41001,"page_port":41002,"panel_port":41003,"pid":77}"#
        );
        std::fs::remove_file(&path).expect("removed");
        assert!(!path.exists());
    }

    #[test]
    fn publishing_without_the_flag_removes_a_stale_file_and_writes_none() {
        let directory = tempfile::tempdir().expect("temp dir");
        let stale = directory.path().join("qa-control.json");
        std::fs::write(&stale, "{}").expect("stale");
        publish(directory.path());
        assert!(!stale.exists());
        withdraw();
    }
}
