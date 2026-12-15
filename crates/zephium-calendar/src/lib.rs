//! Fork-owned calendar backend: iCalendar parsing and recurrence expansion,
//! CalDAV accounts, Google Calendar and Microsoft Graph accounts (OAuth),
//! read-only ICS subscriptions and an event cache that is kept in memory and
//! persisted through [`store::EventCache`].
//!
//! Network access goes through [`http::HttpClient`], durable bookkeeping
//! through [`store::CalendarStorage`] and passwords through
//! [`store::SecretStore`] (Windows Credential Manager / macOS Keychain via
//! `zephium-credentials`), so tests run on fixtures only.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod api;
pub mod caldav;
pub mod diagnostics;
pub mod error;
mod fold;
pub mod http;
pub mod ical;
pub mod invite;
pub mod model;
pub mod persist;
pub mod provider;
pub mod recur;
pub mod recurrence;
pub mod reminders;
mod rule;
pub mod service;
pub mod store;
pub mod tz;
pub mod vtimezone;
pub mod xml;

pub use error::{CalendarError, Result};
/// Times the crate returns, re-exported so hosts name them without a
/// second date-time dependency.
pub use jiff;
pub use service::CalendarService;

#[cfg(test)]
mod tests;
