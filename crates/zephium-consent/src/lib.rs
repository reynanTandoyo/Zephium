//! Fork (T-1484): the script that refuses a website's cookie banner.
//!
//! The rules and the library are DuckDuckGo's autoconsent (see
//! `assets/UPSTREAM.md`); a page only gets the rules it needs. The script is
//! one JavaScript expression: a promise of one word, read with [`Outcome`].
//! It never accepts, sends nothing and stops itself after 15 seconds.

#![forbid(unsafe_code)]

mod rules;

use url::Url;

/// What the person chose for cookie banners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Refuse,
    /// Only the block lists hide banners; no script runs.
    Hide,
    Off,
}

/// Which document of a page the script is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Main,
    Child,
}

/// What the script did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The banner was refused.
    Refused,
    /// Only the essential cookies were kept, or a notice without a choice
    /// was closed with its close button.
    Essential,
    /// The banner was hidden without an answer, because it only lets the
    /// person agree.
    Hidden,
    /// No banner was found, or its own frame answers for it.
    None,
    /// A banner was found but not answered in time.
    Failed,
}

impl Outcome {
    /// Reads the script's word. The page can forge it, so anything else is
    /// refused.
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "refused" => Self::Refused,
            "essential" => Self::Essential,
            "hidden" => Self::Hidden,
            "none" => Self::None,
            "failed" => Self::Failed,
            _ => return None,
        })
    }
}

/// The script for the document at `address`, or `None` when none has to run:
/// another mode, an address that is not http or https, or a child frame that
/// no rule names.
pub fn script_for(address: &str, frame: Frame, mode: Mode) -> Option<String> {
    if mode != Mode::Refuse {
        return None;
    }
    let url = Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    rules::package()?.script(&url, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: usize = 700 * 1024;

    fn script(address: &str, frame: Frame) -> String {
        script_for(address, frame, Mode::Refuse).expect("script")
    }

    #[test]
    fn a_site_rule_is_only_in_the_script_of_its_site() {
        let other = script("https://www.example.org/", Frame::Main);
        for (address, rule) in [
            ("https://www.wetter.com/", "zephium-wetter.com"),
            ("https://at.wetter.com/x?y=1", "zephium-wetter.com"),
            ("https://www.kicker.de/", "zephium-kicker.de"),
            ("https://www.ikea.com/de/de/", "zephium-ikea.com"),
            ("https://www.zr.ru/", "\"zr.ru\""),
        ] {
            assert!(script(address, Frame::Main).contains(rule), "{address}");
            assert!(!other.contains(rule), "{rule}");
        }
        for address in [
            "https://notwetter.com/",
            "https://example.org/?u=https://www.wetter.com/",
        ] {
            assert!(!script(address, Frame::Main).contains("zephium-wetter.com"));
        }
    }

    #[test]
    fn a_frame_rule_is_only_in_frames() {
        let address = "https://consent.pdf24.org/";
        assert!(script(address, Frame::Child).contains("\"pdf24\""));
        assert!(!script(address, Frame::Main).contains("\"pdf24\""));
        // A main rule never reaches a frame.
        assert!(script_for("https://www.wetter.com/", Frame::Child, Mode::Refuse).is_none());
    }

    #[test]
    fn a_frame_without_a_rule_gets_no_script() {
        assert!(script_for("https://ads.example.org/", Frame::Child, Mode::Refuse).is_none());
        let sourcepoint = "https://cdn.privacy-mgmt.com/index.html?message_id=1";
        assert!(script_for(sourcepoint, Frame::Child, Mode::Refuse).is_some());
        let plain = "https://cdn.privacy-mgmt.com/index.html";
        assert!(script_for(plain, Frame::Child, Mode::Refuse).is_none());
    }

    #[test]
    fn a_broken_or_foreign_address_gives_none() {
        for address in [
            "",
            "nonsense",
            "https://",
            "file:///C:/x.html",
            "about:blank",
            "data:text/html,x",
        ] {
            assert!(
                script_for(address, Frame::Main, Mode::Refuse).is_none(),
                "{address}"
            );
        }
    }

    #[test]
    fn only_refuse_gives_a_script() {
        for mode in [Mode::Hide, Mode::Off] {
            assert!(script_for("https://www.example.org/", Frame::Main, mode).is_none());
        }
    }

    #[test]
    fn the_script_holds_no_accept_action() {
        let script = script("https://www.ikea.com/", Frame::Main);
        for action in [
            "OptIn()",
            "optIn()",
            "acceptAll()",
            "acceptAllConsents",
            "AllowAll()",
            "handleAcceptAllClick",
            "respondAll(true)",
            "setConsentValue(true)",
            "submitAllCategories",
            "clickBanner(\"optin\")",
            "#onetrust-accept-btn-handler,#accept-recommended-btn-handler",
        ] {
            assert!(!script.contains(action), "{action}");
        }
        assert!(script.contains("autoAction: \"optOut\""));
        assert!(script.contains("heuristicMode: \"reject\""));
    }

    #[test]
    fn the_script_makes_no_network_call() {
        let script = script("https://www.example.org/", Frame::Main);
        for call in [
            "fetch(",
            "XMLHttpRequest",
            "sendBeacon",
            "WebSocket",
            "EventSource",
            "new Image",
            "import(",
            "chrome.webview",
        ] {
            assert!(!script.contains(call), "{call}");
        }
    }

    #[test]
    fn a_script_stays_small_and_complete() {
        for (address, frame) in [
            ("https://www.example.org/", Frame::Main),
            ("https://www.mediamarkt.de/", Frame::Main),
            ("https://www.zr.ru/", Frame::Main),
            ("https://consent.pdf24.org/", Frame::Child),
        ] {
            let script = script(address, frame);
            assert!(script.len() <= LIMIT, "{address}: {}", script.len());
            for marker in ["/*RULES*/", "/*OWN*/", "/*LIBRARY*/"] {
                assert!(!script.contains(marker));
            }
        }
    }

    #[test]
    fn only_the_five_words_are_read() {
        assert_eq!(Outcome::parse("refused"), Some(Outcome::Refused));
        assert_eq!(Outcome::parse("essential"), Some(Outcome::Essential));
        assert_eq!(Outcome::parse("hidden"), Some(Outcome::Hidden));
        assert_eq!(Outcome::parse("none"), Some(Outcome::None));
        assert_eq!(Outcome::parse("failed"), Some(Outcome::Failed));
        for word in ["", "Refused", "refused ", "accepted"] {
            assert_eq!(Outcome::parse(word), None);
        }
    }
}
