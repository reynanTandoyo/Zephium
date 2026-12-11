//! A calendar's own name and colour (T-727): the person's choice, kept in the
//! app setting `calendar.display` as a map from calendar id to the overrides.
//! It is applied when calendars and occurrences leave for the frame, so a
//! sync that reads the server's name or colour again never undoes it, and no
//! store migration is needed.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SETTING: &str = "calendar.display";
/// At most this many calendars keep their own look.
const MAX_ENTRIES: usize = 200;
/// The longest own name, in characters.
pub(crate) const MAX_NAME_CHARS: usize = 100;

/// One calendar's overrides; an absent field keeps the calendar's own.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub(crate) struct Display {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<String>,
}

type Overrides = BTreeMap<String, Display>;

/// `#RRGGBB` only, so a colour never carries anything but a colour.
fn color_ok(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// A name with surrounding space and control characters removed, or `None`
/// when nothing is left or it is too long.
fn clean_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= MAX_NAME_CHARS).then(|| name.to_owned())
}

/// Reads the setting; anything malformed is dropped entry by entry.
fn parse(raw: Option<&str>) -> Overrides {
    let Some(raw) = raw else {
        return Overrides::new();
    };
    let parsed: BTreeMap<String, Display> = serde_json::from_str(raw).unwrap_or_default();
    parsed
        .into_iter()
        .take(MAX_ENTRIES)
        .filter_map(|(id, entry)| {
            let entry = Display {
                name: entry.name.as_deref().and_then(clean_name),
                color: entry
                    .color
                    .filter(|color| color_ok(color))
                    .map(|color| color.to_ascii_uppercase()),
            };
            (entry != Display::default() && !id.is_empty() && id.len() <= 512)
                .then_some((id, entry))
        })
        .collect()
}

fn load() -> Overrides {
    parse(app_setting(SETTING).as_deref())
}

/// Puts each calendar's own name and colour on the list the frame reads.
pub(crate) fn apply_calendars(calendars: &mut [CalendarV1]) {
    let overrides = load();
    apply_calendars_with(&overrides, calendars);
}

fn apply_calendars_with(overrides: &Overrides, calendars: &mut [CalendarV1]) {
    for calendar in calendars {
        if let Some(own) = overrides.get(&calendar.id) {
            if let Some(name) = &own.name {
                calendar.name.clone_from(name);
            }
            if let Some(color) = &own.color {
                calendar.color = Some(color.clone());
            }
        }
    }
}

/// Gives occurrences their calendar's own colour.
pub(crate) fn apply_events(events: &mut CalendarEventsV1) {
    let overrides = load();
    apply_events_with(&overrides, events);
}

fn apply_events_with(overrides: &Overrides, events: &mut CalendarEventsV1) {
    if overrides.is_empty() {
        return;
    }
    for occurrence in &mut events.occurrences {
        if let Some(color) = overrides
            .get(&occurrence.calendar_id)
            .and_then(|own| own.color.as_ref())
        {
            occurrence.color = Some(color.clone());
        }
    }
}

/// Sets or clears a calendar's own name and colour. `None` or an empty name
/// goes back to the calendar's own; a bad colour or a too long name is
/// refused. Entries of calendars that no longer exist are dropped.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_set_display(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    name: Option<String>,
    color: Option<String>,
) -> Result<(), CalendarError> {
    let service = service(&app, &caller, "calendar_set_display")?;
    let known: Vec<String> = service.calendars().into_iter().map(|c| c.id).collect();
    if !known.contains(&calendar) {
        return Err(CalendarError::NotFound);
    }
    let name = match name.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(text) => Some(clean_name(text).ok_or(CalendarError::InvalidInput)?),
    };
    let color = match color {
        None => None,
        Some(color) if color_ok(&color) => Some(color.to_ascii_uppercase()),
        Some(_) => return Err(CalendarError::InvalidInput),
    };
    let mut overrides = load();
    overrides.retain(|id, _| known.contains(id));
    let entry = Display { name, color };
    if entry == Display::default() {
        overrides.remove(&calendar);
    } else {
        if !overrides.contains_key(&calendar) && overrides.len() >= MAX_ENTRIES {
            return Err(CalendarError::InvalidInput);
        }
        overrides.insert(calendar, entry);
    }
    let json = serde_json::to_string(&overrides).map_err(|_| CalendarError::Storage)?;
    let saved = crate::APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING.to_owned(), json));
    if !saved {
        return Err(CalendarError::Storage);
    }
    changed(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calendar(id: &str, name: &str, color: Option<&str>) -> CalendarV1 {
        CalendarV1 {
            id: id.to_owned(),
            account_id: "acc".to_owned(),
            url: "u".to_owned(),
            name: name.to_owned(),
            color: color.map(str::to_owned),
            read_only: false,
            visible: true,
        }
    }

    #[test]
    fn colours_are_six_hex_digits_and_names_are_cleaned() {
        assert!(color_ok("#0a1B2c"));
        for bad in ["#abc", "0a1b2c", "#0a1b2g", "#0a1b2c0", "red", "url(x)"] {
            assert!(!color_ok(bad), "{bad}");
        }
        assert_eq!(clean_name("  Work\u{7}  ").as_deref(), Some("Work"));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"x".repeat(MAX_NAME_CHARS + 1)), None);
    }

    #[test]
    fn a_malformed_setting_keeps_only_its_good_entries() {
        assert!(parse(None).is_empty());
        assert!(parse(Some("not json")).is_empty());
        let parsed = parse(Some(
            r##"{"a":{"name":" Home ","color":"#00ff00"},"b":{"color":"javascript:x"},"c":{}}"##,
        ));
        assert_eq!(parsed.len(), 1);
        assert_eq!(
            parsed.get("a"),
            Some(&Display {
                name: Some("Home".to_owned()),
                color: Some("#00FF00".to_owned()),
            })
        );
    }

    #[test]
    fn overrides_reach_calendars_and_their_occurrences() {
        let overrides = parse(Some(r##"{"a":{"name":"Family","color":"#112233"}}"##));
        let mut calendars = vec![
            calendar("a", "Server name", Some("#ffffff")),
            calendar("b", "Other", None),
        ];
        apply_calendars_with(&overrides, &mut calendars);
        assert_eq!(calendars[0].name, "Family");
        assert_eq!(calendars[0].color.as_deref(), Some("#112233"));
        assert_eq!(calendars[1].name, "Other");
        assert_eq!(calendars[1].color, None);
    }
}
