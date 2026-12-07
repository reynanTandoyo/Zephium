//! Whether an app tool may run now, decided in one pure function from live
//! state. The frame never decides: it only draws the card the service asks for
//! and sends Approve or Decline for a block that is waiting
//! (`docs/fork-ask-zephium.md`, D6 and D15).
//!
//! The rules run in this order, and the first that applies wins:
//!
//! | # | Case                                                      | Verdict                                             |
//! | - | --------------------------------------------------------- | --------------------------------------------------- |
//! | 1 | Source Mail and no accepted Mail notice                   | ask for the Mail notice, even for a read            |
//! | 2 | `Read`                                                    | run                                                 |
//! | 3 | `ReadPrivate`                                             | run if the source was allowed in this chat or the mode is `always_allow`, else ask once for the source |
//! | 4 | `Change`                                                  | run only in `always_allow` and an untainted chat, else ask |
//! | 5 | `Destructive`                                             | always ask                                          |
//! | 6 | `Outward`                                                 | ask, except `mail_send` with the send setting on, `always_allow` and an untainted chat |
//!
//! A chat is tainted once any tool returned Mail text in it; `always_allow`
//! then behaves as `always_ask` for changes and outward actions. A field that
//! cannot be read is given its strict value by the caller, so nothing here
//! loosens a rule.

use super::app_tools::{Risk, Source};

/// A chat's permission mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Mode {
    /// Ask before anything that is not a plain read.
    AlwaysAsk,
    /// Run reversible actions without asking (still asks for the rest).
    AlwaysAllow,
}

impl Mode {
    /// The mode named exactly `always_ask` or `always_allow`; nothing else
    /// (no other case, no empty text).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "always_ask" => Some(Self::AlwaysAsk),
            "always_allow" => Some(Self::AlwaysAllow),
            _ => None,
        }
    }

    /// The stored name of the mode.
    pub fn name(self) -> &'static str {
        match self {
            Self::AlwaysAsk => "always_ask",
            Self::AlwaysAllow => "always_allow",
        }
    }
}

/// Everything the decision reads, taken from live state at the moment of the
/// call.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    /// The chat's mode right now.
    pub mode: Mode,
    /// The tool's source.
    pub source: Source,
    /// The tool's risk class.
    pub risk: Risk,
    /// A tool returned Mail text in this chat at some point.
    pub tainted: bool,
    /// The person already allowed this source in this chat.
    pub source_allowed: bool,
    /// The person accepted the Mail notice for the AI app in use.
    pub mail_notice_accepted: bool,
    /// The `assist.auto_send_email` setting.
    pub auto_send_email: bool,
    /// The tool is `mail_send`.
    pub is_mail_send: bool,
}

/// What the person is asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Ask {
    /// To accept the Mail notice for the AI app.
    MailNotice,
    /// To allow reading a source of personal data in this chat.
    Source,
    /// To approve this one action.
    Action,
}

/// The decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Verdict {
    /// Run the tool now.
    Run,
    /// Wait for the person.
    Ask(Ask),
}

/// Decides whether a tool call runs or waits for the person.
pub fn decide(i: &Inputs) -> Verdict {
    if i.source == Source::Mail && !i.mail_notice_accepted {
        return Verdict::Ask(Ask::MailNotice);
    }
    let allow_all = i.mode == Mode::AlwaysAllow;
    match i.risk {
        Risk::Read => Verdict::Run,
        Risk::ReadPrivate => {
            if i.source_allowed || allow_all {
                Verdict::Run
            } else {
                Verdict::Ask(Ask::Source)
            }
        }
        Risk::Change => {
            if allow_all && !i.tainted {
                Verdict::Run
            } else {
                Verdict::Ask(Ask::Action)
            }
        }
        Risk::Destructive => Verdict::Ask(Ask::Action),
        Risk::Outward => {
            if i.is_mail_send && i.auto_send_email && allow_all && !i.tainted {
                Verdict::Run
            } else {
                Verdict::Ask(Ask::Action)
            }
        }
    }
}

/// A narrower per-session / per-site allow entry that can only permit a
/// specific `Change`-class tool for a matching `(tool, source, site)` when untainted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllowEntry {
    pub tool: String,
    pub source: Source,
    /// When `Some`, restricts the entry to that exact site/host.
    pub site: Option<String>,
}

impl AllowEntry {
    pub fn matches(&self, tool: &str, source: Source, site: Option<&str>) -> bool {
        if self.tool != tool || self.source != source {
            return false;
        }
        match (&self.site, site) {
            (Some(expected), Some(actual)) => expected.eq_ignore_ascii_case(actual),
            (Some(_), None) => false,
            (None, _) => true,
        }
    }
}

/// Evaluates `decide(i)` and applies per-session/per-site `allows` narrowing.
/// Allow entries never widen past `Risk::Change` (never `Destructive` or `Outward`)
/// and never override `tainted` or missing `mail_notice_accepted`.
pub fn decide_with_allows(
    i: &Inputs,
    tool: &str,
    site: Option<&str>,
    allows: &[AllowEntry],
) -> Verdict {
    let base = decide(i);
    if base != Verdict::Ask(Ask::Action) {
        return base;
    }
    if i.risk != Risk::Change || i.tainted {
        return base;
    }
    if allows
        .iter()
        .any(|entry| entry.matches(tool, i.source, site))
    {
        Verdict::Run
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: [Mode; 2] = [Mode::AlwaysAsk, Mode::AlwaysAllow];
    const RISKS: [Risk; 5] = [
        Risk::Read,
        Risk::ReadPrivate,
        Risk::Change,
        Risk::Destructive,
        Risk::Outward,
    ];

    fn inputs(mode: Mode, source: Source, risk: Risk) -> Inputs {
        Inputs {
            mode,
            source,
            risk,
            tainted: false,
            source_allowed: false,
            mail_notice_accepted: true,
            auto_send_email: false,
            is_mail_send: false,
        }
    }

    /// The expected verdict, written independently of `decide`: each case is
    /// spelled out from the design note's table rather than copied from it.
    fn expected(i: &Inputs) -> Verdict {
        let allow = matches!(i.mode, Mode::AlwaysAllow);
        let mail_blocked = matches!(i.source, Source::Mail) && !i.mail_notice_accepted;
        if mail_blocked {
            return Verdict::Ask(Ask::MailNotice);
        }
        match (i.risk, allow, i.tainted) {
            (Risk::Read, _, _) => Verdict::Run,
            (Risk::ReadPrivate, true, _) => Verdict::Run,
            (Risk::ReadPrivate, false, _) if i.source_allowed => Verdict::Run,
            (Risk::ReadPrivate, false, _) => Verdict::Ask(Ask::Source),
            (Risk::Change, true, false) => Verdict::Run,
            (Risk::Change, _, _) => Verdict::Ask(Ask::Action),
            (Risk::Destructive, _, _) => Verdict::Ask(Ask::Action),
            (Risk::Outward, true, false) if i.is_mail_send && i.auto_send_email => Verdict::Run,
            (Risk::Outward, _, _) => Verdict::Ask(Ask::Action),
        }
    }

    #[test]
    fn every_combination_matches_the_independent_table() {
        let flag = [false, true];
        let mut cases = 0;
        for source in [Source::Mail, Source::Calendar] {
            for mode in MODES {
                for risk in RISKS {
                    for tainted in flag {
                        for source_allowed in flag {
                            for mail_notice_accepted in flag {
                                for auto_send_email in flag {
                                    for is_mail_send in flag {
                                        let i = Inputs {
                                            mode,
                                            source,
                                            risk,
                                            tainted,
                                            source_allowed,
                                            mail_notice_accepted,
                                            auto_send_email,
                                            is_mail_send,
                                        };
                                        assert_eq!(decide(&i), expected(&i), "{i:?}");
                                        cases += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(cases, 2 * 2 * 5 * 2 * 2 * 2 * 2 * 2);
    }

    #[test]
    fn a_read_never_asks_except_for_the_mail_notice() {
        for mode in MODES {
            let calendar = inputs(mode, Source::Calendar, Risk::Read);
            assert_eq!(decide(&calendar), Verdict::Run);
            let mut mail = inputs(mode, Source::Mail, Risk::Read);
            assert_eq!(decide(&mail), Verdict::Run);
            mail.mail_notice_accepted = false;
            assert_eq!(decide(&mail), Verdict::Ask(Ask::MailNotice));
        }
    }

    #[test]
    fn the_mail_notice_is_asked_first_whatever_the_risk_or_mode() {
        for mode in MODES {
            for risk in RISKS {
                let mut i = inputs(mode, Source::Mail, risk);
                i.mail_notice_accepted = false;
                i.source_allowed = true;
                assert_eq!(
                    decide(&i),
                    Verdict::Ask(Ask::MailNotice),
                    "{mode:?} {risk:?}"
                );
            }
        }
    }

    #[test]
    fn a_destructive_tool_asks_in_both_modes() {
        for mode in MODES {
            let mut i = inputs(mode, Source::Calendar, Risk::Destructive);
            i.source_allowed = true;
            assert_eq!(decide(&i), Verdict::Ask(Ask::Action), "{mode:?}");
        }
    }

    #[test]
    fn an_outward_tool_asks_unless_it_is_an_untainted_mail_send_with_the_setting() {
        let mut send = inputs(Mode::AlwaysAllow, Source::Mail, Risk::Outward);
        send.is_mail_send = true;
        send.auto_send_email = true;
        assert_eq!(decide(&send), Verdict::Run);

        let mut tainted = send;
        tainted.tainted = true;
        assert_eq!(decide(&tainted), Verdict::Ask(Ask::Action));

        let mut asking = send;
        asking.mode = Mode::AlwaysAsk;
        assert_eq!(decide(&asking), Verdict::Ask(Ask::Action));

        let mut setting_off = send;
        setting_off.auto_send_email = false;
        assert_eq!(decide(&setting_off), Verdict::Ask(Ask::Action));

        // A different outward tool never rides on the send setting.
        let mut other = inputs(Mode::AlwaysAllow, Source::Calendar, Risk::Outward);
        other.auto_send_email = true;
        assert_eq!(decide(&other), Verdict::Ask(Ask::Action));
        let mut not_send = send;
        not_send.is_mail_send = false;
        assert_eq!(decide(&not_send), Verdict::Ask(Ask::Action));

        // Without the Mail notice even a permitted send waits for it.
        let mut unnoticed = send;
        unnoticed.mail_notice_accepted = false;
        assert_eq!(decide(&unnoticed), Verdict::Ask(Ask::MailNotice));
    }

    #[test]
    fn a_tainted_chat_asks_before_every_change() {
        let mut i = inputs(Mode::AlwaysAllow, Source::Calendar, Risk::Change);
        assert_eq!(decide(&i), Verdict::Run);
        i.tainted = true;
        assert_eq!(decide(&i), Verdict::Ask(Ask::Action));
        let ask = inputs(Mode::AlwaysAsk, Source::Calendar, Risk::Change);
        assert_eq!(decide(&ask), Verdict::Ask(Ask::Action));
    }

    #[test]
    fn a_private_read_asks_once_per_source_in_always_ask() {
        let mut i = inputs(Mode::AlwaysAsk, Source::Notes, Risk::ReadPrivate);
        assert_eq!(decide(&i), Verdict::Ask(Ask::Source));
        i.source_allowed = true;
        assert_eq!(decide(&i), Verdict::Run);
        // Taint does not stop reads: it only tightens changes and sends.
        i.tainted = true;
        assert_eq!(decide(&i), Verdict::Run);
        let allow = inputs(Mode::AlwaysAllow, Source::Notes, Risk::ReadPrivate);
        assert_eq!(decide(&allow), Verdict::Run);
    }

    #[test]
    fn mode_names_are_exact() {
        assert_eq!(Mode::from_name("always_ask"), Some(Mode::AlwaysAsk));
        assert_eq!(Mode::from_name("always_allow"), Some(Mode::AlwaysAllow));
        for bad in [
            "Always_Allow",
            "ALWAYS_ASK",
            "",
            "allow",
            "always_allow ",
            "ask",
        ] {
            assert_eq!(Mode::from_name(bad), None, "{bad:?}");
        }
        for mode in MODES {
            assert_eq!(Mode::from_name(mode.name()), Some(mode));
        }
    }

    #[test]
    fn allow_entries_narrow_change_only_and_never_widen_or_override_taint() {
        let allows = [AllowEntry {
            tool: "bookmark_add".into(),
            source: Source::Bookmarks,
            site: Some("example.com".into()),
        }];

        // Matching untainted Change tool on the exact site runs in AlwaysAsk.
        let change = inputs(Mode::AlwaysAsk, Source::Bookmarks, Risk::Change);
        assert_eq!(
            decide_with_allows(&change, "bookmark_add", Some("example.com"), &allows),
            Verdict::Run
        );

        // Wrong site or wrong tool stays Ask(Action).
        assert_eq!(
            decide_with_allows(&change, "bookmark_add", Some("other.com"), &allows),
            Verdict::Ask(Ask::Action)
        );
        assert_eq!(
            decide_with_allows(&change, "bookmark_add", None, &allows),
            Verdict::Ask(Ask::Action)
        );
        assert_eq!(
            decide_with_allows(&change, "settings_change", Some("example.com"), &allows),
            Verdict::Ask(Ask::Action)
        );

        // Tainted chat is never widened by allow entries.
        let mut tainted = change;
        tainted.tainted = true;
        assert_eq!(
            decide_with_allows(&tainted, "bookmark_add", Some("example.com"), &allows),
            Verdict::Ask(Ask::Action)
        );

        // Destructive and Outward are NEVER widened even if named in an AllowEntry.
        let wide = [AllowEntry {
            tool: "danger_tool".into(),
            source: Source::Browser,
            site: None,
        }];
        let destructive = inputs(Mode::AlwaysAllow, Source::Browser, Risk::Destructive);
        assert_eq!(
            decide_with_allows(&destructive, "danger_tool", Some("example.com"), &wide),
            Verdict::Ask(Ask::Action)
        );
        let outward = inputs(Mode::AlwaysAllow, Source::Browser, Risk::Outward);
        assert_eq!(
            decide_with_allows(&outward, "danger_tool", Some("example.com"), &wide),
            Verdict::Ask(Ask::Action)
        );
    }
}
