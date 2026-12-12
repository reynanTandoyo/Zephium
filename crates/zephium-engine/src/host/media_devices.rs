//! Fork (T-787): which camera and microphone a site gets on Windows.
//!
//! The WebView2 permission request carries no device and the runtime has no
//! API to choose a capture device, so `media_devices.js`, a protected
//! document-start page-world script, applies the choice inside
//! getUserMedia (see its header for the rules). The host delivers the
//! person's choice for the committed document's site once that document
//! answers the capture watch, and again whenever the choice changes, bound
//! to the document by a token the first delivery claims. The site settings
//! chooser asks the same script which devices the site can use.

// The expressions and the script source are tested on every host; only
// Windows runs them.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use zephium_core::media_devices::SiteMediaDevices;
use zephium_core::permissions::PageOrigin;

/// The page-world device chooser, installed as a protected built-in script.
pub(super) const MEDIA_DEVICES_JS: &str = include_str!("media_devices.js");

fn literal(value: Option<&str>) -> String {
    value
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_else(|| "null".to_owned())
}

/// Hands the site's choice to the committed document, when it is still of
/// `origin`. Answers "ok", "refused" (another token claimed the document)
/// or an empty string.
pub(super) fn prefer_expression(
    origin: &PageOrigin,
    token: &str,
    devices: &SiteMediaDevices,
) -> String {
    format!(
        "(function(){{try{{var d=window.__zephium_devices_v1__;return location.origin==={origin}&&d&&typeof d.prefer==='function'?d.prefer({token},{camera},{microphone}):''}}catch(_){{return ''}}}})()",
        origin = literal(Some(origin.as_str())),
        token = literal(Some(token)),
        camera = literal(devices.camera.as_ref().map(|label| label.as_str())),
        microphone = literal(devices.microphone.as_ref().map(|label| label.as_str())),
    )
}

/// Asks the committed document of `origin` for its device list.
pub(super) fn list_expression(origin: &PageOrigin) -> String {
    format!(
        "(function(){{try{{var d=window.__zephium_devices_v1__;return location.origin==={origin}&&d&&typeof d.list==='function'?d.list():''}}catch(_){{return ''}}}})()",
        origin = literal(Some(origin.as_str())),
    )
}

/// 52 characters, 160 random bits.
pub(super) fn new_token() -> String {
    use zephium_core::ids::PagePermissionGrantId as Random;
    format!("{}{}", Random::generate(), Random::generate())
}

/// Held by each physical view: the document a token was handed to.
#[derive(Default)]
pub(super) struct ViewMediaDevices {
    token: std::cell::RefCell<Option<(crate::navigation_epoch::NavigationEpoch, String)>>,
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use crate::host::EngineHost;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use zephium_core::ids::{ItemId, ProfileId};
    use zephium_core::media_devices::{
        parse_device_list, MediaDeviceSites, MediaDevicesDone, MAX_MEDIA_DEVICE_SITES,
    };

    thread_local! {
        static SITES: RefCell<HashMap<ProfileId, HashMap<PageOrigin, SiteMediaDevices>>> =
            RefCell::new(HashMap::new());
    }

    fn committed_origin(url: &str) -> Option<PageOrigin> {
        PageOrigin::from_url(&url::Url::parse(url).ok()?).ok()
    }

    fn choice(profile: ProfileId, origin: &PageOrigin) -> SiteMediaDevices {
        SITES.with(|sites| {
            sites
                .borrow()
                .get(&profile)
                .and_then(|sites| sites.get(origin))
                .cloned()
                .unwrap_or_default()
        })
    }

    impl EngineHost {
        /// Replaces `profile`'s choices and hands the changed ones to the
        /// open documents of those sites.
        pub(crate) fn set_media_device_sites(
            &mut self,
            profile: ProfileId,
            sites: MediaDeviceSites,
        ) {
            let next: HashMap<PageOrigin, SiteMediaDevices> = sites
                .into_iter()
                .filter(|(_, devices)| !devices.is_empty())
                .take(MAX_MEDIA_DEVICE_SITES)
                .collect();
            let previous = SITES.with(|all| {
                let mut all = all.borrow_mut();
                if next.is_empty() {
                    all.remove(&profile).unwrap_or_default()
                } else {
                    all.insert(profile, next.clone()).unwrap_or_default()
                }
            });
            let changed = |origin: &PageOrigin| previous.get(origin) != next.get(origin);
            let views: Vec<ItemId> = self
                .views
                .iter()
                .filter(|(id, view)| {
                    self.partitions
                        .get(id)
                        .is_some_and(|partition| partition.profile() == profile)
                        && view
                            .navigation
                            .committed_snapshot()
                            .and_then(|(_, url)| committed_origin(&url))
                            .is_some_and(|origin| changed(&origin))
                })
                .map(|(id, _)| *id)
                .collect();
            for id in views {
                self.deliver_media_devices(id);
            }
        }

        /// Hands the committed document of `id` its site's choice (none is
        /// the automatic one). The first delivery to a document claims it.
        pub(crate) fn deliver_media_devices(&self, id: ItemId) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let Some(profile) = self
                .partitions
                .get(&id)
                .map(|partition| partition.profile())
            else {
                return;
            };
            let Some((epoch, url)) = view.navigation.committed_snapshot() else {
                return;
            };
            let Some(origin) = committed_origin(&url) else {
                return;
            };
            let token = {
                let mut held = view.media_devices.token.borrow_mut();
                match held.as_ref() {
                    Some((document, token)) if *document == epoch => token.clone(),
                    _ => {
                        let token = new_token();
                        *held = Some((epoch, token.clone()));
                        token
                    }
                }
            };
            let expression = prefer_expression(&origin, &token, &choice(profile, &origin));
            let _ = crate::platform::cosmetic_pull::evaluate(&view.view, &expression, |answer| {
                if answer.as_deref() == Some("refused") {
                    // The page itself claimed the document first; it keeps
                    // the automatic choice. No address is logged.
                    eprintln!("engine: a page refused its device choice");
                }
            });
        }

        /// The devices the committed document of `item` can use, when it is
        /// of `origin`.
        pub(crate) fn media_devices(
            &self,
            item: ItemId,
            origin: PageOrigin,
            done: MediaDevicesDone,
        ) {
            let Some(view) = self.views.get(&item) else {
                done(None);
                return;
            };
            let current = view
                .navigation
                .committed_snapshot()
                .and_then(|(_, url)| committed_origin(&url));
            if current.as_ref() != Some(&origin) {
                done(None);
                return;
            }
            let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
            let answer = done.clone();
            let started = crate::platform::cosmetic_pull::evaluate(
                &view.view,
                &list_expression(&origin),
                move |text| {
                    if let Some(done) = answer.lock().ok().and_then(|mut slot| slot.take()) {
                        done(text.as_deref().and_then(parse_device_list));
                    }
                },
            );
            if !started {
                if let Some(done) = done.lock().ok().and_then(|mut slot| slot.take()) {
                    done(None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::media_devices::DeviceLabel;

    fn origin() -> PageOrigin {
        PageOrigin::parse_exact("https://teams.microsoft.com").unwrap()
    }

    #[test]
    fn a_delivery_names_its_site_and_quotes_every_label() {
        let devices = SiteMediaDevices {
            camera: DeviceLabel::parse("Cam \"x\"');alert(1);//"),
            microphone: None,
        };
        let token = new_token();
        assert_eq!(token.len(), 52);
        assert!(token.chars().all(|c| c.is_ascii_alphanumeric()));
        let expression = prefer_expression(&origin(), &token, &devices);
        assert!(expression.contains("location.origin===\"https://teams.microsoft.com\""));
        assert!(expression.contains(&format!("d.prefer(\"{token}\",")));
        assert!(expression.contains(r#""Cam \"x\"');alert(1);//",null)"#));
        let none = prefer_expression(&origin(), &token, &SiteMediaDevices::default());
        assert!(none.contains(",null,null)"));
        assert!(list_expression(&origin()).contains("d.list()"));
        assert_ne!(new_token(), token);
    }

    #[test]
    fn the_chooser_script_is_bounded_and_waits_only_in_the_top_document() {
        for bound in [
            "MAX_DEVICES = 64",
            "MAX_LISTED = 16",
            "MAX_LABEL = 128",
            "WAIT_MS = 1500",
            "'enumerateDevices'",
            "'getUserMedia'",
            "root.top === root",
        ] {
            assert!(MEDIA_DEVICES_JS.contains(bound), "{bound}");
        }
        for absent in ["setInterval", "postMessage", "localStorage"] {
            assert!(!MEDIA_DEVICES_JS.contains(absent), "{absent}");
        }
    }

    #[test]
    fn the_page_chooser_prefers_the_built_in_camera_and_the_persons_choice() {
        let output = std::process::Command::new("node")
            .arg("-e")
            .arg(
                r#"
const assert = require('node:assert/strict');
const vm = require('node:vm');
const source = process.argv[1];
let finished = false;
process.on('exit', () => { if (!finished) process.exitCode = 1; });
function fixture({granted = true, top = true} = {}) {
  const state = {granted, requests: []};
  const catalogue = [
    ['videoinput', 'Windows Virtual Camera Device', 'phone'],
    ['videoinput', 'HP True Vision FHD Camera (04f2:b6bf)', 'laptop'],
    ['videoinput', 'Logitech BRIO (046d:085e)', 'usb'],
    ['audioinput', 'Default - Microphone Array (Realtek(R) Audio)', 'default'],
    ['audioinput', 'Microphone Array (Realtek(R) Audio)', 'array'],
    ['audioinput', 'Headset Microphone (Jabra)', 'headset'],
  ];
  class Info {
    constructor(kind, label, id) { this._kind = kind; this._label = label; this._id = id; }
    get kind() { return this._kind; }
    get label() { return state.granted ? this._label : ''; }
    get deviceId() { return state.granted ? this._id : ''; }
  }
  class Track {
    constructor(kind, id) { this._kind = kind; this._id = id; this._state = 'live'; }
    get kind() { return this._kind; }
    get label() { return catalogue.find(entry => entry[2] === this._id)[1]; }
    stop() { this._state = 'ended'; }
  }
  class Stream {
    constructor(tracks) { this._tracks = tracks; }
    getTracks() { return this._tracks.slice(); }
    addTrack(track) { this._tracks.push(track); }
    removeTrack(track) { this._tracks = this._tracks.filter(other => other !== track); }
  }
  const infos = catalogue.map(entry => new Info(...entry));
  const pick = (value, kind) => {
    const id = value && value.deviceId;
    if (typeof id === 'string') return id;
    if (id && (id.exact || id.ideal)) return id.exact || id.ideal;
    // The system default is the first device of the kind, the phone camera.
    return kind === 'video' ? 'phone' : 'array';
  };
  class MediaDevices {
    getUserMedia(constraints) {
      state.requests.push(JSON.parse(JSON.stringify(constraints)));
      const tracks = [];
      if (constraints.video) tracks.push(new Track('video', pick(constraints.video, 'video')));
      if (constraints.audio) tracks.push(new Track('audio', pick(constraints.audio, 'audio')));
      state.granted = true;
      return Promise.resolve(new Stream(tracks));
    }
    enumerateDevices() { return Promise.resolve(infos.slice()); }
  }
  const devices = new MediaDevices();
  const context = vm.createContext({MediaDevices, MediaDeviceInfo: Info, MediaStreamTrack: Track,
    MediaStream: Stream, setTimeout, navigator: {mediaDevices: devices}});
  vm.runInContext('globalThis.top = ' + (top ? 'globalThis' : '{}'), context);
  vm.runInContext(source, context);
  return {context, devices, state, api: context.__zephium_devices_v1__};
}
const label = stream => stream.getTracks().map(track => track._id).join(',');
(async () => {
  // Without a choice: the built-in camera, the system microphone.
  let f = fixture();
  assert.equal(f.api.prefer('t'.repeat(20), null, null), 'ok');
  let stream = await f.devices.getUserMedia({video: true, audio: true});
  assert.equal(label(stream), 'laptop,array');
  assert.equal(JSON.stringify(f.state.requests[0].video), '{"deviceId":{"exact":"laptop"}}');
  // A site's exact device stands; a virtual ideal does not.
  stream = await f.devices.getUserMedia({video: {deviceId: {exact: 'usb'}}});
  assert.equal(label(stream), 'usb');
  stream = await f.devices.getUserMedia({video: {deviceId: 'phone', width: 640}});
  assert.equal(label(stream), 'laptop');
  assert.equal(f.state.requests.at(-1).video.width, 640);
  stream = await f.devices.getUserMedia({video: {deviceId: 'usb'}});
  assert.equal(label(stream), 'usb');
  // Legacy constraints are never mixed with standard ones.
  stream = await f.devices.getUserMedia({video: {mandatory: {sourceId: 'phone'}}});
  assert.equal(label(stream), 'phone');
  // Sites that take the first camera get the built-in one.
  const listed = await f.devices.enumerateDevices();
  assert.deepEqual(Array.from(listed).filter(d => d.kind === 'videoinput').map(d => d.deviceId), ['laptop', 'usb', 'phone']);
  assert.deepEqual(Array.from(listed).filter(d => d.kind === 'audioinput').map(d => d.deviceId), ['default', 'array', 'headset']);

  // The person's choice wins, even over a site's exact device, and later
  // deliveries need the token of the first.
  f = fixture();
  const token = 'k'.repeat(52);
  assert.equal(f.api.prefer(token, 'Logitech BRIO (046d:085e)', 'Headset Microphone (Jabra)'), 'ok');
  assert.equal(f.api.prefer('x'.repeat(52), null, null), 'refused');
  assert.equal(f.api.prefer('short', null, null), 'refused');
  stream = await f.devices.getUserMedia({video: {deviceId: {exact: 'phone'}}, audio: true});
  assert.equal(label(stream), 'usb,headset');
  const chooser = JSON.parse(await f.api.list());
  assert.deepEqual(chooser, {l: 1,
    c: ['Windows Virtual Camera Device', 'HP True Vision FHD Camera (04f2:b6bf)', 'Logitech BRIO (046d:085e)'],
    m: ['Microphone Array (Realtek(R) Audio)', 'Headset Microphone (Jabra)'], d: 1});
  // A choice that is not plugged in falls back to the built-in camera.
  assert.equal(f.api.prefer(token, 'Gone Camera', null), 'ok');
  stream = await f.devices.getUserMedia({video: true});
  assert.equal(label(stream), 'laptop');

  // Before the grant there are no labels: the track moves right after it.
  f = fixture({granted: false});
  assert.deepEqual(JSON.parse(await f.api.list()), {l: 0, c: [], m: [], d: -1});
  assert.equal(f.api.prefer('t'.repeat(20), null, 'Headset Microphone (Jabra)'), 'ok');
  stream = await f.devices.getUserMedia({video: {width: 1280}, audio: true});
  assert.equal(label(stream), 'laptop,headset');
  assert.equal(f.state.requests.at(-2).video.width, 1280);
  assert.ok(stream.getTracks().every(track => track._state === 'live'));

  // A child frame does not wait for the host and still prefers the laptop.
  f = fixture({top: false});
  stream = await f.devices.getUserMedia({video: true});
  assert.equal(label(stream), 'laptop');

  // No capture API: nothing is installed but the chooser, which lists none.
  const bare = vm.createContext({setTimeout});
  vm.runInContext(source, bare);
  assert.deepEqual(JSON.parse(await bare.__zephium_devices_v1__.list()), {l: 0, c: [], m: [], d: -1});
  finished = true;
})().catch(error => { console.error(error); process.exitCode = 1; });
"#,
            )
            .arg(MEDIA_DEVICES_JS)
            .output()
            .expect("Node runs the device chooser regression");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
