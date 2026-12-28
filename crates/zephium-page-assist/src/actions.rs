//! Light page steps the model may ask for, through the `act` tool. The
//! grammar is closed: a verb, a passage reference and, for typing,
//! choosing, setting and keys, a value. What each step may do is decided later by Rust from
//! the live control, never from these words.
use crate::refs::{self, Ref};

/// Most steps one call may run.
pub const MAX_STEPS: usize = 8;
/// Longest value a step may type or choose, in characters.
pub const MAX_VALUE_CHARS: usize = 256;

/// Longest a read may wait for a late page, in seconds.
pub const MAX_WAIT_SECONDS: u64 = 15;

/// What a read of a page that loads late waits for: a text, or a time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wait {
    /// The read ends as soon as the page shows this.
    text: Option<String>,
    /// The longest the wait takes, or the whole wait without a text.
    pub seconds: u64,
}

impl Wait {
    /// A wait from a tool call's fields; a text alone waits the longest time.
    pub fn new(text: Option<&str>, seconds: Option<u64>) -> Option<Self> {
        let text = match text {
            Some(text) if text.chars().count() > MAX_VALUE_CHARS => return None,
            Some(text) if text.chars().any(char::is_control) => return None,
            Some(text) => Some(plain(text)).filter(|text| !text.is_empty()),
            None => None,
        };
        let seconds = match seconds {
            Some(seconds) => seconds,
            None => {
                text.as_ref()?;
                MAX_WAIT_SECONDS
            }
        };
        (1..=MAX_WAIT_SECONDS)
            .contains(&seconds)
            .then_some(Self { text, seconds })
    }

    /// Whether the wait is for a text and not only a time.
    pub const fn has_text(&self) -> bool {
        self.text.is_some()
    }

    /// Whether one of `lines` shows the text, whatever its case and spacing.
    pub fn found<'a>(&self, mut lines: impl Iterator<Item = &'a str>) -> bool {
        self.text
            .as_ref()
            .is_some_and(|text| lines.any(|line| plain(line).contains(text.as_str())))
    }
}

fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What a step does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verb {
    /// Press a button or link.
    Click,
    /// Type into a field.
    Fill,
    /// Choose an option.
    Select,
    /// Tick a checkbox.
    Check,
    /// Untick a checkbox.
    Uncheck,
    /// Bring a passage into view.
    Scroll,
    /// Open a collapsed section.
    Expand,
    /// Follow a link on the same site.
    Open,
    /// Press Return in a field, as a search box asks.
    Submit,
    /// Press one key of [`Key`]; the step's value is its name. Return is
    /// never here: it is [`Verb::Submit`], so it always counts as a submit.
    Press,
}

/// The keys a step may press beside Return. None of them types or deletes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    /// Escape.
    Escape,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home.
    Home,
    /// End.
    End,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
}

impl Key {
    /// Every key.
    pub const ALL: [Self; 9] = [
        Self::Escape,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
    ];

    /// Its one name in a tool call.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Escape => "escape",
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
            Self::Home => "home",
            Self::End => "end",
            Self::PageUp => "page_up",
            Self::PageDown => "page_down",
        }
    }

    /// The key a tool call names.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == name)
    }
}

/// The step the key `name` is: a submit for Return, else a press and the
/// key's name.
pub fn press(name: &str) -> Option<(Verb, Option<&'static str>)> {
    if name == "enter" {
        return Some((Verb::Submit, None));
    }
    Key::parse(name).map(|key| (Verb::Press, Some(key.name())))
}

/// Whether `value` is what a date, time or number field takes: `2027-01-15`,
/// `2027-01`, `09:30`, `2027-01-15T09:30` or a plain number.
fn settable(value: &str) -> bool {
    let shape: String = value
        .chars()
        .map(|c| if c.is_ascii_digit() { '9' } else { c })
        .collect();
    matches!(
        shape.as_str(),
        "9999-99-99" | "9999-99" | "99:99" | "9999-99-99T99:99"
    ) || (value
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | '.'))
        && value.parse::<f64>().is_ok())
}

impl Verb {
    /// The verb a tool call names.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "click" => Self::Click,
            // Setting a date or number is typing it, under the same rules.
            "fill" | "type" | "set" => Self::Fill,
            "select" | "choose" => Self::Select,
            "check" => Self::Check,
            "uncheck" => Self::Uncheck,
            "scroll" => Self::Scroll,
            "expand" => Self::Expand,
            "open" => Self::Open,
            "submit" | "enter" | "return" => Self::Submit,
            "press" => Self::Press,
            _ => return None,
        })
    }
}

/// Where a scroll goes when it names no passage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// One screen up.
    Up,
    /// One screen down.
    Down,
}

/// One asked-for step.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Step {
    /// What it does.
    pub verb: Verb,
    /// The passage it acts on.
    pub target: Option<Ref>,
    /// A page scroll with no passage.
    pub direction: Option<Direction>,
    /// What to type or choose.
    pub value: Option<String>,
}

/// One step from a tool call's fields; anything outside the grammar is none.
pub fn step(verb: &str, target: Option<&str>, value: Option<&str>) -> Option<Step> {
    let set = verb.trim().eq_ignore_ascii_case("set");
    let mut verb = Verb::parse(verb)?;
    let mut value = value.filter(|value| !value.is_empty());
    if let Some(value) = value {
        if value.chars().any(char::is_control) || value.chars().count() > MAX_VALUE_CHARS {
            return None;
        }
    }
    if set && !value.is_some_and(settable) {
        return None;
    }
    if verb == Verb::Press {
        (verb, value) = press(value?)?;
    }
    if verb == Verb::Scroll {
        let direction = match target.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
            Some("up") => Some(Direction::Up),
            Some("down") | None => Some(Direction::Down),
            _ => None,
        };
        if direction.is_some() {
            return Some(Step {
                verb,
                target: None,
                direction,
                value: None,
            });
        }
    }
    let target = refs::parse(target?)?;
    let value = match verb {
        Verb::Fill | Verb::Select | Verb::Press => Some(value?.to_owned()),
        _ if value.is_none() => None,
        _ => return None,
    };
    Some(Step {
        verb,
        target: Some(target),
        direction: None,
        value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(passage: u16) -> Option<Ref> {
        Some(Ref { read: 0, passage })
    }

    #[test]
    fn a_wait_takes_a_text_or_a_time() {
        let text = Wait::new(Some(" Order  READY "), None).unwrap();
        assert_eq!(text.seconds, MAX_WAIT_SECONDS);
        assert!(text.has_text());
        assert!(text.found(["Loading", "Your order\nready now"].into_iter()));
        assert!(!text.found(["Order", "ready"].into_iter()));
        let time = Wait::new(None, Some(3)).unwrap();
        assert!(!time.has_text() && !time.found(["3"].into_iter()));
        let long = "a".repeat(MAX_VALUE_CHARS + 1);
        for (text, seconds) in [
            (None, None),
            (Some("  "), None),
            (Some(long.as_str()), None),
            (Some("a\u{7}"), None),
            (None, Some(0)),
            (None, Some(16)),
            (Some("x"), Some(16)),
        ] {
            assert_eq!(Wait::new(text, seconds), None, "{text:?} {seconds:?}");
        }
    }

    #[test]
    fn the_grammar_is_closed() {
        let fill = step("fill", Some("a3"), Some("Ada Lovelace")).unwrap();
        assert_eq!(
            (fill.verb, fill.target, fill.value.as_deref()),
            (Verb::Fill, at(3), Some("Ada Lovelace"))
        );
        assert_eq!(step("Click", Some("@a12"), None).unwrap().verb, Verb::Click);
        let down = step("scroll", None, None).unwrap();
        assert_eq!((down.target, down.direction), (None, Some(Direction::Down)));
        assert_eq!(
            step("scroll", Some("up"), None).unwrap().direction,
            Some(Direction::Up)
        );
        assert_eq!(
            step("scroll", Some("b7"), None).unwrap().target,
            Some(Ref {
                read: 1,
                passage: 7
            })
        );
        for (verb, target, value) in [
            ("click", None, None),
            ("click", Some("a0"), None),
            ("click", Some("#submit"), None),
            ("click", Some("a5"), Some("now")),
            ("fill", Some("a3"), None),
            ("fill", Some("a3"), Some("line\nbreak")),
            ("navigate", Some("https://evil.example"), None),
            ("eval", Some("a1"), None),
            ("delete", Some("a1"), None),
            ("press", Some("a1"), None),
            ("press", None, Some("escape")),
            ("press", Some("a1"), Some("Delete")),
            ("press", Some("a1"), Some("ctrl+a")),
            ("press", Some("a1"), Some("a")),
            ("set", Some("a1"), None),
            ("set", Some("a1"), Some("tomorrow")),
            ("set", Some("a1"), Some("2027-1-5")),
            ("set", Some("a1"), Some("inf")),
            ("hover", Some("a1"), None),
            ("drag", Some("a1"), Some("a2")),
        ] {
            assert_eq!(
                step(verb, target, value),
                None,
                "{verb} {target:?} {value:?}"
            );
        }
        for key in Key::ALL {
            let pressed = step("press", Some("a4"), Some(key.name())).unwrap();
            assert_eq!(
                (pressed.verb, pressed.value.as_deref()),
                (Verb::Press, Some(key.name()))
            );
        }
        // Return is a submit, whatever the call names it.
        assert_eq!(
            step("press", Some("a4"), Some("enter")),
            step("submit", Some("a4"), None)
        );
        for value in [
            "2027-01-15",
            "2027-01",
            "09:30",
            "2027-01-15T09:30",
            "-2.5",
            "70",
        ] {
            assert_eq!(
                step("set", Some("a4"), Some(value)),
                step("fill", Some("a4"), Some(value)),
                "{value}"
            );
        }
        let long = "a".repeat(MAX_VALUE_CHARS + 1);
        assert_eq!(step("fill", Some("a1"), Some(&long)), None);
    }
}
