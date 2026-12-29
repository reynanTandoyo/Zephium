//! The proxy new content views are created with. The shell sets it from the
//! person's preference before any view exists and again when it changes;
//! a view takes whatever is current as it is built.

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::RwLock;

#[cfg(windows)]
use zephium_core::proxy::ProxyKind;
use zephium_core::proxy::ProxyServer;

static PROXY: RwLock<Option<ProxyServer>> = RwLock::new(None);

/// Fork (T-1161, DEC-124): the loopback port page environments open for live
/// QA, or 0 for none. Only the desktop's `--qa-control` start flag sets it.
static QA_DEBUG_PORT: AtomicU16 = AtomicU16::new(0);

/// Fork (T-1161, DEC-124): asks every page environment made from now on to
/// open the WebView2 debugging port on 127.0.0.1. `None` (the default, and
/// every start without `--qa-control`) opens nothing.
pub fn set_qa_debug_port(port: Option<u16>) {
    QA_DEBUG_PORT.store(port.unwrap_or(0), Ordering::Release);
}

pub(crate) fn set(proxy: Option<ProxyServer>) {
    *PROXY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = proxy;
}

pub(crate) fn current() -> Option<ProxyServer> {
    PROXY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Whether `host:port` is the address of `proxy`, for a sign-in question that
/// names only who asked. A SOCKS proxy never asks over http.
#[cfg(windows)]
pub(crate) fn is_proxy(proxy: &ProxyServer, host: &str, port: u16) -> bool {
    use std::net::Ipv6Addr;
    let same_host = match (proxy.host.parse::<Ipv6Addr>(), host.parse::<Ipv6Addr>()) {
        (Ok(chosen), Ok(asking)) => chosen == asking,
        _ => proxy.host.eq_ignore_ascii_case(host),
    };
    proxy.kind == ProxyKind::Http && proxy.port == port && same_host
}

/// WebView2's browser arguments for a new environment. An environment keeps
/// them for as long as its browser process runs.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn browser_arguments() -> String {
    let mut arguments = private_browser_arguments();
    arguments.push_str(&qa_debug_arguments(QA_DEBUG_PORT.load(Ordering::Acquire)));
    arguments
}

/// The arguments for a private window's environment. Fork (T-1168): it runs
/// its own browser process, so it never takes the QA debugging port.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn private_browser_arguments() -> String {
    let mut arguments = String::from("--disable-features=msWebOOUI,msPdfOOUI");
    if let Some(proxy) = current() {
        arguments.push(' ');
        arguments.push_str(&proxy.browser_argument());
    }
    arguments
}

/// The debugging-port arguments for a QA port; nothing for 0.
fn qa_debug_arguments(port: u16) -> String {
    if port == 0 {
        return String::new();
    }
    format!(" --remote-debugging-port={port} --remote-debugging-address=127.0.0.1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::proxy::from_settings;

    // The proxy is process-wide; tests that set it take turns.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_new_environment_carries_the_proxy_chosen_when_it_is_made() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        set(None);
        assert_eq!(
            browser_arguments(),
            "--disable-features=msWebOOUI,msPdfOOUI"
        );
        set(from_settings("socks5", "127.0.0.1:9050"));
        assert_eq!(
            browser_arguments(),
            "--disable-features=msWebOOUI,msPdfOOUI --proxy-server=socks5://127.0.0.1:9050"
        );
        set(None);
        assert_eq!(current(), None);
    }

    #[test]
    fn the_qa_port_is_opened_on_loopback_only_when_one_is_set() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        set(None);
        set_qa_debug_port(None);
        assert!(!browser_arguments().contains("remote-debugging"));
        set_qa_debug_port(Some(45123));
        let arguments = browser_arguments();
        assert_eq!(arguments.matches("--remote-debugging-port=").count(), 1);
        assert!(arguments.contains("--remote-debugging-port=45123"));
        assert!(arguments.contains("--remote-debugging-address=127.0.0.1"));
        assert!(arguments.starts_with("--disable-features=msWebOOUI,msPdfOOUI"));
        set(from_settings("socks5", "127.0.0.1:9050"));
        assert!(browser_arguments().contains("--proxy-server=socks5://127.0.0.1:9050"));
        assert!(!private_browser_arguments().contains("remote-debugging"));
        assert!(private_browser_arguments().contains("--proxy-server="));
        set_qa_debug_port(None);
        assert!(!browser_arguments().contains("remote-debugging"));
        set(None);
    }

    #[test]
    fn page_environments_keep_their_network_service_in_its_own_process() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for proxy in [None, from_settings("socks5", "127.0.0.1:9050")] {
            set(proxy);
            let arguments = browser_arguments().to_ascii_lowercase();
            assert!(!arguments.contains("networkserviceinprocess"));
            assert!(!arguments.contains("--enable-features"));
            assert!(!arguments.contains("single-process"));
        }
        set(None);
    }
}
