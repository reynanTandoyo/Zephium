//! The float card (T-1114): a small card, first the QR code, that floats in a
//! native window of its own over the visible web page. Web pages are native
//! views above the frame, so the frame cannot draw over one; this window can.
//!
//! This module holds what is pure and shared by every platform: the window's
//! label and event, the typed request the frame sends and Rust re-checks, and
//! the small state model that keeps one card current and ignores answers about
//! a card that has been replaced. Where the card goes is `geometry`. The
//! window itself, its IPC commands and the macOS adapter build on this.
// T-1118 builds the window and the commands that use these items and then
// removes this allow; until then only the tests reach them.
#![cfg_attr(not(test), allow(dead_code))]

use serde::{Deserialize, Serialize};
use tauri::Url;

use crate::{MAX_NAVIGATION_INPUT_BYTES, MAX_WINDOW_COORDINATE};

pub(crate) mod geometry;
#[cfg(target_os = "macos")]
pub(crate) mod macos;

/// The label of the one float window. Caller policies admit this label alone.
pub(crate) const FLOAT_LABEL: &str = "float";
/// Rust tells the float window which card to show with this event.
pub(crate) const EVENT_FLOAT_CARD: &str = "zephium:float-card";

/// The smallest and largest card the window takes, in logical pixels. The
/// float page measures its card and reports the size; anything outside these
/// bounds is pulled back in so a page cannot ask for a window that covers the
/// screen or one too small to see.
pub(crate) const MIN_CARD_WIDTH: f64 = 120.0;
pub(crate) const MIN_CARD_HEIGHT: f64 = 120.0;
pub(crate) const MAX_CARD_WIDTH: f64 = 640.0;
pub(crate) const MAX_CARD_HEIGHT: f64 = 720.0;

/// What the float window shows. Only the kinds listed here exist, so the
/// frame cannot ask the window to render arbitrary content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FloatCardV1 {
    /// A QR code for an address.
    Qr { url: String },
}

impl FloatCardV1 {
    /// Whether the request may be shown. Rust re-checks everything the frame
    /// sent: the address must be a plain `http` or `https` address with a
    /// host, no longer than a navigation input and free of control characters
    /// and surrounding blanks, so the QR code encodes exactly what was parsed.
    pub(crate) fn admitted(&self) -> bool {
        match self {
            Self::Qr { url } => qr_url_admitted(url),
        }
    }
}

fn qr_url_admitted(raw: &str) -> bool {
    if raw.is_empty()
        || raw.len() > MAX_NAVIGATION_INPUT_BYTES
        || raw.chars().any(char::is_control)
        || raw.trim() != raw
    {
        return false;
    }
    match Url::parse(raw) {
        Ok(url) => matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
        Err(_) => false,
    }
}

/// Where the card floats. `Page` centres it over the visible page; `Rect`
/// centres it over a rectangle of the main window's page area, in logical
/// pixels from the window's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum FloatAnchorV1 {
    Page,
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl FloatAnchorV1 {
    /// Whether the numbers are usable: finite, within the window coordinate
    /// ceiling and not negative in size.
    pub(crate) fn admitted(&self) -> bool {
        match *self {
            Self::Page => true,
            Self::Rect {
                x,
                y,
                width,
                height,
            } => {
                [x, y, width, height]
                    .iter()
                    .all(|value| value.is_finite() && value.abs() <= MAX_WINDOW_COORDINATE)
                    && width >= 0.0
                    && height >= 0.0
            }
        }
    }

    /// The region the card centres over, or `None` for the whole window.
    pub(crate) fn region(&self) -> Option<geometry::Rect> {
        match *self {
            Self::Page => None,
            Self::Rect {
                x,
                y,
                width,
                height,
            } => Some(geometry::Rect {
                x,
                y,
                width,
                height,
            }),
        }
    }
}

/// What the float window is told: the card to show now, or none, and the
/// generation of that answer. The window echoes the generation back when it
/// reports a size, so a report about a replaced card is recognised.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub(crate) struct FloatCardStateV1 {
    #[specta(type = f64)]
    pub(crate) generation: u64,
    pub(crate) card: Option<FloatCardV1>,
}

/// Pulls a reported card size into the bounds the window takes. A size that
/// is not a number gives the smallest card rather than none.
pub(crate) fn clamp_card_size(width: f64, height: f64) -> (f64, f64) {
    let pull = |value: f64, min: f64, max: f64| {
        if value.is_finite() {
            value.clamp(min, max)
        } else {
            min
        }
    };
    (
        pull(width, MIN_CARD_WIDTH, MAX_CARD_WIDTH),
        pull(height, MIN_CARD_HEIGHT, MAX_CARD_HEIGHT),
    )
}

/// The one card the window shows, which generation of it is current and
/// whether the window is on screen. Every change that opens or removes a card
/// starts a new generation; a size report or a close that names an older
/// generation is ignored, so a late answer about a replaced card never moves,
/// shows or closes the card that replaced it.
#[derive(Debug, Default)]
pub(crate) struct Model {
    generation: u64,
    card: Option<FloatCardV1>,
    shown: bool,
}

impl Model {
    /// Takes a card to show and returns the generation that now names it, or
    /// `None` when the request is not admitted. The window is not shown until
    /// it reports its size for that generation.
    pub(crate) fn open(&mut self, card: FloatCardV1) -> Option<u64> {
        if !card.admitted() {
            return None;
        }
        self.generation = self.generation.saturating_add(1);
        self.card = Some(card);
        self.shown = false;
        Some(self.generation)
    }

    /// Removes the card whatever it is. Returns whether one was there.
    pub(crate) fn close(&mut self) -> bool {
        let had = self.card.is_some() || self.shown;
        if had {
            self.generation = self.generation.saturating_add(1);
        }
        self.card = None;
        self.shown = false;
        had
    }

    /// Removes the card only if `generation` still names it. Returns whether
    /// it was removed; an older generation changes nothing.
    pub(crate) fn close_generation(&mut self, generation: u64) -> bool {
        self.is_current(generation) && self.close()
    }

    /// Records that the window is on screen with the card of `generation`.
    /// Returns whether the report was current and a card was waiting.
    pub(crate) fn mark_shown(&mut self, generation: u64) -> bool {
        if !self.is_current(generation) || self.card.is_none() {
            return false;
        }
        self.shown = true;
        true
    }

    /// Whether `generation` is the answer the window is working on now.
    pub(crate) fn is_current(&self, generation: u64) -> bool {
        generation == self.generation
    }

    pub(crate) fn shown(&self) -> bool {
        self.shown
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// The state to give the float window.
    pub(crate) fn state(&self) -> FloatCardStateV1 {
        FloatCardStateV1 {
            generation: self.generation,
            card: self.card.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qr(url: &str) -> FloatCardV1 {
        FloatCardV1::Qr { url: url.into() }
    }

    #[test]
    fn plain_web_addresses_are_admitted() {
        for url in [
            "https://example.com/",
            "http://example.com/a?b=c#d",
            "https://example.com:8443/path",
            "https://user@example.com/",
            "http://127.0.0.1:3000/",
            "https://[::1]/",
            "https://bücher.example/",
        ] {
            assert!(qr(url).admitted(), "{url}");
        }
    }

    #[test]
    fn addresses_that_do_not_parse_are_refused() {
        for url in [
            "",
            "   ",
            "example.com",
            "https://",
            "https:// example.com/",
            "https://exa mple.com/",
            "://example.com",
            "not a url",
        ] {
            assert!(!qr(url).admitted(), "{url:?}");
        }
    }

    #[test]
    fn addresses_that_are_not_http_are_refused() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<p>hi</p>",
            "ftp://example.com/",
            "about:blank",
            "mailto:a@example.com",
            "blob:https://example.com/1",
            "zephium://settings",
            "tauri://localhost/",
            "chrome://settings",
        ] {
            assert!(!qr(url).admitted(), "{url}");
        }
    }

    #[test]
    fn blanks_and_control_characters_are_refused() {
        for url in [
            " https://example.com/",
            "https://example.com/ ",
            "https://example.com/\n",
            "https://exam\tple.com/",
            "https://example.com/\u{0}",
            "https://example.com/\u{7f}",
        ] {
            assert!(!qr(url).admitted(), "{url:?}");
        }
    }

    #[test]
    fn an_oversized_address_is_refused_at_the_ceiling() {
        let prefix = "https://example.com/";
        let at_limit = format!(
            "{prefix}{}",
            "a".repeat(MAX_NAVIGATION_INPUT_BYTES - prefix.len())
        );
        assert_eq!(at_limit.len(), MAX_NAVIGATION_INPUT_BYTES);
        assert!(qr(&at_limit).admitted());
        assert!(!qr(&format!("{at_limit}a")).admitted());
        assert!(!qr(&format!("{prefix}{}", "a".repeat(1 << 20))).admitted());
    }

    #[test]
    fn the_wire_shape_is_a_tagged_object() {
        let card: FloatCardV1 =
            serde_json::from_str(r#"{"kind":"qr","url":"https://example.com/"}"#).unwrap();
        assert_eq!(card, qr("https://example.com/"));
        assert_eq!(
            serde_json::to_string(&card).unwrap(),
            r#"{"kind":"qr","url":"https://example.com/"}"#
        );
        assert!(serde_json::from_str::<FloatCardV1>(r#"{"kind":"script","url":"x"}"#).is_err());
        assert!(serde_json::from_str::<FloatCardV1>(r#"{"kind":"qr"}"#).is_err());

        let page: FloatAnchorV1 = serde_json::from_str(r#"{"type":"page"}"#).unwrap();
        assert_eq!(page, FloatAnchorV1::Page);
        let rect: FloatAnchorV1 =
            serde_json::from_str(r#"{"type":"rect","x":1,"y":2,"width":3,"height":4}"#).unwrap();
        assert_eq!(
            rect,
            FloatAnchorV1::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0
            }
        );
        assert!(serde_json::from_str::<FloatAnchorV1>(r#"{"type":"screen"}"#).is_err());
    }

    #[test]
    fn anchors_with_unusable_numbers_are_refused() {
        let rect = |x: f64, y: f64, width: f64, height: f64| FloatAnchorV1::Rect {
            x,
            y,
            width,
            height,
        };
        assert!(FloatAnchorV1::Page.admitted());
        assert!(rect(10.0, 20.0, 300.0, 200.0).admitted());
        assert!(rect(0.0, 0.0, 0.0, 0.0).admitted());
        assert!(rect(-5.0, -5.0, 10.0, 10.0).admitted());
        assert!(!rect(f64::NAN, 0.0, 10.0, 10.0).admitted());
        assert!(!rect(0.0, f64::INFINITY, 10.0, 10.0).admitted());
        assert!(!rect(0.0, 0.0, f64::NEG_INFINITY, 10.0).admitted());
        assert!(!rect(0.0, 0.0, -1.0, 10.0).admitted());
        assert!(!rect(0.0, 0.0, 10.0, -1.0).admitted());
        assert!(!rect(MAX_WINDOW_COORDINATE * 2.0, 0.0, 10.0, 10.0).admitted());
        assert!(FloatAnchorV1::Page.region().is_none());
        assert_eq!(
            rect(1.0, 2.0, 3.0, 4.0).region(),
            Some(geometry::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0
            })
        );
    }

    #[test]
    fn reported_sizes_are_pulled_into_bounds() {
        assert_eq!(clamp_card_size(300.0, 400.0), (300.0, 400.0));
        assert_eq!(clamp_card_size(1.0, 1.0), (MIN_CARD_WIDTH, MIN_CARD_HEIGHT));
        assert_eq!(clamp_card_size(1e9, 1e9), (MAX_CARD_WIDTH, MAX_CARD_HEIGHT));
        assert_eq!(
            clamp_card_size(f64::NAN, f64::INFINITY),
            (MIN_CARD_WIDTH, MIN_CARD_HEIGHT)
        );
        assert_eq!(
            clamp_card_size(-50.0, f64::NEG_INFINITY),
            (MIN_CARD_WIDTH, MIN_CARD_HEIGHT)
        );
    }

    #[test]
    fn a_new_model_holds_no_card() {
        let model = Model::default();
        assert!(!model.shown());
        assert_eq!(
            model.state(),
            FloatCardStateV1 {
                generation: 0,
                card: None
            }
        );
    }

    #[test]
    fn opening_names_a_generation_and_waits_to_be_shown() {
        let mut model = Model::default();
        let generation = model.open(qr("https://example.com/")).unwrap();
        assert_eq!(generation, 1);
        assert!(!model.shown());
        assert_eq!(
            model.state(),
            FloatCardStateV1 {
                generation: 1,
                card: Some(qr("https://example.com/"))
            }
        );
        assert!(model.mark_shown(generation));
        assert!(model.shown());
    }

    #[test]
    fn an_unadmitted_card_changes_nothing() {
        let mut model = Model::default();
        let first = model.open(qr("https://example.com/")).unwrap();
        assert!(model.mark_shown(first));
        assert_eq!(model.open(qr("javascript:alert(1)")), None);
        assert_eq!(model.open(qr("")), None);
        assert_eq!(model.generation(), first);
        assert!(model.shown());
        assert_eq!(model.state().card, Some(qr("https://example.com/")));
    }

    #[test]
    fn a_stale_generation_is_ignored() {
        let mut model = Model::default();
        let old = model.open(qr("https://one.example/")).unwrap();
        let new = model.open(qr("https://two.example/")).unwrap();
        assert!(new > old);
        // The report about the replaced card neither shows nor closes the
        // card that replaced it.
        assert!(!model.mark_shown(old));
        assert!(!model.shown());
        assert!(!model.close_generation(old));
        assert_eq!(model.state().card, Some(qr("https://two.example/")));
        assert!(model.mark_shown(new));
        assert!(!model.close_generation(old));
        assert!(model.shown());
        assert!(model.close_generation(new));
        assert!(!model.shown());
        assert_eq!(model.state().card, None);
    }

    #[test]
    fn replacing_a_shown_card_hides_it_until_the_new_one_reports() {
        let mut model = Model::default();
        let first = model.open(qr("https://one.example/")).unwrap();
        assert!(model.mark_shown(first));
        let second = model.open(qr("https://two.example/")).unwrap();
        assert!(!model.shown());
        assert!(model.mark_shown(second));
    }

    #[test]
    fn closing_ends_the_generation_so_late_reports_are_stale() {
        let mut model = Model::default();
        let generation = model.open(qr("https://example.com/")).unwrap();
        assert!(model.mark_shown(generation));
        assert!(model.close());
        assert!(!model.shown());
        assert_eq!(model.state().card, None);
        assert!(!model.mark_shown(generation));
        assert!(!model.is_current(generation));
        // Nothing left to close, and closing again starts no new generation.
        let after = model.generation();
        assert!(!model.close());
        assert_eq!(model.generation(), after);
        assert!(!model.close_generation(after));
    }

    #[test]
    fn showing_without_a_card_is_refused() {
        let mut model = Model::default();
        assert!(!model.mark_shown(0));
        assert!(!model.shown());
    }

    #[test]
    fn the_generation_saturates_instead_of_wrapping() {
        let mut model = Model {
            generation: u64::MAX,
            card: None,
            shown: false,
        };
        assert_eq!(model.open(qr("https://example.com/")), Some(u64::MAX));
        assert!(model.close());
        assert_eq!(model.generation(), u64::MAX);
    }
}
