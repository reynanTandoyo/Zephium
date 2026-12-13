//! A tab's media for the sidebar's player. Nothing is polled and nothing is
//! installed in a page that does not play: the shell asks for a watch when a
//! tab starts making sound, and one host-initiated evaluation then waits in
//! the page for its media to change (play, pause, a seek, a new item, picture
//! in picture) and answers with what it is doing. The host asks again from
//! the answer until the document has no media left and nothing comes back on
//! its next change. Progress between answers is the chrome's arithmetic, not
//! the page's.

/// Finds the media element the player follows: in the document and up to
/// seven same-origin frames and their open shadow roots (eight levels, 64
/// roots and 4096 inspected elements at most), the one playing and heard, else
/// one paused part way, else one finished; the longest wins a tie. Both scripts use it, so
/// they agree on the element without sharing any state.
///
/// `skipControl` finds the page's own previous or next button where the site
/// is known to have one (YouTube, YouTube Music, Spotify): shown, enabled, in
/// the top document. Elsewhere, and on any failure, there is none.
const CHOOSE_JS: &str = r#"
  function documents() {
    var list = [document], depths = [0], docCount = 1, nodeCount = 0;
    for (var i = 0; i < list.length; i++) {
      var root = list[i], doc = root.ownerDocument || root;
      var walker = doc.createTreeWalker(root, 1), node;
      while (nodeCount < 4096 && (node = walker.nextNode())) {
        nodeCount++;
        if (node.shadowRoot && depths[i] < 8 && list.length < 64) {
          list.push(node.shadowRoot); depths.push(depths[i] + 1);
        }
      }
      var frames = root.querySelectorAll('iframe,frame');
      for (var f = 0; f < frames.length && f < 64 && docCount < 8; f++) {
        var frame = frames[f];
        try {
          if (frame.contentDocument && list.indexOf(frame.contentDocument) < 0 && list.length < 64) {
            list.push(frame.contentDocument); depths.push(0); docCount++;
          }
        } catch (_) {}
      }
    }
    return list;
  }
  function choose(docs) {
    var best = null, bestRank = -1, bestLength = -1;
    for (var i = 0; i < docs.length; i++) {
      var nodes = docs[i].querySelectorAll('video,audio');
      for (var j = 0; j < nodes.length && j < 64; j++) {
        var el = nodes[j];
        if (!el.currentSrc && !el.srcObject) continue;
        var playing = !el.paused && !el.ended;
        var resumable = el.paused && !el.ended && el.currentTime > 0;
        if (!playing && !resumable && !el.ended) continue;
        var heard = !el.muted && el.volume > 0;
        var rank = playing ? (heard ? 5 : 3) : resumable ? (heard ? 4 : 2) : heard ? 1 : 0;
        var length = isFinite(el.duration) ? el.duration : 0;
        if (rank > bestRank || (rank === bestRank && length > bestLength)) {
          best = el; bestRank = rank; bestLength = length;
        }
      }
    }
    return best;
  }
  function skipControl(forward) {
    try {
      var host = String(location.hostname || ''), selector = null;
      if (host === 'music.youtube.com')
        selector = forward ? 'ytmusic-player-bar .next-button' : 'ytmusic-player-bar .previous-button';
      else if (host === 'youtube.com' || /\.youtube\.com$/.test(host))
        selector = forward ? '.ytp-next-button' : '.ytp-prev-button';
      else if (host === 'open.spotify.com')
        selector = forward ? '[data-testid="control-button-skip-forward"]'
          : '[data-testid="control-button-skip-back"]';
      if (!selector) return null;
      var el = document.querySelector(selector);
      if (!el || el.disabled || el.getAttribute('aria-disabled') === 'true') return null;
      if (el.getClientRects().length === 0) return null;
      var style = getComputedStyle(el);
      return style.display === 'none' || style.visibility === 'hidden' ? null : el;
    } catch (_) { return null; }
  }
  // Spotify plays from a media element that is not in the page (T-806): what
  // the page holds is a short muted clip. Its own player bar is the truth
  // there, so the play/pause button and the times beside the bar stand in.
  function spotifyBar() {
    try {
      if (String(location.hostname || '') !== 'open.spotify.com') return null;
      var button = document.querySelector('[data-testid="control-button-playpause"]');
      if (!button) return null;
      return {
        button: button,
        position: document.querySelector('[data-testid="playback-position"]'),
        duration: document.querySelector('[data-testid="playback-duration"]')
      };
    } catch (_) { return null; }
  }
  // "3:21", "1:02:03" or a remaining "-2:16" in seconds; null for anything else.
  function clock(text) {
    var match = /^\s*[-\u2212]?\s*(?:(\d{1,3}):)?(\d{1,3}):(\d{2})\s*$/.exec(String(text || ''));
    if (!match) return null;
    return (Number(match[1] || 0) * 60 + Number(match[2])) * 60 + Number(match[3]);
  }
  // The cover's https address from the page's Media Session: the smallest
  // artwork at least 128 px on its short side, else the largest declared, else
  // the first; on a YouTube watch page without one, the video's thumbnail.
  // Only the address leaves the page (T-826); '' on any failure.
  function artwork(meta) {
    try {
      var list = meta && meta.artwork, best = null, bestSide = -1, wide = null, wideSide = -1;
      var count = list && typeof list.length === 'number' ? Math.min(list.length, 16) : 0;
      for (var i = 0; i < count; i++) {
        var art = list[i];
        if (!art || !art.src) continue;
        var found = /(\d{1,5})x(\d{1,5})/i.exec(String(art.sizes || ''));
        var side = found ? Math.min(Number(found[1]), Number(found[2])) : 0;
        if (side >= 128 && (best === null || side < bestSide)) { best = art; bestSide = side; }
        if (wide === null || side > wideSide) { wide = art; wideSide = side; }
      }
      var chosen = best || wide;
      if (chosen && typeof URL === 'function') {
        var address = new URL(String(chosen.src), document.baseURI || location.href).href;
        if (address.indexOf('https://') === 0 && address.length <= 2048) return address;
      }
      var host = String(location.hostname || '');
      if (host === 'youtube.com' || host === 'www.youtube.com' || host === 'm.youtube.com') {
        var id = /[?&]v=([A-Za-z0-9_-]{11})(?:&|$)/.exec(String(location.search || ''));
        if (id) return 'https://i.ytimg.com/vi/' + id[1] + '/mqdefault.jpg';
      }
    } catch (_) {}
    return '';
  }
  function sessionPlaying() {
    try {
      var state = navigator.mediaSession && navigator.mediaSession.playbackState;
      return state === 'playing' ? true : state === 'paused' ? false : null;
    } catch (_) { return null; }
  }
"#;

/// Waits for the page's media to change and answers with a JSON report
/// `{"k": token, "m": null | {"t", "a", "d", "p", "r", "s", "w", "e", "q",
/// "i", "n", "b", "f", "c"}}` (see `zephium_core::media::parse_report`).
///
/// It answers at once when the state differs from `last` (the token of the
/// previous answer), and otherwise on the first media event that changes it,
/// or on any seek. Events are gathered for 300 ms before the page is read, so
/// a burst (a new item loading, a play that waits for data) is one answer.
/// Listeners, the title observer and the one timer are removed before every
/// answer, and a newer watch of the same document cancels this one.
pub(super) const MEDIA_WATCH_JS: &str = r#"(function(last){
  'use strict';
  var STOP = '__zephium_media_stop__';
  var GATHER_MS = 300;
  var EVENTS = ['play', 'playing', 'pause', 'waiting', 'ended', 'emptied', 'loadedmetadata',
      'durationchange', 'seeked', 'ratechange', 'enterpictureinpicture',
      'leavepictureinpicture', 'webkitpresentationmodechanged'];
  var win = window;
  __CHOOSE__
  function hash(text) {
    var value = 0x811c9dc5;
    for (var i = 0; i < text.length; i++) {
      value ^= text.charCodeAt(i);
      value = Math.imul(value, 0x01000193) >>> 0;
    }
    return value.toString(16);
  }
  function report(docs) {
    var el = choose(docs);
    if (!el) return {k: hash('none'), m: null};
    var meta = null;
    try { meta = navigator.mediaSession && navigator.mediaSession.metadata; } catch (_) {}
    var title = meta ? String(meta.title || '').slice(0, 512) : '';
    var artist = meta ? String(meta.artist || '').slice(0, 512) : '';
    var duration = isFinite(el.duration) && el.duration > 0 ? Number(el.duration) : null;
    var playing = !el.paused && !el.ended;
    var video = el.localName === 'video', owner = el.ownerDocument;
    var pip = video && (owner.pictureInPictureElement === el ||
        el.getRootNode().pictureInPictureElement === el ||
        el.webkitPresentationMode === 'picture-in-picture');
    var canPip = video && !el.disablePictureInPicture && el.videoWidth > 0 &&
        ((owner.pictureInPictureEnabled && typeof el.requestPictureInPicture === 'function') ||
         (typeof el.webkitSupportsPresentationMode === 'function' &&
          el.webkitSupportsPresentationMode('picture-in-picture')));
    var item = hash(String(el.currentSrc || '').slice(0, 2048) + '\n' + title + '\n' + artist);
    var art = artwork(meta);
    var media = {
      t: title, a: artist, d: duration, p: Number(el.currentTime) || 0,
      r: Number(el.playbackRate) || 0, s: playing ? 1 : 0,
      w: playing && el.readyState < 3 ? 1 : 0, e: el.ended ? 1 : 0,
      q: canPip ? 1 : 0, i: pip ? 1 : 0, n: item,
      b: skipControl(false) ? 1 : 0, f: skipControl(true) ? 1 : 0, c: art
    };
    var state = [title, artist, duration === null ? null : Math.round(duration), media.r,
        media.s, media.w, media.e, media.q, media.i, item, media.b, media.f, art];
    return {k: hash(JSON.stringify(state)), m: media};
  }
  // Spotify's bar: playing while its time moves, or, once the button's label
  // while it moved is known, while the button shows that label (any language).
  // The label is learnt when it stays put while the time moves, or when it
  // changes right after the time moved (a pause): nothing is polled, the bar's
  // own changes wake the watch. A time that jumps where the clock did not take
  // it is a seek or a new item.
  var SPOTIFY = '__zephium_media_spotify__';
  function spotifyReport(bar) {
    var memo = win[SPOTIFY];
    if (!memo || typeof memo !== 'object') {
      memo = {};
      try { win[SPOTIFY] = memo; } catch (_) {}
    }
    var now = Date.now();
    var position = clock(bar.position && bar.position.textContent);
    var shown = String((bar.duration && bar.duration.textContent) || '').trim();
    var duration = clock(shown);
    if (duration !== null && /^[-\u2212]/.test(shown))
      duration = position === null ? null : position + duration;
    // Moving: the time went on since the last read about as the clock did.
    var moving = false;
    if (position !== null && memo.position !== position) {
      if (typeof memo.position === 'number') {
        var expected = memo.position + (now - memo.at) / 1000;
        if (Math.abs(position - expected) > 3) memo.jumps = (memo.jumps || 0) + 1;
        else moving = position > memo.position;
      }
      memo.position = position;
      memo.at = now;
    }
    var label = String(bar.button.getAttribute('aria-label') || '');
    if (label && memo.lastLabel === label && moving) memo.playingLabel = label;
    else if (label && memo.lastLabel && memo.lastLabel !== label && !moving && memo.lastMoving)
      memo.playingLabel = memo.lastLabel;
    memo.lastLabel = label;
    memo.lastMoving = moving;
    var playing = sessionPlaying();
    if (playing === null && memo.playingLabel) playing = label === memo.playingLabel;
    if (playing === null) playing = moving;
    var meta = null;
    try { meta = navigator.mediaSession && navigator.mediaSession.metadata; } catch (_) {}
    var title = meta ? String(meta.title || '').slice(0, 512) : '';
    var artist = meta ? String(meta.artist || '').slice(0, 512) : '';
    var item = hash('spotify\n' + title + '\n' + artist);
    var art = artwork(meta);
    var media = {
      t: title, a: artist, d: duration !== null && duration > 0 ? duration : null,
      p: position || 0, r: 1, s: playing ? 1 : 0, w: 0, e: 0, q: 0, i: 0, n: item,
      b: skipControl(false) ? 1 : 0, f: skipControl(true) ? 1 : 0, c: art
    };
    var state = [title, artist, media.d === null ? null : Math.round(media.d), 1, media.s,
        0, 0, 0, 0, item, media.b, media.f, memo.jumps || 0, art];
    return {k: hash(JSON.stringify(state)), m: media};
  }
  function read() {
    var bar = spotifyBar();
    return bar ? spotifyReport(bar) : report(documents());
  }
  return new Promise(function(resolve) {
    var settled = false, timer = 0, seeked = false, observer = null, docs = [];
    var barObserver = null;
    function cleanup() {
      settled = true;
      for (var i = 0; i < docs.length; i++) {
        for (var j = 0; j < EVENTS.length; j++) {
          try { docs[i].removeEventListener(EVENTS[j], changed, true); } catch (_) {}
        }
      }
      try { if (observer) observer.disconnect(); } catch (_) {}
      try { if (barObserver) barObserver.disconnect(); } catch (_) {}
      if (timer) { try { win.clearTimeout(timer); } catch (_) {} }
      try { if (win[STOP] === stop) delete win[STOP]; } catch (_) {}
    }
    function stop() { if (!settled) { cleanup(); resolve(null); } }
    function answer(always) {
      if (settled) return;
      var now = read();
      if (!always && now.k === last) return;
      cleanup();
      resolve(JSON.stringify(now));
    }
    function gathered() {
      timer = 0;
      var always = seeked;
      seeked = false;
      answer(always);
    }
    function changed(event) {
      if (settled) return;
      if (event && event.type === 'seeked') seeked = true;
      if (!timer) timer = win.setTimeout(gathered, GATHER_MS);
    }
    try {
      var earlier = win[STOP];
      if (typeof earlier === 'function') earlier();
      win[STOP] = stop;
      docs = documents();
      for (var i = 0; i < docs.length; i++) {
        for (var j = 0; j < EVENTS.length; j++) docs[i].addEventListener(EVENTS[j], changed, true);
      }
      var title = document.querySelector('title');
      if (title) {
        observer = new MutationObserver(function() { changed(null); });
        observer.observe(title, {childList: true, characterData: true, subtree: true});
      }
      var bar = spotifyBar();
      if (bar) {
        barObserver = new MutationObserver(function() { changed(null); });
        barObserver.observe(bar.button, {attributes: true, attributeFilter: ['aria-label']});
        if (bar.position)
          barObserver.observe(bar.position, {childList: true, characterData: true, subtree: true});
      }
      answer(false);
    } catch (_) {
      if (!settled) { cleanup(); resolve(null); }
    }
  });
})(__LAST__)"#;

/// Acts on the element the watch follows. Run as the browser's own gesture,
/// in the content world automatic picture in picture uses, never the page's.
pub(super) const MEDIA_ACTION_JS: &str = r#"(async (action, value) => {
  __CHOOSE__
  try {
    if (action === 'previous' || action === 'next') {
      const control = skipControl(action === 'next');
      if (!control) return false;
      control.click();
      return true;
    }
    const bar = spotifyBar();
    if (bar) {
      if (action !== 'play' && action !== 'pause') return false;
      // Already where it was asked to be: pressing the button would undo it.
      if (sessionPlaying() === (action === 'play')) return true;
      bar.button.click();
      return true;
    }
    const el = choose(documents());
    if (!el) return false;
    if (action === 'play') await el.play();
    else if (action === 'pause') el.pause();
    else if (action === 'seek') {
      if (!isFinite(el.duration)) return false;
      el.currentTime = Math.min(Math.max(0, value), el.duration);
    } else if (action === 'pip') {
      if (el.localName !== 'video') return false;
      const doc = el.ownerDocument;
      if (doc.pictureInPictureElement === el || el.getRootNode().pictureInPictureElement === el)
        await doc.exitPictureInPicture();
      else if (el.webkitPresentationMode === 'picture-in-picture') el.webkitSetPresentationMode('inline');
      else if (doc.pictureInPictureEnabled && typeof el.requestPictureInPicture === 'function')
        await el.requestPictureInPicture();
      else if (typeof el.webkitSetPresentationMode === 'function')
        el.webkitSetPresentationMode('picture-in-picture');
    }
    return true;
  } catch { return false; }
})"#;

pub(super) fn watch_expression(last: Option<&str>) -> String {
    let last = last
        .filter(|token| super::favicon::valid_token(token))
        .map_or_else(|| "null".to_owned(), |token| format!("\"{token}\""));
    MEDIA_WATCH_JS
        .replace("__CHOOSE__", CHOOSE_JS)
        .replace("__LAST__", &last)
}

/// What the watch does after an answer: wait on from the answer's state
/// (with whether that state has media), or stop. Media that goes away right
/// after it played, as between two items of a playlist, is waited on once
/// more from "none", so the next item is reported although the tab never
/// went quiet and so never asked for a new watch (T-771: a muted tab stays
/// "audible" across a track change). A document that had no media when its
/// answer came, or a failed answer, ends the watch.
pub(super) fn next_watch(
    report: Option<&zephium_core::media::MediaReport>,
    after_media: bool,
) -> Option<(String, bool)> {
    let report = report?;
    let media = report.media.is_some();
    (media || after_media).then(|| (report.token.clone(), media))
}

/// The action for the document at `url` only; `None` for a seek that is not a
/// finite time.
pub(super) fn action_expression(
    url: &str,
    action: zephium_core::ports::engine::MediaAction,
) -> Option<String> {
    use zephium_core::ports::engine::MediaAction;
    let (name, value) = match action {
        MediaAction::Play => ("play", 0.0),
        MediaAction::Pause => ("pause", 0.0),
        MediaAction::Seek(seconds) if seconds.is_finite() && seconds >= 0.0 => ("seek", seconds),
        MediaAction::Seek(_) => return None,
        MediaAction::PictureInPicture => ("pip", 0.0),
        MediaAction::Previous => ("previous", 0.0),
        MediaAction::Next => ("next", 0.0),
    };
    let url = serde_json::to_string(url).ok()?;
    let script = MEDIA_ACTION_JS.replace("__CHOOSE__", CHOOSE_JS);
    Some(format!(
        "location.href === {url} ? ({script})('{name}', {value}) : false"
    ))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod supported {
    use super::*;
    use crate::host::EngineHost;
    use crate::navigation_epoch::NavigationEpoch;
    use std::rc::Rc;
    use zephium_core::ids::ItemId;
    use zephium_core::media::{parse_report, MediaReport};
    use zephium_core::ports::engine::{EngineEvent, MediaAction};

    fn web(url: &str) -> bool {
        url.starts_with("https://") || url.starts_with("http://")
    }

    impl EngineHost {
        /// Starts watching the committed document of `id`, unless a watch is
        /// already running.
        pub(crate) fn watch_media(&mut self, id: ItemId) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            if view.media_watch.get().1 {
                return;
            }
            let Some((epoch, page_url)) = view.navigation.committed_snapshot() else {
                return;
            };
            if !web(&page_url) {
                return;
            }
            let generation = view.media_watch.get().0.wrapping_add(1).max(1);
            view.media_watch.set((generation, true));
            self.media_watch_run(id, generation, epoch, None, false);
        }

        fn media_watch_run(
            &self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            last: Option<String>,
            after_media: bool,
        ) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let started = crate::platform::cosmetic_pull::evaluate(
                &view.view,
                &watch_expression(last.as_deref()),
                move |answer| {
                    let report = answer.as_deref().and_then(parse_report);
                    let _ = crate::host::try_with(move |host| {
                        host.media_watch_report(id, generation, epoch, report, after_media);
                    });
                },
            );
            if !started {
                view.media_watch.set((generation, false));
            }
        }

        fn media_watch_report(
            &mut self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            report: Option<MediaReport>,
            after_media: bool,
        ) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            if view.media_watch.get() != (generation, true) {
                return;
            }
            if view.navigation.current_committed() != Some(epoch) {
                // The answer came from the document being left; the committed
                // one is asked afresh, and says itself whether it has media.
                view.media_watch.set((generation, false));
                self.watch_media(id);
                return;
            }
            let media = report
                .as_ref()
                .and_then(|report| report.media.clone())
                .map(Box::new);
            view.event_permit
                .emit(&self.sink, EngineEvent::MediaChanged { id, media });
            match next_watch(report.as_ref(), after_media) {
                Some((token, has_media)) => {
                    self.media_watch_run(id, generation, epoch, Some(token), has_media)
                }
                None => view.media_watch.set((generation, false)),
            }
        }

        pub(crate) fn media_action(&self, id: ItemId, action: MediaAction) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let Some((epoch, url)) = view.navigation.committed_snapshot() else {
                return;
            };
            if !web(&url) {
                return;
            }
            let Some(script) = action_expression(&url, action) else {
                return;
            };
            let permit = view.event_permit.clone();
            let navigation = view.navigation.clone();
            let current: Rc<dyn Fn() -> bool> = Rc::new(move || {
                permit.active_token().is_some() && navigation.current_committed() == Some(epoch)
            });
            crate::platform::imp::automatic_pip(&view.view, script, current);
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl super::EngineHost {
    pub(crate) fn watch_media(&mut self, _id: zephium_core::ids::ItemId) {}
    pub(crate) fn media_action(
        &self,
        _id: zephium_core::ids::ItemId,
        _action: zephium_core::ports::engine::MediaAction,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::ports::engine::MediaAction;

    #[test]
    fn media_and_automatic_pip_scripts_preserve_bounded_frame_discovery() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scripts/test-automatic-pip.mjs");
        let output = std::process::Command::new("node")
            .arg("--test")
            .arg(script)
            .output()
            .expect("Node runs the media script tests");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn the_watch_reports_artwork_from_the_shared_prelude() {
        let script = watch_expression(None);
        assert!(script.contains("function artwork(meta)"));
        assert!(script.contains("c: art"));
        assert_eq!(script.matches("c: art").count(), 2);
    }

    #[test]
    fn the_watch_resumes_only_from_a_short_hex_token() {
        assert!(watch_expression(None).ends_with("})(null)"));
        assert!(watch_expression(Some("1a2b")).ends_with("})(\"1a2b\")"));
        for hostile in ["", "\");alert(1);(\"", "0123456789abcdef0", "g1"] {
            assert!(
                watch_expression(Some(hostile)).ends_with("})(null)"),
                "{hostile}"
            );
        }
        let expression = watch_expression(None);
        assert!(!expression.contains("__LAST__") && !expression.contains("__CHOOSE__"));
        assert!(expression.contains("function choose(docs)"));
    }

    #[test]
    fn the_watch_removes_what_it_installs_and_never_polls() {
        // Every path that resolves goes through `cleanup` first.
        assert_eq!(MEDIA_WATCH_JS.matches("resolve(").count(), 3);
        assert!(MEDIA_WATCH_JS.contains("removeEventListener(EVENTS[j], changed, true)"));
        assert!(MEDIA_WATCH_JS.contains("observer.disconnect()"));
        assert!(MEDIA_WATCH_JS.contains("clearTimeout(timer)"));
        // One pending timer at a time, armed only by an event.
        assert_eq!(MEDIA_WATCH_JS.matches("setTimeout").count(), 1);
        assert!(MEDIA_WATCH_JS.contains("if (!timer) timer = win.setTimeout"));
        for polling in [
            "setInterval",
            "requestAnimationFrame",
            "'timeupdate'",
            "'volumechange'",
        ] {
            assert!(!MEDIA_WATCH_JS.contains(polling), "{polling}");
            assert!(!CHOOSE_JS.contains(polling), "{polling}");
        }
    }

    #[test]
    fn an_action_names_its_document_and_carries_only_a_finite_time() {
        let url = "https://a.example/watch?v=1\"; alert(1); \"";
        let play = action_expression(url, MediaAction::Play).unwrap();
        assert!(play
            .starts_with(r#"location.href === "https://a.example/watch?v=1\"; alert(1); \"" ? "#));
        assert!(play.ends_with("('play', 0) : false"));
        assert!(action_expression(url, MediaAction::Seek(12.5))
            .unwrap()
            .ends_with("('seek', 12.5) : false"));
        assert!(action_expression(url, MediaAction::PictureInPicture)
            .unwrap()
            .ends_with("('pip', 0) : false"));
        for bad in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(action_expression(url, MediaAction::Seek(bad)).is_none());
        }
        assert!(action_expression(url, MediaAction::Previous)
            .unwrap()
            .ends_with("('previous', 0) : false"));
        assert!(action_expression(url, MediaAction::Next)
            .unwrap()
            .ends_with("('next', 0) : false"));
    }

    fn answer(token: &str, media: bool) -> zephium_core::media::MediaReport {
        let snapshot = media.then(|| zephium_core::media::MediaSnapshot {
            title: "Song".into(),
            artist: String::new(),
            duration: Some(200.0),
            position: 0.0,
            rate: 1.0,
            playing: true,
            waiting: false,
            ended: false,
            can_pip: false,
            in_pip: false,
            can_previous: true,
            can_next: true,
            item: "1a".into(),
            artwork: String::new(),
        });
        zephium_core::media::MediaReport {
            token: token.into(),
            media: snapshot,
        }
    }

    #[test]
    fn the_watch_waits_through_a_gap_between_two_items() {
        // T-771: media that went away right after it played (a track change
        // in a muted tab, which never goes quiet) is waited on from "none".
        assert_eq!(
            next_watch(Some(&answer("a1", true)), false),
            Some(("a1".into(), true))
        );
        assert_eq!(
            next_watch(Some(&answer("b2", false)), true),
            Some(("b2".into(), false))
        );
        // The next item playing carries the watch on as before.
        assert_eq!(
            next_watch(Some(&answer("c3", true)), false),
            Some(("c3".into(), true))
        );
    }

    #[test]
    fn the_watch_ends_on_a_document_without_media_or_a_failed_answer() {
        // A first answer without media, or a second "none" after the gap,
        // leaves nothing installed in the page.
        assert_eq!(next_watch(Some(&answer("b2", false)), false), None);
        assert_eq!(next_watch(None, true), None);
        assert_eq!(next_watch(None, false), None);
    }

    #[test]
    fn skipping_presses_only_a_known_site_control() {
        // T-693: only the named sites' own buttons, read in the shared prelude.
        for selector in [
            "'.ytp-next-button'",
            "'.ytp-prev-button'",
            "'ytmusic-player-bar .next-button'",
            "'ytmusic-player-bar .previous-button'",
            "control-button-skip-forward",
            "control-button-skip-back",
        ] {
            assert!(CHOOSE_JS.contains(selector), "{selector}");
        }
        assert!(MEDIA_ACTION_JS.contains("control.click()"));
        assert!(watch_expression(None).contains("b: skipControl(false) ? 1 : 0"));
    }
}
