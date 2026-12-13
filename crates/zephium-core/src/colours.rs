//! Fork (T-839): the person's own named colours, stored in the ui.custom-colours setting.

/// Most custom colours the setting may hold.
pub const MAX_CUSTOM_COLOURS: usize = 24;
/// Longest colour name, counted in characters.
pub const MAX_COLOUR_NAME_CHARS: usize = 40;

/// Parses a stored `ui.custom-colours` value into `(hex, name)` pairs.
///
/// The value is empty, or up to 24 lines of `#rrggbb Name`: lowercase hex, one
/// space, a name of 1 to 40 characters without control characters or outer
/// spaces, every hex distinct, and no trailing newline. Anything else is `None`.
pub fn custom_colours(value: &str) -> Option<Vec<(String, String)>> {
    if value.is_empty() {
        return Some(Vec::new());
    }
    let mut colours: Vec<(String, String)> = Vec::new();
    for line in value.split('\n') {
        if colours.len() == MAX_CUSTOM_COLOURS {
            return None;
        }
        let (hex, name) = line.split_once(' ')?;
        let digits = hex.strip_prefix('#')?;
        if digits.len() != 6
            || !digits
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return None;
        }
        let name_chars = name.chars().count();
        if name_chars == 0
            || name_chars > MAX_COLOUR_NAME_CHARS
            || name != name.trim()
            || name.chars().any(char::is_control)
        {
            return None;
        }
        if colours.iter().any(|(seen, _)| seen == hex) {
            return None;
        }
        colours.push((hex.to_owned(), name.to_owned()));
    }
    Some(colours)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(count: usize) -> String {
        (0..count)
            .map(|index| format!("#{index:06x} Colour {index}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn empty_value_means_no_custom_colours() {
        assert_eq!(custom_colours(""), Some(Vec::new()));
    }

    #[test]
    fn one_and_the_maximum_number_of_colours_are_accepted() {
        let one = custom_colours("#1188aa Sea").expect("one colour");
        assert_eq!(one, vec![("#1188aa".to_owned(), "Sea".to_owned())]);
        assert_eq!(custom_colours(&lines(24)).map(|list| list.len()), Some(24));
    }

    #[test]
    fn one_colour_too_many_is_refused() {
        assert_eq!(custom_colours(&lines(25)), None);
    }

    #[test]
    fn malformed_values_are_refused() {
        for value in [
            "#1188AA Sea",
            "#1188aa",
            "#1188aa ",
            "#12345 x",
            "#1188aag Sea",
            "1188aa Sea",
            "#1188aa  Sea",
            "#1188aa Sea ",
            "#1188aa Se\ta",
            "#1188aa Sea\n",
            "#1188aa Sea\n#1188aa Other",
            "\n#1188aa Sea",
        ] {
            assert_eq!(custom_colours(value), None, "{value:?}");
        }
        let long = format!("#1188aa {}", "x".repeat(41));
        assert_eq!(custom_colours(&long), None);
        let forty = format!("#1188aa {}", "x".repeat(40));
        assert!(custom_colours(&forty).is_some());
    }

    #[test]
    fn names_are_counted_in_characters_not_bytes() {
        let value = format!("#1188aa {}", "é".repeat(40));
        assert!(custom_colours(&value).is_some());
        let value = format!("#1188aa {}", "é".repeat(41));
        assert_eq!(custom_colours(&value), None);
    }

    #[test]
    fn the_setting_is_stored_through_the_preference_validator() {
        use crate::preferences::{value_allowed, KEYS};
        assert!(KEYS.contains(&"ui.custom-colours"));
        assert!(value_allowed("ui.custom-colours", ""));
        assert!(value_allowed("ui.custom-colours", "#1188aa Sea"));
        assert!(!value_allowed("ui.custom-colours", "#1188AA Sea"));
    }
}
