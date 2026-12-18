//! Access rules for outside AI apps (T-989): one pure function that says whether
//! a tool call runs, asks the person first, or is refused.
//!
//! The first matching rule wins:
//!
//! | # | Condition                                          | Verdict                                   |
//! | - | -------------------------------------------------- | ----------------------------------------- |
//! | 1 | the feature is off, or Stop all was pressed        | refused `off`                             |
//! | 2 | a private window is in front                       | refused `private_window`                  |
//! | 3 | the area right is Off                              | refused `not_allowed`                     |
//! | 4 | risk Read or ReadPrivate                           | runs                                      |
//! | 5 | risk Change, right Read and change                 | runs                                      |
//! | 6 | risk Change, right Read                            | refused `changes_not_allowed`             |
//! | 7 | risk Destructive or Outward, right Read and change | asks the person (never automatic)         |
//! | 8 | risk Destructive or Outward, right Read            | refused `changes_not_allowed`             |
//!
//! `visible` decides which tools `tools/list` shows for a right: Off shows
//! nothing, Read shows only the read tools, Read and change shows all.

/// A part of Zephium the person can allow per connected app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    Mail,
    Calendar,
    Browse,
}

impl Area {
    pub fn as_str(self) -> &'static str {
        match self {
            Area::Mail => "mail",
            Area::Calendar => "calendar",
            Area::Browse => "browse",
        }
    }
}

/// What the person allowed an app to do in one area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Right {
    Off,
    Read,
    Change,
}

impl Right {
    pub fn as_str(self) -> &'static str {
        match self {
            Right::Off => "off",
            Right::Read => "read",
            Right::Change => "change",
        }
    }
}

/// How dangerous one tool is (same classes as the Ask Zephium tool layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Risk {
    Read,
    ReadPrivate,
    Change,
    Destructive,
    Outward,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Read => "read",
            Risk::ReadPrivate => "read_private",
            Risk::Change => "change",
            Risk::Destructive => "destructive",
            Risk::Outward => "outward",
        }
    }
}

/// Everything `decide` needs to know about one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inputs {
    /// The "AI access" switch.
    pub enabled: bool,
    /// Stop all was pressed.
    pub stopped: bool,
    /// A private window is in front.
    pub private_in_front: bool,
    /// The app's right in the tool's area.
    pub right: Right,
    pub risk: Risk,
}

/// Why a call is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refusal {
    Off,
    PrivateWindow,
    NotAllowed,
    ChangesNotAllowed,
}

impl Refusal {
    /// Closed code for the activity list and diagnostics.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Off => "off",
            Refusal::PrivateWindow => "private_window",
            Refusal::NotAllowed => "not_allowed",
            Refusal::ChangesNotAllowed => "changes_not_allowed",
        }
    }

    /// Closed English sentence shown to the AI app.
    pub fn message(self) -> &'static str {
        match self {
            Refusal::Off => "Zephium is not letting AI apps in right now.",
            Refusal::PrivateWindow => "A private window is open, so Zephium refuses this call.",
            Refusal::NotAllowed => {
                "The person has not allowed this app to use this part of Zephium."
            }
            Refusal::ChangesNotAllowed => {
                "The person has allowed this app to read only, not to change anything."
            }
        }
    }
}

/// The answer of `decide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Run the tool now.
    Run,
    /// Show the person a preview and run only after they approve.
    Ask,
    Refuse(Refusal),
}

/// Applies the rule table in the module doc, first match wins.
pub fn decide(inputs: &Inputs) -> Verdict {
    if !inputs.enabled || inputs.stopped {
        return Verdict::Refuse(Refusal::Off);
    }
    if inputs.private_in_front {
        return Verdict::Refuse(Refusal::PrivateWindow);
    }
    if inputs.right == Right::Off {
        return Verdict::Refuse(Refusal::NotAllowed);
    }
    match inputs.risk {
        Risk::Read | Risk::ReadPrivate => Verdict::Run,
        Risk::Change => {
            if inputs.right == Right::Change {
                Verdict::Run
            } else {
                Verdict::Refuse(Refusal::ChangesNotAllowed)
            }
        }
        Risk::Destructive | Risk::Outward => {
            if inputs.right == Right::Change {
                Verdict::Ask
            } else {
                Verdict::Refuse(Refusal::ChangesNotAllowed)
            }
        }
    }
}

/// Whether `tools/list` shows a tool of this risk to an app with this right.
pub fn visible(right: Right, risk: Risk) -> bool {
    match right {
        Right::Off => false,
        Right::Read => matches!(risk, Risk::Read | Risk::ReadPrivate),
        Right::Change => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHTS: [Right; 3] = [Right::Off, Right::Read, Right::Change];
    const RISKS: [Risk; 5] = [
        Risk::Read,
        Risk::ReadPrivate,
        Risk::Change,
        Risk::Destructive,
        Risk::Outward,
    ];

    /// The table written by hand, in a different shape than `decide`.
    fn expected(enabled: bool, stopped: bool, private: bool, right: Right, risk: Risk) -> Verdict {
        use Refusal::*;
        use Verdict::*;
        if !enabled || stopped {
            return Refuse(Off);
        }
        if private {
            return Refuse(PrivateWindow);
        }
        match (right, risk) {
            (Right::Off, _) => Refuse(NotAllowed),
            (Right::Read, Risk::Read) => Run,
            (Right::Read, Risk::ReadPrivate) => Run,
            (Right::Read, Risk::Change) => Refuse(ChangesNotAllowed),
            (Right::Read, Risk::Destructive) => Refuse(ChangesNotAllowed),
            (Right::Read, Risk::Outward) => Refuse(ChangesNotAllowed),
            (Right::Change, Risk::Read) => Run,
            (Right::Change, Risk::ReadPrivate) => Run,
            (Right::Change, Risk::Change) => Run,
            (Right::Change, Risk::Destructive) => Ask,
            (Right::Change, Risk::Outward) => Ask,
        }
    }

    #[test]
    fn decide_matches_the_hand_table_for_every_combination() {
        let mut count = 0;
        for enabled in [false, true] {
            for stopped in [false, true] {
                for private_in_front in [false, true] {
                    for right in RIGHTS {
                        for risk in RISKS {
                            let got = decide(&Inputs {
                                enabled,
                                stopped,
                                private_in_front,
                                right,
                                risk,
                            });
                            assert_eq!(
                                got,
                                expected(enabled, stopped, private_in_front, right, risk),
                                "enabled={enabled} stopped={stopped} private={private_in_front} \
                                 right={right:?} risk={risk:?}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 120);
    }

    #[test]
    fn outward_and_destructive_never_run_without_asking() {
        for enabled in [false, true] {
            for stopped in [false, true] {
                for private_in_front in [false, true] {
                    for right in RIGHTS {
                        for risk in [Risk::Destructive, Risk::Outward] {
                            let got = decide(&Inputs {
                                enabled,
                                stopped,
                                private_in_front,
                                right,
                                risk,
                            });
                            assert_ne!(got, Verdict::Run);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn visible_table() {
        for risk in RISKS {
            assert!(!visible(Right::Off, risk));
            assert!(visible(Right::Change, risk));
        }
        assert!(visible(Right::Read, Risk::Read));
        assert!(visible(Right::Read, Risk::ReadPrivate));
        assert!(!visible(Right::Read, Risk::Change));
        assert!(!visible(Right::Read, Risk::Destructive));
        assert!(!visible(Right::Read, Risk::Outward));
    }

    #[test]
    fn codes_and_names_are_closed() {
        assert_eq!(Area::Mail.as_str(), "mail");
        assert_eq!(Area::Calendar.as_str(), "calendar");
        assert_eq!(Area::Browse.as_str(), "browse");
        assert_eq!(Risk::ReadPrivate.as_str(), "read_private");
        assert_eq!(Risk::Outward.as_str(), "outward");
        assert_eq!(Refusal::Off.code(), "off");
        assert_eq!(Refusal::PrivateWindow.code(), "private_window");
        assert_eq!(Refusal::NotAllowed.code(), "not_allowed");
        assert_eq!(Refusal::ChangesNotAllowed.code(), "changes_not_allowed");
        for r in [
            Refusal::Off,
            Refusal::PrivateWindow,
            Refusal::NotAllowed,
            Refusal::ChangesNotAllowed,
        ] {
            assert!(r.message().ends_with('.'));
        }
    }
}
