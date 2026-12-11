//! Importing and exporting iCalendar files (T-728).

use super::*;
use crate::api::CalendarImportV1;

/// Largest `.ics` text taken in, like the cap on one stored resource.
pub const MAX_IMPORT_BYTES: usize = 8 * 1024 * 1024;
/// Most events one import writes; the rest are counted as skipped.
pub const MAX_IMPORT_EVENTS: usize = 500;
/// Most events one export writes.
pub const MAX_EXPORT_EVENTS: usize = 5_000;

/// An imported event as it is written: without its organizer and guests, so
/// the import never invites anyone or claims to be someone's meeting, and with
/// a fresh UID when its own cannot name a resource.
fn imported(mut event: Event, fresh: impl FnOnce() -> String) -> Event {
    let usable = !event.uid.trim().is_empty()
        && event.uid.len() <= 255
        && !event.uid.chars().any(char::is_control);
    if !usable {
        event.uid = fresh();
    }
    event.organizer = None;
    event.attendees.clear();
    for item in &mut event.overrides {
        item.organizer = None;
        item.attendees.clear();
        item.uid.clone_from(&event.uid);
    }
    event
}

impl CalendarService {
    /// Every event of a calendar (read-only ones too) as one VCALENDAR, at
    /// most [`MAX_EXPORT_EVENTS`] of them.
    pub fn export_calendar(&self, calendar_id: &str) -> Result<String> {
        let inner = self.lock();
        if !inner
            .state
            .calendars
            .iter()
            .any(|calendar| calendar.id == calendar_id)
        {
            return Err(CalendarError::NotFound);
        }
        let mut seen = HashSet::new();
        let mut events: Vec<Event> = inner
            .caches
            .get(calendar_id)
            .map(|cache| {
                cache
                    .resources
                    .values()
                    .flat_map(|resource| resource.events.iter())
                    .filter(|event| event.recurrence_id.is_none())
                    .filter(|event| seen.insert(event.uid.clone()))
                    .take(MAX_EXPORT_EVENTS)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        drop(inner);
        events.sort_by(|a, b| {
            a.start
                .to_utc()
                .cmp(&b.start.to_utc())
                .then(a.uid.cmp(&b.uid))
        });
        Ok(ical::serialize_calendar(&events, self.now()))
    }

    /// Writes the events of an `.ics` text into a writable calendar. An event
    /// whose UID the calendar already has is skipped, so importing a file
    /// twice adds nothing. A server or sign-in failure stops the import and
    /// is returned; a single event the server refuses is skipped.
    pub async fn import_events(&self, calendar_id: &str, text: &str) -> Result<CalendarImportV1> {
        if text.len() > MAX_IMPORT_BYTES {
            return Err(CalendarError::InvalidInput);
        }
        let (calendar, account) = self.writable(calendar_id)?;
        let events = ical::parse_calendar(text)?;
        let mut outcome = CalendarImportV1 {
            skipped: u32::try_from(events.len().saturating_sub(MAX_IMPORT_EVENTS))
                .unwrap_or(u32::MAX),
            ..CalendarImportV1::default()
        };
        let mut done = HashSet::new();
        for event in events.into_iter().take(MAX_IMPORT_EVENTS) {
            let event = imported(event, || {
                format!("{}@zephium", new_id().to_ascii_lowercase())
            });
            if !done.insert(event.uid.clone()) || self.locate(calendar_id, &event.uid).is_some() {
                outcome.skipped += 1;
                continue;
            }
            let written = if account.kind.is_oauth() {
                self.oauth_write_new(&calendar, &account, &event, false)
                    .await
                    .map(|_| ())
            } else {
                self.caldav_write_new(&calendar, &account, event).await
            };
            match written {
                Ok(()) => outcome.added += 1,
                Err(
                    CalendarError::Conflict
                    | CalendarError::InvalidInput
                    | CalendarError::Unsupported
                    | CalendarError::Forbidden,
                ) => outcome.skipped += 1,
                Err(other) => return Err(other),
            }
        }
        Ok(outcome)
    }

    /// Puts one new event as its own resource on a CalDAV calendar; an
    /// existing resource of the same name is never overwritten.
    async fn caldav_write_new(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        event: Event,
    ) -> Result<()> {
        let ics = ical::serialize_event(&event, self.now());
        let url = Url::parse(&calendar.url).map_err(|_| CalendarError::InvalidInput)?;
        let client = CaldavClient::new(self.http.as_ref(), self.credentials_for(account)?);
        let (href, etag) = client.put_event(&url, &event.uid, &ics, None).await?;
        self.store_resource(&calendar.id, &href, etag, vec![event], ics);
        Ok(())
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn an_imported_event_loses_its_guests_and_keeps_a_usable_uid() {
        let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:abc@example.com\r\n\
DTSTART:20260113T100000Z\r\nDTEND:20260113T110000Z\r\nSUMMARY:Review\r\n\
ORGANIZER:mailto:boss@example.com\r\nATTENDEE:mailto:me@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let event = ical::parse_calendar(text).expect("parse").remove(0);
        assert!(event.organizer.is_some());
        let event = imported(event, || "fresh".into());
        assert_eq!(event.uid, "abc@example.com");
        assert!(event.organizer.is_none());
        assert!(event.attendees.is_empty());

        let mut blank = event.clone();
        blank.uid = " ".into();
        assert_eq!(imported(blank, || "fresh".into()).uid, "fresh");
    }
}
