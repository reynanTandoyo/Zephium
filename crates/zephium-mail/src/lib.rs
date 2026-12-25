//! Fork-owned mail engine (T-0020 to T-0032): IMAP reading and flags, MIME
//! parsing, SMTP sending, provider autoconfig and Credential Manager
//! passwords.
//!
//! Everything a server sends is untrusted input: every size is capped here
//! and every failure maps to the closed [`MailError`] without server text.
#![deny(missing_docs)]

pub mod address_book;
pub mod ask_text;
pub mod auth;
pub mod autoconfig;
pub mod bodystructure;
pub mod cache_seal;
pub mod compose_reply;
pub mod crypto;
pub mod dkim;
pub mod engine;
pub mod error;
pub mod imap;
pub mod limits;
pub mod mailto;
pub mod metered;
pub mod mime;
pub mod model;
pub mod remote_images;
pub mod row_memory;
pub mod rules;
pub mod saved_search;
pub mod search_query;
pub mod smtp;
pub mod snooze;
pub mod transport;
pub mod utf7;
pub mod vault;

pub use error::{MailError, Result};
pub use futures::future::BoxFuture;
