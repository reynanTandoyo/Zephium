//! Bounded, volatile, domain-only protection telemetry for the Privacy
//! Protection view (`T-253` / `T-270`).
//!
//! Full URLs, paths, query strings, and profile identifiers are never stored.
//! All structures have strict upper bounds so memory usage stays constant over
//! long browsing sessions.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Maximum tracked blocked-item entries per site.
pub const MAX_ITEMS_PER_SITE: usize = 128;
/// Maximum tracked distinct sites kept in memory.
pub const MAX_TRACKED_SITES: usize = 32;
/// Maximum recent blocked items returned across all sites.
pub const MAX_RECENT_ITEMS: usize = 64;
/// Maximum stored rule/list label byte length.
const MAX_LABEL_BYTES: usize = 128;

/// Category of a blocked item shown in the Protection view.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BlockedKind {
    /// Advertising network request.
    Ad,
    /// Tracking or telemetry request.
    Tracker,
    /// Blocked script resource.
    Script,
    /// Hidden DOM element (cosmetic / personal hide).
    Element,
}

/// Aggregated counts by category.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProtectionCounts {
    /// Total blocked items across all categories.
    pub total: u64,
    /// Blocked ads.
    pub ads: u64,
    /// Blocked trackers.
    pub trackers: u64,
    /// Blocked scripts.
    pub scripts: u64,
    /// Hidden page elements.
    pub elements: u64,
}

impl ProtectionCounts {
    fn increment(&mut self, kind: BlockedKind) {
        self.total = self.total.saturating_add(1);
        match kind {
            BlockedKind::Ad => self.ads = self.ads.saturating_add(1),
            BlockedKind::Tracker => self.trackers = self.trackers.saturating_add(1),
            BlockedKind::Script => self.scripts = self.scripts.saturating_add(1),
            BlockedKind::Element => self.elements = self.elements.saturating_add(1),
        }
    }
}

/// One domain-only blocked item record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlockedItemRecord {
    /// Blocked host/domain only (never a full URL or path).
    pub domain: String,
    /// Category of block.
    pub kind: BlockedKind,
    /// Name of the list or source that matched (e.g. `easylist`, `easyprivacy`, `personal-hide`).
    pub source_list: String,
    /// Optional truncated rule or selector label.
    pub rule: Option<String>,
    /// Number of times this `(domain, kind, source_list)` tuple matched.
    pub count: u32,
}

/// Point-in-time snapshot returned to the privileged IPC layer.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProtectionSnapshot {
    /// Normalized host for the requested page, if any.
    pub site: Option<String>,
    /// Counts for the requested page.
    pub page_counts: ProtectionCounts,
    /// Cumulative session counts across all pages.
    pub total_counts: ProtectionCounts,
    /// Blocked items for the requested page (bounded by [`MAX_ITEMS_PER_SITE`]).
    pub page_items: Vec<BlockedItemRecord>,
    /// Recent blocked items across all sites (bounded by [`MAX_RECENT_ITEMS`]).
    pub recent_items: Vec<BlockedItemRecord>,
}

#[derive(Default)]
struct SiteBucket {
    counts: ProtectionCounts,
    items: Vec<BlockedItemRecord>,
}

#[derive(Default)]
struct RecorderState {
    total_counts: ProtectionCounts,
    site_order: VecDeque<String>,
    sites: HashMap<String, SiteBucket>,
    recent: VecDeque<BlockedItemRecord>,
}

/// Thread-safe, bounded, volatile recorder for blocked requests and hidden elements.
#[derive(Default)]
pub struct ProtectionRecorder {
    state: Mutex<RecorderState>,
}

impl ProtectionRecorder {
    /// Creates an empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one blocked request or hidden element using sanitized domains only.
    pub fn record(
        &self,
        page_site: &str,
        blocked_domain: &str,
        kind: BlockedKind,
        source_list: &str,
        rule: Option<&str>,
    ) {
        let Some(site) = sanitize_domain(page_site) else {
            return;
        };
        let Some(domain) = sanitize_domain(blocked_domain) else {
            return;
        };
        let source = truncate_label(source_list, "built-in");
        let rule = rule
            .map(|r| truncate_label(r, ""))
            .filter(|r| !r.is_empty());

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.total_counts.increment(kind);

        if !state.sites.contains_key(&site) {
            if state.site_order.len() >= MAX_TRACKED_SITES {
                if let Some(evicted) = state.site_order.pop_front() {
                    state.sites.remove(&evicted);
                }
            }
            state.site_order.push_back(site.clone());
        }

        let bucket = state.sites.entry(site).or_default();
        bucket.counts.increment(kind);
        if let Some(existing) = bucket
            .items
            .iter_mut()
            .find(|item| item.domain == domain && item.kind == kind && item.source_list == source)
        {
            existing.count = existing.count.saturating_add(1);
            if existing.rule.is_none() {
                existing.rule = rule.clone();
            }
        } else if bucket.items.len() < MAX_ITEMS_PER_SITE {
            bucket.items.push(BlockedItemRecord {
                domain: domain.clone(),
                kind,
                source_list: source.clone(),
                rule: rule.clone(),
                count: 1,
            });
        }

        if let Some(existing) = state
            .recent
            .iter_mut()
            .find(|item| item.domain == domain && item.kind == kind && item.source_list == source)
        {
            existing.count = existing.count.saturating_add(1);
        } else {
            if state.recent.len() >= MAX_RECENT_ITEMS {
                state.recent.pop_front();
            }
            state.recent.push_back(BlockedItemRecord {
                domain,
                kind,
                source_list: source,
                rule,
                count: 1,
            });
        }
    }

    /// Clears per-page items for `page_site` (e.g. on navigation) while keeping
    /// cumulative session totals intact.
    pub fn clear_page(&self, page_site: &str) {
        let Some(site) = sanitize_domain(page_site) else {
            return;
        };
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.sites.remove(&site);
        state.site_order.retain(|s| s != &site);
    }

    /// Returns a bounded snapshot for `page_site` (if any) plus cumulative totals.
    pub fn snapshot(&self, page_site: Option<&str>) -> ProtectionSnapshot {
        let normalized_site = page_site.and_then(sanitize_domain);
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (page_counts, page_items) = normalized_site
            .as_deref()
            .and_then(|site| state.sites.get(site))
            .map(|bucket| (bucket.counts, bucket.items.clone()))
            .unwrap_or_default();
        ProtectionSnapshot {
            site: normalized_site,
            page_counts,
            total_counts: state.total_counts,
            page_items,
            recent_items: state.recent.iter().rev().cloned().collect(),
        }
    }
}

/// Extracts and lowercases a host/domain from either a bare host or a URL,
/// stripping scheme, credentials, port, path, query, and fragment.
pub fn sanitize_domain(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let host = if let Ok(parsed) = url::Url::parse(trimmed) {
        parsed.host_str()?.to_ascii_lowercase()
    } else {
        let without_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
        let authority = without_scheme.split(['/', '?', '#']).next()?;
        let without_auth = authority.rsplit('@').next()?;
        let host_only = without_auth.split(':').next()?;
        host_only.trim().to_ascii_lowercase()
    };
    if host.is_empty() || host.len() > 253 || !host.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(host)
}

fn truncate_label(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback.to_owned();
    }
    let mut end = trimmed.len().min(MAX_LABEL_BYTES);
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_full_urls_to_domain_only_and_aggregates_counts() {
        let rec = ProtectionRecorder::new();
        rec.record(
            "https://Example.COM/article?secret=1#top",
            "https://ads.tracker.net/pixel.js?uid=abc",
            BlockedKind::Tracker,
            "easyprivacy",
            Some("||tracker.net^"),
        );
        rec.record(
            "example.com",
            "ads.tracker.net",
            BlockedKind::Tracker,
            "easyprivacy",
            None,
        );
        rec.record(
            "example.com",
            "banner.ad.example",
            BlockedKind::Ad,
            "easylist",
            Some("||ad.example^"),
        );

        let snap = rec.snapshot(Some("https://example.com/other"));
        assert_eq!(snap.site.as_deref(), Some("example.com"));
        assert_eq!(snap.page_counts.total, 3);
        assert_eq!(snap.page_counts.trackers, 2);
        assert_eq!(snap.page_counts.ads, 1);
        assert_eq!(snap.total_counts.total, 3);
        assert_eq!(snap.page_items.len(), 2);
        assert_eq!(snap.page_items[0].domain, "ads.tracker.net");
        assert_eq!(snap.page_items[0].count, 2);
        assert!(!snap.page_items[0].domain.contains("secret"));
        assert!(!snap.page_items[0].domain.contains("pixel"));
    }

    #[test]
    fn enforces_site_and_item_bounds() {
        let rec = ProtectionRecorder::new();
        for i in 0..(MAX_TRACKED_SITES + 10) {
            rec.record(
                &format!("site-{i}.example"),
                &format!("ad-{i}.example"),
                BlockedKind::Ad,
                "easylist",
                None,
            );
        }
        let snap = rec.snapshot(Some("site-0.example"));
        assert!(snap.page_items.is_empty());
        assert_eq!(snap.total_counts.total, (MAX_TRACKED_SITES + 10) as u64);
        assert!(snap.recent_items.len() <= MAX_RECENT_ITEMS);
    }
}
