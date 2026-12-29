//! Remembers which tabs the engine refused a new window for (T-1544), so the
//! outside app that drives the tab can be told that its link needs a new tab.
//! The refused address is kept only when it is an ordinary web address, and
//! it is never logged.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use zephium_core::ids::ItemId;
use zephium_core::ports::engine::EngineEvent;

use super::lock;

/// The newest refusals kept; the oldest goes first.
const MAX_ENTRIES: usize = 16;
/// The longest refused address kept, in bytes.
const MAX_URL_BYTES: usize = 8192;

/// Each refusal: the tab, its address when it is an ordinary web address, and
/// when the engine refused it.
static SEEN: Mutex<VecDeque<(ItemId, Option<String>, Instant)>> = Mutex::new(VecDeque::new());

/// Notes a refused new window. Other events are ignored.
pub(crate) fn note(event: &EngineEvent) {
    let EngineEvent::PageOpenBlocked { id, url } = event else {
        return;
    };
    let url = url
        .as_deref()
        .filter(|url| is_web_url(url))
        .map(str::to_owned);
    let mut queue = lock(&SEEN);
    while queue.len() >= MAX_ENTRIES {
        queue.pop_front();
    }
    queue.push_back((*id, url, Instant::now()));
}

/// The newest refusal of `tab` noted at or after `start`, removed when it is
/// returned. The outer `None` means there was none; the inner one means the
/// refusal had no ordinary web address to keep.
#[cfg(any(feature = "work-product", test))]
pub(crate) fn since(tab: ItemId, start: Instant) -> Option<Option<String>> {
    let mut queue = lock(&SEEN);
    let index = queue
        .iter()
        .rposition(|(owner, _, at)| *owner == tab && *at >= start)?;
    queue.remove(index).map(|(_, url, _)| url)
}

fn is_web_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && url.len() <= MAX_URL_BYTES
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use super::*;

    const WEB_URL: &str = "https://example.com/";

    /// The tests share the one static queue, so they run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Takes the test lock and empties the queue.
    fn serial() -> MutexGuard<'static, ()> {
        let guard = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        SEEN.lock().unwrap_or_else(PoisonError::into_inner).clear();
        guard
    }

    fn blocked(id: ItemId, url: Option<&str>) -> EngineEvent {
        EngineEvent::PageOpenBlocked {
            id,
            url: url.map(str::to_owned),
        }
    }

    fn queue_len() -> usize {
        SEEN.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    #[test]
    fn refused_window_other_tab_is_not_returned() {
        let _serial = serial();
        let start = Instant::now();
        let tab = ItemId::generate();
        let other = ItemId::generate();
        note(&blocked(tab, Some(WEB_URL)));
        assert_eq!(since(other, start), None);
        assert_eq!(since(tab, start), Some(Some(WEB_URL.to_owned())));
        // Returning it removes it.
        assert_eq!(since(tab, start), None);
    }

    #[test]
    fn refused_window_entry_older_than_start_is_not_returned() {
        let _serial = serial();
        let tab = ItemId::generate();
        note(&blocked(tab, Some(WEB_URL)));
        let later = Instant::now() + Duration::from_secs(60);
        assert_eq!(since(tab, later), None);
    }

    #[test]
    fn refused_window_javascript_url_gives_some_none() {
        let _serial = serial();
        let start = Instant::now();
        let tab = ItemId::generate();
        note(&blocked(tab, Some("javascript:alert(1)")));
        assert_eq!(since(tab, start), Some(None));
    }

    #[test]
    fn refused_window_web_url_is_kept_only_within_the_size_limit() {
        let _serial = serial();
        let start = Instant::now();
        let (kept, dropped) = (ItemId::generate(), ItemId::generate());
        let exact = format!("{WEB_URL}{}", "a".repeat(MAX_URL_BYTES - WEB_URL.len()));
        let too_long = format!("{exact}a");
        note(&blocked(kept, Some(&exact)));
        note(&blocked(dropped, Some(&too_long)));
        assert_eq!(since(kept, start), Some(Some(exact)));
        assert_eq!(since(dropped, start), Some(None));
    }

    #[test]
    fn refused_window_seventeen_entries_keep_sixteen() {
        let _serial = serial();
        let start = Instant::now();
        let tabs: Vec<ItemId> = (0..17).map(|_| ItemId::generate()).collect();
        for tab in &tabs {
            note(&blocked(*tab, Some(WEB_URL)));
        }
        assert_eq!(queue_len(), MAX_ENTRIES);
        // The oldest one went first; the newest is still there.
        assert_eq!(since(tabs[0], start), None);
        assert_eq!(since(tabs[16], start), Some(Some(WEB_URL.to_owned())));
    }
}
