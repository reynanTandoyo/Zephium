//! What a tab's media is doing, as its page reports it, and which tab the
//! sidebar's player follows.
//!
//! The player follows the tab that most recently started playing, as long as
//! it is not on screen, has not finished, and the person has not closed the
//! player since it last started playing or brought its tab to the front.
//! Nothing here is persisted.

use std::collections::HashMap;
use std::time::Instant;

use base64::Engine as _;

use crate::ids::ItemId;

/// Longest title or artist kept, in characters.
pub const MAX_MEDIA_TEXT: usize = 200;
/// Longest cover art address kept, in bytes.
pub const MAX_ARTWORK_BYTES: usize = 2048;
/// Two 512-character titles and a 2 KB cover address.
const MAX_REPORT_BYTES: usize = 8192;
/// Longest stretch of media treated as finite: a day.
const MAX_DURATION: f64 = 86_400.0;
/// Side of the fixed square cover raster the player shows (T-826).
pub const MEDIA_COVER_SIDE: usize = 64;
/// Bytes of a cover raster: RGBA, `MEDIA_COVER_SIDE` square.
pub const MEDIA_COVER_BYTES: usize = MEDIA_COVER_SIDE * MEDIA_COVER_SIDE * 4;

/// How many more times an address whose fetch failed is asked for (T-934):
/// a cover that did not decode once often does later (a page that was still
/// loading, a slow image host).
pub const MAX_COVER_RETRIES: u8 = 2;
/// Least time between two requests for the same cover address.
pub const COVER_RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// A cover raster as base64 for chrome; `None` unless it is exactly
/// `MEDIA_COVER_BYTES`.
pub fn encode_cover(rgba: &[u8]) -> Option<String> {
    (rgba.len() == MEDIA_COVER_BYTES)
        .then(|| base64::engine::general_purpose::STANDARD.encode(rgba))
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaSnapshot {
    /// From the page's Media Session; empty when it names none.
    pub title: String,
    pub artist: String,
    /// Seconds; `None` while unknown or for a live stream.
    pub duration: Option<f64>,
    pub position: f64,
    pub rate: f64,
    pub playing: bool,
    /// Playing, but waiting for data.
    pub waiting: bool,
    pub ended: bool,
    pub can_pip: bool,
    pub in_pip: bool,
    /// The site shows its own previous button the player can press (T-693).
    pub can_previous: bool,
    /// The site shows its own next button the player can press (T-693).
    pub can_next: bool,
    /// Names what is playing, so a report that starts a different item counts
    /// as a new start.
    pub item: String,
    /// The page's cover art address (https, at most MAX_ARTWORK_BYTES); empty when it names none.
    pub artwork: String,
}

impl MediaSnapshot {
    /// Where playback is `elapsed` seconds after this report, assuming it went
    /// on as reported.
    pub fn position_after(&self, elapsed: f64) -> f64 {
        let moving = self.playing && !self.waiting && elapsed.is_finite() && elapsed > 0.0;
        let position = self.position + if moving { elapsed * self.rate } else { 0.0 };
        self.duration
            .map_or(position, |duration| position.min(duration))
    }
}

/// One answer of the page's media watch: the state token it resumes from, and
/// the media, if the page has any it can control.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaReport {
    pub token: String,
    pub media: Option<MediaSnapshot>,
}

fn token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 16 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn text(value: &str) -> String {
    let mut clean = String::new();
    for word in value.split(|c: char| c.is_whitespace() || c.is_control()) {
        if word.is_empty() {
            continue;
        }
        if !clean.is_empty() {
            clean.push(' ');
        }
        clean.push_str(word);
    }
    clean.chars().take(MAX_MEDIA_TEXT).collect()
}

/// A cover art address the page named: plain https with a host and no
/// credentials, within bounds; anything else is empty.
fn artwork(value: &str) -> String {
    if value.len() > MAX_ARTWORK_BYTES {
        return String::new();
    }
    let Ok(url) = url::Url::parse(value) else {
        return String::new();
    };
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return String::new();
    }
    let address = url.to_string();
    if address.len() <= MAX_ARTWORK_BYTES {
        address
    } else {
        String::new()
    }
}

/// Reads the page's report: `{"k": token, "m": null | {"t", "a", "d", "p",
/// "r", "s", "w", "e", "q", "i", "n", "b", "f", "c"}}`; `b` and `f` (previous
/// and next) and `c` (the cover art address) may be left out; an address that
/// is not a plain https one becomes empty without refusing the report. Page script wrote it, so anything malformed is
/// refused whole and every value is bounded.
pub fn parse_report(json: &str) -> Option<MediaReport> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Media {
        t: String,
        a: String,
        d: Option<f64>,
        p: f64,
        r: f64,
        s: u8,
        w: u8,
        e: u8,
        q: u8,
        i: u8,
        n: String,
        #[serde(default)]
        b: u8,
        #[serde(default)]
        f: u8,
        #[serde(default)]
        c: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Wire {
        k: String,
        m: Option<Media>,
    }
    if json.len() > MAX_REPORT_BYTES {
        return None;
    }
    let wire: Wire = serde_json::from_str(json).ok()?;
    if !token(&wire.k) {
        return None;
    }
    let media = match wire.m {
        None => None,
        Some(m) => {
            if !token(&m.n)
                || [m.s, m.w, m.e, m.q, m.i, m.b, m.f]
                    .iter()
                    .any(|flag| *flag > 1)
                || !m.p.is_finite()
                || !m.r.is_finite()
            {
                return None;
            }
            let duration =
                m.d.filter(|duration| duration.is_finite() && *duration > 0.0)
                    .filter(|duration| *duration <= MAX_DURATION);
            let position = m.p.clamp(0.0, duration.unwrap_or(MAX_DURATION));
            Some(MediaSnapshot {
                title: text(&m.t),
                artist: text(&m.a),
                duration,
                position,
                rate: m.r.clamp(0.0, 16.0),
                playing: m.s == 1,
                waiting: m.w == 1,
                ended: m.e == 1,
                can_pip: m.q == 1,
                in_pip: m.i == 1,
                can_previous: m.b == 1,
                can_next: m.f == 1,
                item: m.n,
                artwork: artwork(&m.c),
            })
        }
    };
    Some(MediaReport {
        token: wire.k,
        media,
    })
}

/// The cover art held for one tab: the address last asked for, the ticket of
/// the request in flight (zero when none), and the raster that came back.
#[derive(Debug, Default)]
struct Cover {
    address: String,
    ticket: u64,
    rgba: Option<Vec<u8>>,
    /// Answers without a usable raster for `address` so far.
    failures: u8,
    /// When `address` was last asked for.
    asked: Option<Instant>,
}

#[derive(Debug)]
struct TabMedia {
    snapshot: MediaSnapshot,
    /// When the page reported it.
    at: Instant,
    /// When it last started playing; zero until it has.
    started: u64,
    /// The item the person closed the player on; held until the tab starts
    /// playing again or is brought to the front.
    dismissed: Option<String>,
    cover: Cover,
}

/// Every tab's reported media and the order they started playing in.
#[derive(Debug, Default)]
pub struct MediaPlayers {
    tabs: HashMap<ItemId, TabMedia>,
    clock: u64,
    next_ticket: u64,
}

impl MediaPlayers {
    pub fn get(&self, id: ItemId) -> Option<&MediaSnapshot> {
        self.tabs.get(&id).map(|tab| &tab.snapshot)
    }

    /// Applies a page's report; `None` means the page has no media it can
    /// control. Returns whether anything changed.
    pub fn observe(&mut self, id: ItemId, media: Option<MediaSnapshot>, now: Instant) -> bool {
        let Some(snapshot) = media else {
            return self.forget(id);
        };
        let clock = &mut self.clock;
        let fresh = !self.tabs.contains_key(&id);
        let entry = self.tabs.entry(id).or_insert_with(|| TabMedia {
            snapshot: snapshot.clone(),
            at: now,
            started: 0,
            dismissed: None,
            cover: Cover::default(),
        });
        let resumed = snapshot.playing
            && (entry.started == 0
                || !entry.snapshot.playing
                || entry.snapshot.item != snapshot.item);
        if resumed {
            *clock += 1;
            entry.started = *clock;
        }
        if resumed {
            entry.dismissed = None;
        }
        let changed = fresh || resumed || entry.snapshot != snapshot;
        entry.snapshot = snapshot;
        entry.at = now;
        changed
    }

    /// The tab closed, or its page and its media went away.
    pub fn forget(&mut self, id: ItemId) -> bool {
        self.tabs.remove(&id).is_some()
    }

    /// The person closed the player on this tab's current item.
    pub fn dismiss(&mut self, id: ItemId) -> bool {
        let Some(tab) = self.tabs.get_mut(&id) else {
            return false;
        };
        let item = Some(tab.snapshot.item.clone());
        let changed = tab.dismissed != item;
        tab.dismissed = item;
        changed
    }

    /// The cover address to fetch for this tab, with the ticket its answer
    /// must carry: asked once per address, and again after a failed answer
    /// (at most `MAX_COVER_RETRIES` more times, `COVER_RETRY_AFTER` apart,
    /// as of `now`). The raster held so far stays on show until the answer;
    /// no address clears it.
    pub fn cover_wanted(&mut self, id: ItemId, now: Instant) -> Option<(u64, String)> {
        let tab = self.tabs.get_mut(&id)?;
        if tab.snapshot.artwork.is_empty() {
            tab.cover = Cover::default();
            return None;
        }
        if tab.snapshot.artwork == tab.cover.address {
            let retry = tab.cover.ticket == 0
                && tab.cover.rgba.is_none()
                && tab.cover.failures > 0
                && tab.cover.failures <= MAX_COVER_RETRIES
                && tab
                    .cover
                    .asked
                    .is_none_or(|asked| now.saturating_duration_since(asked) >= COVER_RETRY_AFTER);
            if !retry {
                return None;
            }
        } else {
            tab.cover.failures = 0;
        }
        self.next_ticket = self.next_ticket.wrapping_add(1).max(1);
        tab.cover.address = tab.snapshot.artwork.clone();
        tab.cover.ticket = self.next_ticket;
        tab.cover.asked = Some(now);
        Some((self.next_ticket, tab.cover.address.clone()))
    }

    /// The fetcher's answer for `ticket`: a raster of exactly
    /// `MEDIA_COVER_BYTES`, or none. Whether what is held changed; an unknown
    /// or stale ticket changes nothing.
    pub fn cover_fetched(&mut self, ticket: u64, rgba: Option<Vec<u8>>) -> bool {
        let Some(tab) = self
            .tabs
            .values_mut()
            .find(|tab| ticket != 0 && tab.cover.ticket == ticket)
        else {
            return false;
        };
        tab.cover.ticket = 0;
        let new = rgba.filter(|rgba| rgba.len() == MEDIA_COVER_BYTES);
        tab.cover.failures = if new.is_some() {
            0
        } else {
            tab.cover.failures.saturating_add(1)
        };
        let changed = new != tab.cover.rgba;
        tab.cover.rgba = new;
        changed
    }

    /// The cover raster held for this tab.
    pub fn cover(&self, id: ItemId) -> Option<&[u8]> {
        self.tabs.get(&id)?.cover.rgba.as_deref()
    }

    /// The person brought this tab to the front: a player they closed on it
    /// comes back.
    pub fn recall(&mut self, id: ItemId) -> bool {
        self.tabs
            .get_mut(&id)
            .is_some_and(|tab| tab.dismissed.take().is_some())
    }

    /// The tab the player shows: the most recent to start playing among those
    /// `eligible` (the person's own tabs, of this window's profile) that are
    /// not `on_screen`, not finished, and not closed by the person, with when
    /// its page last reported.
    pub fn shown(
        &self,
        eligible: impl Fn(ItemId) -> bool,
        on_screen: impl Fn(ItemId) -> bool,
    ) -> Option<(ItemId, &MediaSnapshot, Instant)> {
        self.tabs
            .iter()
            .filter(|(id, tab)| {
                (tab.started > 0 || tab.snapshot.in_pip)
                    && !tab.snapshot.ended
                    && tab.dismissed.is_none()
                    && eligible(**id)
                    && !on_screen(**id)
            })
            .max_by_key(|(_, tab)| tab.started)
            .map(|(id, tab)| (*id, &tab.snapshot, tab.at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn media(item: &str, playing: bool) -> MediaSnapshot {
        MediaSnapshot {
            title: "Song".into(),
            artist: "Band".into(),
            duration: Some(180.0),
            position: 12.0,
            rate: 1.0,
            playing,
            waiting: false,
            ended: false,
            can_pip: false,
            in_pip: false,
            can_previous: false,
            can_next: false,
            item: item.into(),
            artwork: String::new(),
        }
    }

    fn shown(players: &MediaPlayers, front: &[ItemId]) -> Option<ItemId> {
        players
            .shown(|_| true, |id| front.contains(&id))
            .map(|(id, ..)| id)
    }

    #[test]
    fn a_report_is_read_whole_and_bounded() {
        let report = parse_report(
            r#"{"k":"1f","m":{"t":"  A\n\tsong ","a":"Band","d":200.5,"p":250,"r":1,"s":1,"w":0,"e":0,"q":1,"i":0,"n":"ab12"}}"#,
        )
        .unwrap();
        assert_eq!(report.token, "1f");
        let media = report.media.unwrap();
        assert_eq!(media.title, "A song");
        assert_eq!(media.duration, Some(200.5));
        assert_eq!(media.position, 200.5);
        assert!(media.playing && media.can_pip && !media.in_pip);
        assert!(!media.can_previous && !media.can_next);
        let skips = parse_report(
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0,"n":"2","b":0,"f":1}}"#,
        )
        .unwrap()
        .media
        .unwrap();
        assert!(!skips.can_previous && skips.can_next);
        assert_eq!(
            parse_report(r#"{"k":"00","m":null}"#),
            Some(MediaReport {
                token: "00".into(),
                media: None
            })
        );
        let live = parse_report(
            r#"{"k":"1","m":{"t":"","a":"","d":null,"p":5,"r":1,"s":1,"w":1,"e":0,"q":0,"i":0,"n":"2"}}"#,
        )
        .unwrap()
        .media
        .unwrap();
        assert_eq!(live.duration, None);
        assert!(live.waiting);
        let covered = parse_report(
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0,"n":"2","c":"https://i.scdn.co/image/ab67"}}"#,
        )
        .unwrap()
        .media
        .unwrap();
        assert_eq!(covered.artwork, "https://i.scdn.co/image/ab67");
        assert_eq!(skips.artwork, "");
        let far = "a".repeat(3000);
        for bad in [
            "http://x.example/a.jpg".to_owned(),
            "https://user:pw@x.example/a.jpg".to_owned(),
            "javascript:alert(1)".to_owned(),
            format!("https://x.example/{far}"),
        ] {
            let report = parse_report(&format!(
                r#"{{"k":"1","m":{{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0,"n":"2","c":"{bad}"}}}}"#
            ))
            .unwrap_or_else(|| panic!("the report still parses: {bad}"));
            assert_eq!(report.media.unwrap().artwork, "", "{bad}");
        }
        let long = "x".repeat(1000);
        let titled = parse_report(&format!(
            r#"{{"k":"1","m":{{"t":"{long}","a":"","d":1e300,"p":-4,"r":99,"s":0,"w":0,"e":0,"q":0,"i":0,"n":"2"}}}}"#
        ))
        .unwrap()
        .media
        .unwrap();
        assert_eq!(titled.title.chars().count(), MAX_MEDIA_TEXT);
        assert_eq!(titled.duration, None);
        assert_eq!(titled.position, 0.0);
        assert_eq!(titled.rate, 16.0);
    }

    #[test]
    fn a_malformed_report_is_refused() {
        for bad in [
            "",
            "null",
            r#"{"k":"","m":null}"#,
            r#"{"k":"zz","m":null}"#,
            r#"{"k":"12345678901234567","m":null}"#,
            r#"{"k":"1","m":null,"x":1}"#,
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":2,"w":0,"e":0,"q":0,"i":0,"n":"2"}}"#,
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0,"n":"<b>"}}"#,
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0,"n":"2","f":3}}"#,
            r#"{"k":"1","m":{"t":"","a":"","d":1,"p":0,"r":1,"s":1,"w":0,"e":0,"q":0,"i":0}}"#,
        ] {
            assert_eq!(parse_report(bad), None, "{bad}");
        }
        assert_eq!(
            parse_report(&format!(
                r#"{{"k":"1","m":null,"p":"{}"}}"#,
                "x".repeat(5000)
            )),
            None
        );
    }

    #[test]
    fn the_player_follows_the_latest_tab_to_start_playing_off_screen() {
        let (a, b) = (ItemId::generate(), ItemId::generate());
        let mut players = MediaPlayers::default();
        players.observe(a, Some(media("1", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(a));
        assert_eq!(shown(&players, &[a]), None);
        players.observe(b, Some(media("2", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(b));
        assert_eq!(shown(&players, &[b]), Some(a));
        // Pausing keeps the player, so it can resume; playing again is news.
        players.observe(a, Some(media("1", false)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(b));
        players.observe(a, Some(media("1", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(a));
    }

    #[test]
    fn a_tab_that_has_never_played_or_has_finished_is_not_shown() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        assert!(players.observe(a, Some(media("1", false)), Instant::now()));
        assert_eq!(shown(&players, &[]), None);
        players.observe(a, Some(media("1", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(a));
        let mut ended = media("1", false);
        ended.ended = true;
        players.observe(a, Some(ended), Instant::now());
        assert_eq!(shown(&players, &[]), None);
        assert!(players.observe(a, None, Instant::now()));
        assert!(players.get(a).is_none());
        assert!(!players.observe(a, None, Instant::now()));
    }

    #[test]
    fn a_first_paused_pip_report_is_eligible_without_claiming_playback_priority() {
        let (a, b) = (ItemId::generate(), ItemId::generate());
        let mut players = MediaPlayers::default();
        let mut pip = media("1", false);
        pip.in_pip = true;
        players.observe(a, Some(pip), Instant::now());
        assert_eq!(shown(&players, &[]), Some(a));
        assert_eq!(shown(&players, &[a]), None);
        players.observe(b, Some(media("2", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(b));
        players.observe(a, Some(media("1", false)), Instant::now());
        assert_eq!(shown(&players, &[b]), None);
    }

    #[test]
    fn closing_the_player_holds_until_the_tab_plays_again_or_is_recalled() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        players.observe(a, Some(media("1", true)), Instant::now());
        assert!(players.dismiss(a));
        assert!(!players.dismiss(a));
        assert_eq!(shown(&players, &[]), None);
        players.observe(a, Some(media("1", false)), Instant::now());
        assert_eq!(shown(&players, &[]), None);
        // Playing again brings it back.
        players.observe(a, Some(media("1", true)), Instant::now());
        assert_eq!(shown(&players, &[]), Some(a));
        // An unchanged playing report is not a new start.
        assert!(players.dismiss(a));
        players.observe(a, Some(media("1", true)), Instant::now());
        assert_eq!(shown(&players, &[]), None);
        players.observe(a, Some(media("1", false)), Instant::now());
        assert_eq!(shown(&players, &[]), None);
        assert!(players.recall(a));
        assert!(!players.recall(a));
        assert_eq!(shown(&players, &[]), Some(a));
    }

    fn covered(item: &str, artwork: &str) -> MediaSnapshot {
        MediaSnapshot {
            artwork: artwork.into(),
            ..media(item, true)
        }
    }

    #[test]
    fn a_cover_is_wanted_once_per_address_and_a_stale_answer_is_ignored() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        assert_eq!(
            players.cover_wanted(a, Instant::now()),
            None,
            "an unknown tab"
        );
        players.observe(a, Some(covered("1", "https://i.scdn.co/a")), Instant::now());
        let (first, address) = players.cover_wanted(a, Instant::now()).unwrap();
        assert_eq!(address, "https://i.scdn.co/a");
        assert_eq!(
            players.cover_wanted(a, Instant::now()),
            None,
            "asked once per address"
        );
        assert!(!players.cover_fetched(first + 1, Some(vec![1; MEDIA_COVER_BYTES])));
        assert!(players.cover_fetched(first, Some(vec![1; MEDIA_COVER_BYTES])));
        assert_eq!(players.cover(a).map(<[u8]>::len), Some(MEDIA_COVER_BYTES));
        assert!(
            !players.cover_fetched(first, Some(vec![2; MEDIA_COVER_BYTES])),
            "answered once"
        );
        // A new address asks again; the old raster stays until the answer.
        players.observe(a, Some(covered("2", "https://i.scdn.co/b")), Instant::now());
        let (second, _) = players.cover_wanted(a, Instant::now()).unwrap();
        assert_ne!(first, second);
        assert!(players.cover(a).is_some());
        assert!(players.cover_fetched(second, Some(vec![2; MEDIA_COVER_BYTES])));
        assert_eq!(players.cover(a).unwrap()[0], 2);
    }

    #[test]
    fn a_failed_cover_is_asked_again_a_bounded_number_of_times_five_seconds_apart() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        let start = Instant::now();
        players.observe(a, Some(covered("1", "https://i.ytimg.com/a")), start);
        let (first, address) = players.cover_wanted(a, start).unwrap();
        // While the first request is in flight nothing else is asked.
        assert_eq!(players.cover_wanted(a, start + COVER_RETRY_AFTER * 2), None);
        assert!(!players.cover_fetched(first, None), "nothing held changed");
        // Too soon after the last request.
        assert_eq!(
            players.cover_wanted(a, start + Duration::from_secs(4)),
            None
        );
        let at = start + COVER_RETRY_AFTER;
        let (second, again) = players.cover_wanted(a, at).unwrap();
        assert_eq!(again, address);
        assert_ne!(first, second);
        // The late answer of the first ticket is ignored.
        assert!(!players.cover_fetched(first, Some(vec![1; MEDIA_COVER_BYTES])));
        assert_eq!(players.cover(a), None);
        assert!(!players.cover_fetched(second, None));
        // The spacing runs from the latest request.
        assert_eq!(players.cover_wanted(a, at + Duration::from_secs(4)), None);
        let at = at + COVER_RETRY_AFTER;
        let (third, _) = players.cover_wanted(a, at).unwrap();
        assert!(!players.cover_fetched(third, None));
        // One try and two retries: no more, however long it waits.
        for minutes in 1..4 {
            assert_eq!(
                players.cover_wanted(a, at + Duration::from_secs(60 * minutes)),
                None
            );
        }
    }

    #[test]
    fn a_retried_cover_that_decodes_is_kept_and_not_asked_again() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        let start = Instant::now();
        players.observe(a, Some(covered("1", "https://i.ytimg.com/a")), start);
        let (first, _) = players.cover_wanted(a, start).unwrap();
        players.cover_fetched(first, None);
        let at = start + COVER_RETRY_AFTER;
        let (second, _) = players.cover_wanted(a, at).unwrap();
        assert!(players.cover_fetched(second, Some(vec![5; MEDIA_COVER_BYTES])));
        assert_eq!(players.cover(a).unwrap()[0], 5);
        assert_eq!(players.cover_wanted(a, at + COVER_RETRY_AFTER * 4), None);
    }

    #[test]
    fn a_new_address_starts_its_own_retry_count() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        let start = Instant::now();
        players.observe(a, Some(covered("1", "https://i.ytimg.com/a")), start);
        let mut at = start;
        for _ in 0..=MAX_COVER_RETRIES {
            let (ticket, _) = players.cover_wanted(a, at).unwrap();
            players.cover_fetched(ticket, None);
            at += COVER_RETRY_AFTER;
        }
        assert_eq!(players.cover_wanted(a, at), None, "retries are used up");
        // Another item's address is asked at once, and retried in its turn.
        players.observe(a, Some(covered("2", "https://i.ytimg.com/b")), at);
        let (ticket, address) = players.cover_wanted(a, at).unwrap();
        assert_eq!(address, "https://i.ytimg.com/b");
        players.cover_fetched(ticket, None);
        assert!(players.cover_wanted(a, at + COVER_RETRY_AFTER).is_some());
    }

    #[test]
    fn a_wrong_sized_raster_counts_as_a_failed_answer_to_retry() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        let start = Instant::now();
        players.observe(a, Some(covered("1", "https://i.ytimg.com/a")), start);
        let (ticket, _) = players.cover_wanted(a, start).unwrap();
        players.cover_fetched(ticket, Some(vec![1; 10]));
        assert!(players.cover_wanted(a, start + COVER_RETRY_AFTER).is_some());
    }

    #[test]
    fn a_wrong_sized_raster_or_no_artwork_leaves_no_cover() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        players.observe(a, Some(covered("1", "https://i.scdn.co/a")), Instant::now());
        let (ticket, _) = players.cover_wanted(a, Instant::now()).unwrap();
        assert!(!players.cover_fetched(ticket, Some(vec![1; 10])));
        assert_eq!(players.cover(a), None);
        let (ticket, _) = {
            players.observe(a, Some(covered("1", "https://i.scdn.co/b")), Instant::now());
            players.cover_wanted(a, Instant::now()).unwrap()
        };
        assert!(players.cover_fetched(ticket, Some(vec![1; MEDIA_COVER_BYTES])));
        assert!(players.cover(a).is_some());
        // None answered after a raster clears it; no artwork clears it too.
        players.observe(a, Some(covered("1", "https://i.scdn.co/c")), Instant::now());
        let (ticket, _) = players.cover_wanted(a, Instant::now()).unwrap();
        assert!(players.cover_fetched(ticket, None));
        assert_eq!(players.cover(a), None);
        players.observe(a, Some(covered("1", "https://i.scdn.co/d")), Instant::now());
        let (ticket, _) = players.cover_wanted(a, Instant::now()).unwrap();
        players.cover_fetched(ticket, Some(vec![3; MEDIA_COVER_BYTES]));
        players.observe(a, Some(covered("1", "")), Instant::now());
        assert_eq!(players.cover_wanted(a, Instant::now()), None);
        assert_eq!(players.cover(a), None);
    }

    #[test]
    fn forgetting_a_tab_drops_its_cover() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        players.observe(a, Some(covered("1", "https://i.scdn.co/a")), Instant::now());
        let (ticket, _) = players.cover_wanted(a, Instant::now()).unwrap();
        players.cover_fetched(ticket, Some(vec![1; MEDIA_COVER_BYTES]));
        assert!(players.forget(a));
        assert_eq!(players.cover(a), None);
        assert!(!players.cover_fetched(ticket, Some(vec![1; MEDIA_COVER_BYTES])));
        assert_eq!(encode_cover(&[0; 10]), None);
        assert_eq!(encode_cover(&[0; MEDIA_COVER_BYTES]).unwrap().len(), 21848);
    }

    #[test]
    fn only_eligible_tabs_are_shown_and_closed_tabs_are_forgotten() {
        let (a, b) = (ItemId::generate(), ItemId::generate());
        let mut players = MediaPlayers::default();
        players.observe(a, Some(media("1", true)), Instant::now());
        players.observe(b, Some(media("2", true)), Instant::now());
        assert_eq!(
            players.shown(|id| id == a, |_| false).map(|(id, ..)| id),
            Some(a)
        );
        assert!(players.forget(b));
        assert_eq!(shown(&players, &[]), Some(a));
        assert!(!players.forget(b));
    }

    #[test]
    fn playback_runs_on_from_the_report_only_while_it_plays() {
        let mut playing = media("1", true);
        playing.rate = 2.0;
        assert_eq!(playing.position_after(3.0), 18.0);
        assert_eq!(playing.position_after(1000.0), 180.0);
        assert_eq!(playing.position_after(f64::NAN), 12.0);
        let mut waiting = playing.clone();
        waiting.waiting = true;
        assert_eq!(waiting.position_after(3.0), 12.0);
        assert_eq!(media("1", false).position_after(3.0), 12.0);
    }

    #[test]
    fn an_unchanged_report_changes_nothing() {
        let a = ItemId::generate();
        let mut players = MediaPlayers::default();
        assert!(players.observe(a, Some(media("1", true)), Instant::now()));
        assert!(!players.observe(a, Some(media("1", true)), Instant::now()));
        let mut moved = media("1", true);
        moved.position = 40.0;
        assert!(players.observe(a, Some(moved), Instant::now()));
    }
}
