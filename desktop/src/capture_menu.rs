//! Fork (T-795): what the tab menu says about a page's camera and
//! microphone. Its stop item names only the devices in use, and the menu the
//! address field's in-use indicator opens speaks in the interface's sentence
//! case ("Stop camera", "Mute tab"), as every other control beside it does.

use crate::menu_text;

/// The stop item's message key and English text. With neither device
/// reported in use (a stale view), it names both, as it always did.
fn stop_text(camera: bool, microphone: bool, indicator: bool) -> (&'static str, &'static str) {
    match (camera, microphone, indicator) {
        (true, false, true) => ("native_capture_stop_camera", "Stop camera"),
        (false, true, true) => ("native_capture_stop_microphone", "Stop microphone"),
        (_, _, true) => (
            "native_capture_stop_camera_and_microphone",
            "Stop camera and microphone",
        ),
        (true, false, false) => ("native_stop_camera", "Stop Camera"),
        (false, true, false) => ("native_stop_microphone", "Stop Microphone"),
        (_, _, false) => (
            "native_stop_camera_and_microphone",
            "Stop Camera and Microphone",
        ),
    }
}

/// The indicator menu's mute item: its message key and English text.
fn indicator_mute_text(muted: bool) -> (&'static str, &'static str) {
    if muted {
        ("native_capture_unmute_tab", "Unmute tab")
    } else {
        ("native_capture_mute_tab", "Mute tab")
    }
}

/// The stop item in the interface language; `indicator` is the in-use
/// indicator's own menu.
pub(crate) fn stop_label(camera: bool, microphone: bool, indicator: bool) -> String {
    let (key, english) = stop_text(camera, microphone, indicator);
    menu_text::message(key, english)
}

/// The indicator menu's mute item in the interface language.
pub(crate) fn indicator_mute_label(muted: bool) -> String {
    let (key, english) = indicator_mute_text(muted);
    menu_text::message(key, english)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn every_text() -> Vec<(&'static str, &'static str)> {
        let mut texts = Vec::new();
        for camera in [false, true] {
            for microphone in [false, true] {
                for indicator in [false, true] {
                    texts.push(stop_text(camera, microphone, indicator));
                }
            }
        }
        texts.push(indicator_mute_text(false));
        texts.push(indicator_mute_text(true));
        texts
    }

    #[test]
    fn the_stop_item_names_only_what_is_in_use() {
        assert_eq!(stop_text(true, false, true).1, "Stop camera");
        assert_eq!(stop_text(false, true, true).1, "Stop microphone");
        assert_eq!(stop_text(true, true, true).1, "Stop camera and microphone");
        assert_eq!(stop_text(true, false, false).1, "Stop Camera");
        assert_eq!(stop_text(false, true, false).1, "Stop Microphone");
        assert_eq!(stop_text(true, true, false).1, "Stop Camera and Microphone");
        // Nothing reported in use: both, never an empty or a wrong item.
        assert_eq!(
            stop_text(false, false, true).1,
            "Stop camera and microphone"
        );
        assert_eq!(
            stop_text(false, false, false).1,
            "Stop Camera and Microphone"
        );
    }

    #[test]
    fn the_indicator_menu_is_in_sentence_case() {
        assert_eq!(indicator_mute_text(false).1, "Mute tab");
        assert_eq!(indicator_mute_text(true).1, "Unmute tab");
        for (_, text) in [
            stop_text(true, false, true),
            stop_text(false, true, true),
            stop_text(true, true, true),
            indicator_mute_text(false),
            indicator_mute_text(true),
        ] {
            let (_, rest) = text.split_once(' ').expect("two words or more");
            assert_eq!(rest, rest.to_lowercase(), "{text}");
        }
    }

    #[test]
    fn every_text_has_its_english_message_and_a_translation() {
        let english: HashMap<String, String> =
            serde_json::from_str(include_str!("../../frame/messages/en.json")).unwrap();
        for (key, text) in every_text() {
            assert_eq!(english.get(key).map(String::as_str), Some(text), "{key}");
        }
        for (locale, source) in [
            ("de", include_str!("../../frame/messages/de.json")),
            ("es", include_str!("../../frame/messages/es.json")),
            ("fr", include_str!("../../frame/messages/fr.json")),
            ("it", include_str!("../../frame/messages/it.json")),
            ("ja", include_str!("../../frame/messages/ja.json")),
            ("ko", include_str!("../../frame/messages/ko.json")),
            ("pt-BR", include_str!("../../frame/messages/pt-BR.json")),
            ("ru", include_str!("../../frame/messages/ru.json")),
            ("tr", include_str!("../../frame/messages/tr.json")),
            ("uk", include_str!("../../frame/messages/uk.json")),
            ("zh-CN", include_str!("../../frame/messages/zh-CN.json")),
            ("zh-TW", include_str!("../../frame/messages/zh-TW.json")),
        ] {
            let strings: HashMap<String, String> = serde_json::from_str(source).unwrap();
            for (key, _) in every_text() {
                assert!(
                    strings.get(key).is_some_and(|text| !text.is_empty()),
                    "{locale} lacks {key}"
                );
            }
        }
    }
}
