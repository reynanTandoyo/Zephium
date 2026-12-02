//! Time-zone names as calendar servers send them: IANA names, Windows names
//! (Outlook/Exchange) and the `/vendor/Region/City` form.

use std::sync::RwLock;

use jiff::tz::TimeZone;

/// The zone the person chose in Settings (`calendar.time_zone`); `None` keeps
/// the machine's zone.
static PREFERRED: RwLock<Option<TimeZone>> = RwLock::new(None);

/// Longest zone id accepted from the setting.
pub const MAX_ZONE_ID: usize = 64;

/// A zone id that is malformed or not known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownZone;

/// Reads a `calendar.time_zone` value: empty (or only spaces) means the
/// machine's zone, otherwise a known IANA id. `Err` carries no detail: a
/// malformed or unknown id is simply refused.
pub fn parse_preferred(value: &str) -> Result<Option<TimeZone>, UnknownZone> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let shaped = value.len() <= MAX_ZONE_ID
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-' | b'+'));
    if !shaped {
        return Err(UnknownZone);
    }
    TimeZone::get(value).map(Some).map_err(|_| UnknownZone)
}

/// Applies the setting. A missing, empty, malformed or unknown value falls
/// back to the machine's zone. Returns whether a zone is now preferred.
pub fn set_preferred(value: Option<&str>) -> bool {
    let zone = value.and_then(|value| parse_preferred(value).ok().flatten());
    let chosen = zone.is_some();
    if let Ok(mut slot) = PREFERRED.write() {
        *slot = zone;
    }
    chosen
}

/// The zone floating times, day starts and reminder labels use: the chosen
/// one, else the machine's.
pub fn viewer_zone() -> TimeZone {
    PREFERRED
        .read()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(TimeZone::system)
}

const WINDOWS_ZONES: &[(&str, &str)] = &[
    ("UTC", "UTC"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Romance Standard Time", "Europe/Paris"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("FLE Standard Time", "Europe/Kiev"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("India Standard Time", "Asia/Kolkata"),
    ("SE Asia Standard Time", "Asia/Bangkok"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("Eastern Standard Time", "America/New_York"),
    ("Central Standard Time", "America/Chicago"),
    ("Mountain Standard Time", "America/Denver"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("Central America Standard Time", "America/Guatemala"),
    ("Mexico Standard Time", "America/Mexico_City"),
    ("Canada Central Standard Time", "America/Regina"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("SA Eastern Standard Time", "America/Cayenne"),
    ("Argentina Standard Time", "America/Argentina/Buenos_Aires"),
    ("Pacific SA Standard Time", "America/Santiago"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Greenland Standard Time", "America/Godthab"),
    ("Azores Standard Time", "Atlantic/Azores"),
    ("Cape Verde Standard Time", "Atlantic/Cape_Verde"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("W. Central Africa Standard Time", "Africa/Lagos"),
    ("E. Africa Standard Time", "Africa/Nairobi"),
    ("Namibia Standard Time", "Africa/Windhoek"),
    ("Jordan Standard Time", "Asia/Amman"),
    ("Middle East Standard Time", "Asia/Beirut"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Arabic Standard Time", "Asia/Baghdad"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("Nepal Standard Time", "Asia/Katmandu"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("Myanmar Standard Time", "Asia/Rangoon"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("AUS Central Standard Time", "Australia/Darwin"),
    ("Tasmania Standard Time", "Australia/Hobart"),
    ("West Pacific Standard Time", "Pacific/Port_Moresby"),
    ("Fiji Standard Time", "Pacific/Fiji"),
    ("Samoa Standard Time", "Pacific/Apia"),
    ("Dateline Standard Time", "Etc/GMT+12"),
    ("Belarus Standard Time", "Europe/Minsk"),
    ("Kaliningrad Standard Time", "Europe/Kaliningrad"),
    ("Central Asia Standard Time", "Asia/Almaty"),
    ("N. Central Asia Standard Time", "Asia/Novosibirsk"),
    ("North Asia Standard Time", "Asia/Krasnoyarsk"),
    ("Yakutsk Standard Time", "Asia/Yakutsk"),
    ("Vladivostok Standard Time", "Asia/Vladivostok"),
];

/// A name like `(UTC+01:00) Amsterdam, Berlin` or `UTC-05:00` or `GMT+1`
/// (a custom zone some clients write): a whole-hour offset becomes the
/// `Etc/GMT` zone with the opposite sign. Half-hour offsets stay unknown.
fn fixed_offset_zone(tzid: &str) -> Option<TimeZone> {
    let upper = tzid.to_ascii_uppercase();
    let start = upper.find("UTC").or_else(|| upper.find("GMT"))? + 3;
    let rest = &upper[start..];
    let sign = match rest.chars().next()? {
        '+' => -1,
        '-' => 1,
        _ => return None,
    };
    let digits: String = rest[1..].chars().take_while(char::is_ascii_digit).collect();
    let after = &rest[1 + digits.len()..];
    let (hours, minutes) = match (digits.len(), after.strip_prefix(':')) {
        (1 | 2, Some(minutes)) => (digits.parse::<i32>().ok()?, minutes.get(..2)?),
        (1 | 2, None) => (digits.parse::<i32>().ok()?, "00"),
        (4, _) => (digits[..2].parse().ok()?, &digits[2..]),
        _ => return None,
    };
    if minutes != "00" || !(0..=12).contains(&hours) {
        return None;
    }
    let name = if hours == 0 {
        "Etc/GMT".to_owned()
    } else {
        format!("Etc/GMT{:+}", sign * hours)
    };
    TimeZone::get(&name).ok()
}

/// Resolves a `TZID` to an IANA zone, or `None` when it is unknown (the
/// caller then reads the time as floating, that is, in the viewer's local
/// zone). Tried in order: IANA name, Windows name, `/vendor/Region/City`, a
/// whole-hour `UTC+hh:mm` name.
pub fn resolve(tzid: &str) -> Option<TimeZone> {
    let tzid = tzid.trim().trim_matches('"');
    if tzid.is_empty() || tzid.len() > 128 {
        return None;
    }
    if let Ok(zone) = TimeZone::get(tzid) {
        return Some(zone);
    }
    if let Some((_, iana)) = WINDOWS_ZONES
        .iter()
        .find(|(windows, _)| windows.eq_ignore_ascii_case(tzid))
    {
        return TimeZone::get(iana).ok();
    }
    // "/freeassociation.sourceforge.net/Europe/Berlin" and similar.
    let parts: Vec<&str> = tzid.split('/').filter(|part| !part.is_empty()).collect();
    for width in [2usize, 1] {
        if parts.len() >= width {
            let tail = parts[parts.len() - width..].join("/");
            if let Ok(zone) = TimeZone::get(&tail) {
                return Some(zone);
            }
        }
    }
    fixed_offset_zone(tzid)
}

#[cfg(test)]
mod preferred_tests {
    use super::*;

    #[test]
    fn preferred_zone_accepts_known_ids_and_refuses_the_rest() {
        assert!(parse_preferred("").unwrap().is_none());
        assert!(parse_preferred("  ").unwrap().is_none());
        assert!(parse_preferred("Europe/Berlin").unwrap().is_some());
        assert!(parse_preferred("Mars/Olympus").is_err());
        assert!(parse_preferred(
            "Europe/Berlin
.."
        )
        .is_err());
        assert!(parse_preferred(&"A".repeat(65)).is_err());
        assert!(parse_preferred("../etc/passwd").is_err());
    }

    #[test]
    fn a_chosen_zone_is_used_and_a_bad_one_keeps_the_machine_zone() {
        assert!(set_preferred(Some("Asia/Tokyo")));
        assert_eq!(viewer_zone().iana_name(), Some("Asia/Tokyo"));
        let floating = crate::model::EventTime {
            kind: crate::model::TimeKind::Floating,
            local: jiff::civil::date(2026, 1, 15).at(9, 0, 0, 0),
        };
        assert_eq!(floating.to_utc().to_string(), "2026-01-15T00:00:00Z");
        assert!(!set_preferred(Some("Mars/Olympus")));
        assert!(!set_preferred(Some("")));
        assert!(!set_preferred(None));
        assert_eq!(viewer_zone().iana_name(), TimeZone::system().iana_name());
    }
}
