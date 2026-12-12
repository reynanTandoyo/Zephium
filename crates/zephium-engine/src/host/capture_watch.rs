//! Fork (T-781): a tab's camera and microphone use on Windows.
//!
//! WebView2 has no capture-state API, so the document-start tracker in
//! `capture_tracker.js` records the live camera and microphone tracks of the
//! top document in its page world. The host asks it through one pending
//! host-initiated evaluation per committed document (no web message, host
//! object or polling): the answer comes at once for a new document and then
//! only when the state changes, and is validated here before it becomes the
//! same [`EngineEvent::MediaCaptureChanged`] the macOS observer reports, for
//! the exact navigation it was read from. Stopping capture stops the tracks
//! the tracker holds; the indicator follows only what the tracker reports
//! afterwards.
//!
//! Limits, by construction: capture started inside a child frame (its own
//! document and realm) is not seen, and the state is the page's own track
//! state, not the operating system's device state.
// The parsing and the tracker source are tested on every host; only Windows
// runs them.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use zephium_core::ports::engine::{CaptureDeviceState, MediaCaptureState};

/// The page-world tracker, installed as a protected built-in script.
pub(super) const CAPTURE_TRACKER_JS: &str = include_str!("capture_tracker.js");

/// Stops every live camera and microphone track the tracker holds. The
/// answer is ignored; the watch reports what actually ended.
pub(super) const CAPTURE_STOP_JS: &str = "(function(){try{var w=window.__zephium_capture_v1__;return typeof w==='function'&&typeof w.stop==='function'?String(w.stop()):''}catch(_){return ''}})()";

/// A failed or empty answer for the current document is asked again this
/// many times, a second apart, before the watch gives up on the document.
const RETRY_LIMIT: u8 = 2;

fn device_code(state: CaptureDeviceState) -> char {
    match state {
        CaptureDeviceState::None => '0',
        CaptureDeviceState::Active => '1',
        CaptureDeviceState::Muted => '2',
    }
}

fn device_state(code: u8) -> Option<CaptureDeviceState> {
    match code {
        b'0' => Some(CaptureDeviceState::None),
        b'1' => Some(CaptureDeviceState::Active),
        b'2' => Some(CaptureDeviceState::Muted),
        _ => None,
    }
}

/// The tracker's two-character state: camera, then microphone.
pub(super) fn encode(state: MediaCaptureState) -> String {
    [device_code(state.camera), device_code(state.microphone)]
        .iter()
        .collect()
}

/// Reads one answer of the page's tracker. Page script runs in that world,
/// so anything but exactly two state digits is refused.
pub(super) fn parse_answer(answer: &str) -> Option<MediaCaptureState> {
    let &[camera, microphone] = answer.as_bytes() else {
        return None;
    };
    Some(MediaCaptureState {
        camera: device_state(camera)?,
        microphone: device_state(microphone)?,
    })
}

/// Waits in the page for the state to differ from `last` (at once when
/// `last` is None). Answers an empty string where the document has no
/// tracker.
pub(super) fn watch_expression(last: Option<MediaCaptureState>) -> String {
    let last = last.map_or_else(|| "null".to_owned(), |state| format!("'{}'", encode(state)));
    format!(
        "(function(){{try{{var w=window.__zephium_capture_v1__;return typeof w==='function'?w({last}):''}}catch(_){{return ''}}}})()"
    )
}

/// One view's watch: which generation is current, the document it reads,
/// what it last reported and how often it was retried.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CaptureWatch {
    generation: u64,
    running: Option<crate::navigation_epoch::NavigationEpoch>,
    retries: u8,
}

/// Held by each physical view; dropped with it, which cancels a pending
/// retry.
#[derive(Default)]
pub(super) struct ViewCaptureWatch {
    watch: std::cell::Cell<CaptureWatch>,
    #[cfg(target_os = "windows")]
    retry: std::cell::RefCell<Option<crate::platform::imp::ContentPolicyTimeout>>,
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use crate::host::EngineHost;
    use crate::navigation_epoch::NavigationEpoch;
    use std::time::Duration;
    use zephium_core::ids::ItemId;
    use zephium_core::ports::engine::{EngineEvent, NavigationPresentationId};

    const RETRY_DELAY: Duration = Duration::from_secs(1);

    thread_local! {
        static NEXT_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    }

    fn web(url: &str) -> bool {
        url.starts_with("https://") || url.starts_with("http://")
    }

    impl EngineHost {
        /// Starts watching the committed document of `id`, unless its watch
        /// already runs. Called for every navigation observation of the
        /// committed document, so a watch that gave up starts again on the
        /// next one.
        pub(crate) fn watch_capture(&self, id: ItemId) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let Some((epoch, url)) = view.navigation.committed_snapshot() else {
                return;
            };
            if !web(&url) {
                return;
            }
            let current = view.capture_watch.watch.get();
            if current.running == Some(epoch) {
                return;
            }
            // Unique across views, so an answer for a closed view can never
            // match the replacement that reuses its item id.
            let generation = NEXT_GENERATION.with(|next| {
                let generation = next.get().max(1);
                next.set(generation.wrapping_add(1));
                generation
            });
            view.capture_watch.watch.set(CaptureWatch {
                generation,
                running: Some(epoch),
                retries: 0,
            });
            view.capture_watch.retry.borrow_mut().take();
            self.capture_watch_run(id, generation, epoch, None);
        }

        fn capture_watch_run(
            &self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            last: Option<MediaCaptureState>,
        ) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let started = crate::platform::cosmetic_pull::evaluate(
                &view.view,
                &watch_expression(last),
                move |answer| {
                    let _ = crate::host::try_with(move |host| {
                        host.capture_watch_answer(id, generation, epoch, last, answer);
                    });
                },
            );
            if !started {
                self.capture_watch_retry(id, generation, epoch, last);
            }
        }

        fn capture_watch_current(
            &self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
        ) -> bool {
            self.views.get(&id).is_some_and(|view| {
                let watch = view.capture_watch.watch.get();
                watch.generation == generation && watch.running == Some(epoch)
            })
        }

        fn capture_watch_answer(
            &self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            last: Option<MediaCaptureState>,
            answer: Option<String>,
        ) {
            if !self.capture_watch_current(id, generation, epoch) {
                return;
            }
            let Some(view) = self.views.get(&id) else {
                return;
            };
            if view.navigation.resident_media_epoch() != Some(epoch) {
                // The answer came from the document being left; the committed
                // one is asked afresh.
                let mut watch = view.capture_watch.watch.get();
                watch.running = None;
                view.capture_watch.watch.set(watch);
                self.watch_capture(id);
                return;
            }
            let Some(state) = answer.as_deref().and_then(parse_answer) else {
                self.capture_watch_retry(id, generation, epoch, last);
                return;
            };
            let mut watch = view.capture_watch.watch.get();
            watch.retries = 0;
            view.capture_watch.watch.set(watch);
            if last.is_none() {
                // Fork (T-787): the document's scripts are in place; it gets
                // its site's device choice now.
                self.deliver_media_devices(id);
            }
            if last != Some(state) {
                view.event_permit.emit(
                    &self.sink,
                    EngineEvent::MediaCaptureChanged {
                        id,
                        navigation: epoch.presentation_id(),
                        state,
                    },
                );
            }
            self.capture_watch_run(id, generation, epoch, Some(state));
        }

        fn capture_watch_retry(
            &self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            last: Option<MediaCaptureState>,
        ) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let mut watch = view.capture_watch.watch.get();
            if watch.retries >= RETRY_LIMIT {
                watch.running = None;
                view.capture_watch.watch.set(watch);
                self.capture_watch_gave_up(id, epoch.presentation_id(), last);
                return;
            }
            watch.retries += 1;
            view.capture_watch.watch.set(watch);
            let timer = crate::platform::imp::schedule_browser_timeout(RETRY_DELAY, move || {
                let _ = crate::host::try_with(move |host| {
                    if !host.capture_watch_current(id, generation, epoch) {
                        return;
                    }
                    if let Some(view) = host.views.get(&id) {
                        drop(view.capture_watch.retry.borrow_mut().take());
                    }
                    host.capture_watch_run(id, generation, epoch, last);
                });
            });
            match timer {
                Some(timer) => {
                    *view.capture_watch.retry.borrow_mut() = Some(timer);
                }
                None => {
                    let mut watch = view.capture_watch.watch.get();
                    watch.running = None;
                    view.capture_watch.watch.set(watch);
                    self.capture_watch_gave_up(id, epoch.presentation_id(), last);
                }
            }
        }

        /// A watch that can no longer read its document never leaves the
        /// indicator showing capture it can no longer see end.
        fn capture_watch_gave_up(
            &self,
            id: ItemId,
            navigation: NavigationPresentationId,
            last: Option<MediaCaptureState>,
        ) {
            if !last.is_some_and(MediaCaptureState::is_capturing) {
                return;
            }
            if let Some(view) = self.views.get(&id) {
                view.event_permit.emit(
                    &self.sink,
                    EngineEvent::MediaCaptureChanged {
                        id,
                        navigation,
                        state: MediaCaptureState::default(),
                    },
                );
            }
        }

        /// Stops capture in the exact document the indicator shows. The
        /// indicator changes only when the watch reports the tracks ended.
        pub(crate) fn stop_media_capture(
            &mut self,
            item: ItemId,
            navigation: NavigationPresentationId,
        ) {
            let Some(view) = self.views.get(&item) else {
                return;
            };
            if view
                .navigation
                .resident_media_epoch()
                .is_none_or(|epoch| epoch.presentation_id() != navigation)
            {
                return;
            }
            let _ = crate::platform::cosmetic_pull::evaluate(&view.view, CAPTURE_STOP_JS, |_| {});
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(camera: CaptureDeviceState, microphone: CaptureDeviceState) -> MediaCaptureState {
        MediaCaptureState { camera, microphone }
    }

    #[test]
    fn every_state_round_trips_through_its_two_digits() {
        use CaptureDeviceState::{Active, Muted, None};
        for camera in [None, Active, Muted] {
            for microphone in [None, Active, Muted] {
                let value = state(camera, microphone);
                let text = encode(value);
                assert_eq!(text.len(), 2);
                assert_eq!(parse_answer(&text), Some(value), "{text}");
            }
        }
        assert_eq!(parse_answer("10"), Some(state(Active, None)));
        assert_eq!(parse_answer("02"), Some(state(None, Muted)));
    }

    #[test]
    fn anything_but_two_state_digits_is_refused() {
        for hostile in [
            "",
            "0",
            "000",
            "13",
            "30",
            "a1",
            " 01",
            "01 ",
            "0\u{0}",
            "\u{661}\u{662}",
            "１１",
            "null",
            "\"01\"",
            "11\n",
        ] {
            assert_eq!(parse_answer(hostile), None, "{hostile:?}");
        }
        assert_eq!(parse_answer(&"1".repeat(4096)), None);
    }

    #[test]
    fn the_watch_resumes_only_from_a_state_the_host_encoded() {
        let first = watch_expression(None);
        assert!(first.contains("w(null)"));
        assert!(first.contains("window.__zephium_capture_v1__"));
        let resumed = watch_expression(Some(state(
            CaptureDeviceState::Active,
            CaptureDeviceState::Muted,
        )));
        assert!(resumed.contains("w('12')"));
        // No page-derived text ever reaches the expression.
        assert!(!resumed.contains("location"));
    }

    #[test]
    fn the_tracker_is_bounded_and_counts_only_camera_and_microphone() {
        for bound in [
            "MAX_TRACKS = 64",
            "MAX_WAITERS = 4",
            "GATHER_MS = 250",
            "'getUserMedia'",
            "'webkitGetUserMedia'",
            "'enabled'",
        ] {
            assert!(CAPTURE_TRACKER_JS.contains(bound), "{bound}");
        }
        // Screen sharing is not a camera, and the tracker never polls.
        for absent in ["getDisplayMedia", "setInterval", "requestAnimationFrame"] {
            assert!(!CAPTURE_TRACKER_JS.contains(absent), "{absent}");
        }
        assert!(CAPTURE_STOP_JS.contains("w.stop()"));
    }

    #[test]
    fn the_page_tracker_reports_live_tracks_mute_and_stop() {
        let output = std::process::Command::new("node")
            .arg("-e")
            .arg(
                r#"
const assert = require('node:assert/strict');
const vm = require('node:vm');
const source = process.argv[1];
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
function fixture() {
  class Track extends EventTarget {
    constructor(kind) { super(); this._kind = kind; this._state = 'live'; this._enabled = true; this._muted = false; }
    get kind() { return this._kind; }
    get readyState() { return this._state; }
    get muted() { return this._muted; }
    get enabled() { return this._enabled; }
    set enabled(value) { this._enabled = !!value; }
    stop() { this._state = 'ended'; }
    clone() { return new Track(this._kind); }
  }
  class Stream {
    constructor(tracks) { this._tracks = tracks; }
    getTracks() { return this._tracks.slice(); }
    clone() { return new Stream(this._tracks.map(track => track.clone())); }
  }
  class MediaDevices {
    getUserMedia(constraints) {
      const tracks = [];
      if (constraints && constraints.video) tracks.push(new Track('video'));
      if (constraints && constraints.audio) tracks.push(new Track('audio'));
      return Promise.resolve(new Stream(tracks));
    }
    getDisplayMedia() { return Promise.resolve(new Stream([new Track('video')])); }
  }
  const context = vm.createContext({MediaDevices, MediaStreamTrack: Track, MediaStream: Stream,
    EventTarget, WeakSet, setTimeout, clearTimeout});
  vm.runInContext(source, context);
  return {context, devices: new MediaDevices()};
}
let finished = false;
process.on('exit', () => { if (!finished) process.exitCode = 1; });
(async () => {
  const {context, devices} = fixture();
  const watch = context.__zephium_capture_v1__;
  assert.equal(typeof watch, 'function');
  assert.ok(Object.isFrozen(watch));
  assert.equal(vm.runInContext(
    "globalThis.__zephium_capture_v1__ = null; typeof globalThis.__zephium_capture_v1__", context),
    'function');
  assert.equal(await watch(null), '00');

  // A screen share is not a camera.
  await devices.getDisplayMedia();
  let settled = false;
  const pending = watch('00').then(value => { settled = true; return value; });
  await wait(300);
  assert.equal(settled, false);

  const stream = await devices.getUserMedia({video: true, audio: true});
  assert.equal(await pending, '11');
  const [camera, microphone] = stream.getTracks();

  microphone.enabled = false;
  assert.equal(await watch('11'), '12');
  camera._muted = true;
  camera.dispatchEvent(new Event('mute'));
  assert.equal(await watch('12'), '22');
  camera._muted = false;
  camera.dispatchEvent(new Event('unmute'));
  assert.equal(await watch('22'), '12');

  // A copy holds the device too; stopping the original leaves the copy.
  const copy = camera.clone();
  camera.stop();
  copy.stop();
  assert.equal(await watch('12'), '02');

  // The host's stop ends every live track it knows.
  const again = await devices.getUserMedia({audio: true});
  assert.equal(await watch('02'), '01');
  assert.equal(watch.stop(), 2);
  assert.equal(await watch('01'), '00');
  assert.equal(again.getTracks()[0].readyState, 'ended');

  // Waiters are bounded: the oldest is answered with the unchanged state.
  const waiting = [];
  for (let i = 0; i < 5; i++) waiting.push(watch('00'));
  assert.equal(await waiting[0], '00');

  // A later page replacement of the prototype cannot hide a call made
  // through the method the page took before.
  const hooked = context.MediaDevices.prototype.getUserMedia;
  context.MediaDevices.prototype.getUserMedia = function () { return Promise.reject(new Error('page')); };
  await Reflect.apply(hooked, devices, [{video: true}]);
  assert.equal(await watch('00'), '10');

  // No capture API: always nothing, never an error.
  const bare = vm.createContext({setTimeout, clearTimeout});
  vm.runInContext(source, bare);
  assert.equal(await bare.__zephium_capture_v1__(null), '00');
  vm.runInContext(source, bare);
  finished = true;
})().catch(error => { console.error(error); process.exitCode = 1; });
"#,
            )
            .arg(CAPTURE_TRACKER_JS)
            .output()
            .expect("Node runs the capture tracker regression");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
