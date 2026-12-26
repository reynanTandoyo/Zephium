//! Fork (T-1249): a page's right-click menu in Zephium's own look. The
//! runtime's finished menu, its own rows, Zephium's and an extension's, is
//! handed to the interface as bounded data and held open until a row is
//! chosen by its number; the runtime then runs it as if it had been clicked in
//! its own menu. When nobody takes the menu, the runtime's opens after all.

use std::sync::Arc;

/// Most rows of one menu, submenus included. A longer one stays native, so no
/// row is ever left out.
pub const MAX_ROWS: usize = 240;
pub const MAX_DEPTH: u8 = 3;
const MAX_LABEL_CHARS: usize = 200;
/// Largest file of one row's icon.
pub const MAX_ICON_BYTES: usize = 48 * 1_024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageMenuRowKind {
    Command,
    Check,
    Radio,
    Separator,
    Submenu,
}

/// One row. A submenu's rows follow it, one `depth` further in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PageMenuRow {
    pub depth: u8,
    pub kind: PageMenuRowKind,
    /// The runtime's own name for it, the id of one of Zephium's commands, or
    /// `glance`. Never page text.
    pub name: String,
    /// What it says. May quote the page or an extension: shown as text only.
    pub label: String,
    /// Its keys, as the runtime writes them.
    pub hint: Option<String>,
    pub enabled: bool,
    pub checked: bool,
    /// `data:image/png;base64,...`, an extension's mark.
    pub icon: Option<String>,
}

/// A menu asked for at a point of the window, in its logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct PageMenu {
    pub menu: u32,
    pub x: f64,
    pub y: f64,
    pub rows: Vec<PageMenuRow>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageMenuAnswer {
    /// The interface shows it.
    Taken,
    /// The row with this number was chosen.
    Row(u16),
    /// Nothing was chosen; `back` gives the page the keyboard again.
    Closed { back: bool },
    /// The time to take it is over.
    Late,
}

pub type PageMenuCallback = Arc<dyn Fn(PageMenu) + Send + Sync>;

/// A native label as plain text: `&Back` is "Back", `&&` a real ampersand, and
/// the key some languages append, `戻る(&B)`, goes.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn plain_label(label: &str) -> String {
    let label = label.split('\t').next().unwrap_or_default();
    let label = match label.rfind("(&") {
        Some(at) if label[at..].chars().count() == 4 && label.ends_with(')') => &label[..at],
        _ => label,
    };
    let mut out = String::new();
    let mut chars = label.chars().filter(|c| !c.is_control()).peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
        } else if chars.peek() == Some(&'&') {
            out.push('&');
            chars.next();
        }
    }
    let out = out.trim();
    if out.chars().count() <= MAX_LABEL_CHARS {
        return out.to_owned();
    }
    let mut cut: String = out.chars().take(MAX_LABEL_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// Only a PNG is passed on; anything else has no icon.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn icon_address(file: &[u8]) -> Option<String> {
    use base64::Engine as _;
    (file.len() <= MAX_ICON_BYTES && file.starts_with(b"\x89PNG\r\n\x1a\n")).then(|| {
        let text = base64::engine::general_purpose::STANDARD.encode(file);
        format!("data:image/png;base64,{text}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_labels_lose_their_key_marks_and_nothing_else() {
        for (label, plain) in [
            ("&Back", "Back"),
            ("Save &as", "Save as"),
            (
                "Search for \u{201c}a && b\u{201d}",
                "Search for \u{201c}a & b\u{201d}",
            ),
            ("戻る(&B)", "戻る"),
            ("Print…\tCtrl+P", "Print…"),
            ("Tom (&) Jerry", "Tom () Jerry"),
            ("a\u{0}b\n", "ab"),
            ("", ""),
        ] {
            assert_eq!(plain_label(label), plain, "{label}");
        }
        let long = plain_label(&"x".repeat(900));
        assert_eq!(long.chars().count(), MAX_LABEL_CHARS);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn an_icon_is_a_small_png_or_none() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        assert!(icon_address(&png).is_some_and(|a| a.starts_with("data:image/png;base64,")));
        png.resize(MAX_ICON_BYTES + 1, 0);
        assert_eq!(icon_address(&png), None);
        assert_eq!(icon_address(b"<svg onload=alert(1)>"), None);
    }
}
