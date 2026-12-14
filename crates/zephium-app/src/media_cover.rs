//! Fork (T-826): the cover art of the sidebar's player.
//!
//! The page's media watch reports only the cover's address. The desktop
//! fetches it anonymously over public HTTPS, with the same client and policy
//! as page icons, decodes it with a bounded decoder and answers exactly once
//! with [`crate::Command::MediaCoverFetched`]: a fixed 64x64 RGBA raster, or
//! none. The address never reaches chrome and is never logged.

use std::fmt;
use std::sync::Arc;

/// One request to the fetcher: the address to fetch and the ticket its
/// answer must carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaCoverRequest {
    pub ticket: u64,
    pub address: String,
}

/// Fetches a cover anonymously and answers with
/// [`crate::Command::MediaCoverFetched`] exactly once for the ticket.
pub type MediaCoverFetcher = Arc<dyn Fn(MediaCoverRequest) + Send + Sync>;

#[derive(Clone)]
pub struct MediaCoverFetcherAttachment(pub MediaCoverFetcher);

impl fmt::Debug for MediaCoverFetcherAttachment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MediaCoverFetcherAttachment")
    }
}
