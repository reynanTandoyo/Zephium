// Fork (T-787): which camera and microphone a site gets on Windows. WebView2
// lets a site take any capture device and offers no way to choose one, so
// this document-start page-world script picks the device in getUserMedia:
//
// - The person's choice for the site (delivered by the host through
//   `__zephium_devices_v1__.prefer`, a label per kind) wins, even over a
//   device the site named exactly. A choice that is not plugged in falls
//   back to the automatic choice.
// - Without a choice, a camera request that names no exact device gets the
//   built-in camera first: labels naming a virtual, phone or streaming camera
//   rank lowest, labels naming a built-in camera highest, then cameras with
//   a USB id, then the rest; ties keep the system order. The microphone stays
//   the system default. A site's exact device and legacy constraints are
//   left alone.
// - Before the site may use a device, devices have no labels. The site's own
//   request then runs, and right after the grant the track is moved to the
//   chosen (or built-in) device with the same constraints; any failure keeps
//   what the site got.
// - enumerateDevices lists the chosen, else built-in, camera first, so a site
//   that takes the first camera gets it too.
//
// The top document waits at most 1.5 s for the host's delivery; child frames
// use the automatic choice only. `list()` answers the host's chooser with
// the labels, bounded. Intrinsics are captured before page script runs; the
// page can only influence what it asks for itself. The first `prefer` call
// claims the document with a token; later calls must repeat it.
(function () {
  'use strict';
  var root = globalThis;
  var key = '__zephium_devices_v1__';
  if (Object.prototype.hasOwnProperty.call(root, key)) return;
  var apply = Reflect.apply;
  var defineProperty = Object.defineProperty;
  var describe = Object.getOwnPropertyDescriptor;
  var freeze = Object.freeze;
  var setPrototype = Object.setPrototypeOf;
  var keys = Object.keys;
  var hasOwn = Object.prototype.hasOwnProperty;
  var isArray = Array.isArray;
  var stringify = JSON.stringify;
  var toLower = String.prototype.toLowerCase;
  var slice = String.prototype.slice;
  var exec = RegExp.prototype.exec;
  var PromiseCtor = Promise;
  var promiseThen = Promise.prototype.then;
  var setTimer = root.setTimeout;
  var Devices = root.MediaDevices;
  var Info = root.MediaDeviceInfo;
  var Track = root.MediaStreamTrack;
  var Stream = root.MediaStream;

  var MAX_DEVICES = 64;
  var MAX_LISTED = 16;
  var MAX_LABEL = 128;
  var WAIT_MS = 1500;
  var VIRTUAL = /virtual|phone link|\bobs\b|snap camera|droidcam|iriun|epoccam|\bndi\b|xsplit|manycam|\bcamo\b|mmhmm|broadcast|splitcam|e2esoft|continuity|youcam|vcam/;
  var BUILT_IN = /integrated|built-?in|internal|true ?vision|facetime|\bfront\b|user[- ]facing/;
  var USB_ID = /\([0-9a-f]{4}:[0-9a-f]{4}\)/;

  function bare(value) {
    setPrototype(value, null);
    return value;
  }
  function getter(proto, name) {
    try {
      var descriptor = describe(proto, name);
      return descriptor && typeof descriptor.get === 'function' ? descriptor.get : null;
    } catch (_) {
      return null;
    }
  }

  var isTop = false;
  try { isTop = root.top === root; } catch (_) {}
  var pref = {__proto__: null, camera: null, microphone: null};
  var token = null;
  var delivered = !isTop;
  var announce = null;
  var ready = new PromiseCtor(function (resolve) { announce = resolve; });

  var supported = typeof Devices === 'function' && typeof Info === 'function' &&
      typeof Track === 'function' && typeof Stream === 'function';
  var getUserMedia = supported ? Devices.prototype.getUserMedia : null;
  var enumerate = supported ? Devices.prototype.enumerateDevices : null;
  var infoKind = supported ? getter(Info.prototype, 'kind') : null;
  var infoLabel = supported ? getter(Info.prototype, 'label') : null;
  var infoId = supported ? getter(Info.prototype, 'deviceId') : null;
  var trackKind = supported ? getter(Track.prototype, 'kind') : null;
  var trackLabel = supported ? getter(Track.prototype, 'label') : null;
  var trackStop = supported ? Track.prototype.stop : null;
  var getTracks = supported ? Stream.prototype.getTracks : null;
  var addTrack = supported ? Stream.prototype.addTrack : null;
  var removeTrack = supported ? Stream.prototype.removeTrack : null;
  supported = supported && typeof getUserMedia === 'function' && typeof enumerate === 'function' &&
      !!infoKind && !!infoLabel && !!infoId && !!trackKind && !!trackLabel &&
      typeof trackStop === 'function' && typeof getTracks === 'function' &&
      typeof addTrack === 'function' && typeof removeTrack === 'function';
  var mediaDevices = null;
  try { mediaDevices = supported ? root.navigator.mediaDevices : null; } catch (_) {}

  function matches(pattern, text) {
    return apply(exec, pattern, [text]) !== null;
  }
  // 0 virtual or phone, 1 unknown, 2 a USB camera, 3 the built-in one.
  function cameraRank(label) {
    var text = apply(toLower, '' + label, []);
    if (matches(VIRTUAL, text)) return 0;
    if (matches(BUILT_IN, text)) return 3;
    if (matches(USB_ID, text)) return 2;
    return 1;
  }
  // The system's own aliases of a microphone are not devices to choose.
  function real(entry) {
    return entry.id !== '' && entry.id !== 'default' && entry.id !== 'communications';
  }
  async function devices(self) {
    var all = await apply(enumerate, self, []);
    var out = bare([]);
    for (var i = 0; i < all.length && i < MAX_DEVICES; i++) {
      var info = all[i];
      out[out.length] = {
        __proto__: null,
        info: info,
        kind: '' + apply(infoKind, info, []),
        label: '' + apply(infoLabel, info, []),
        id: '' + apply(infoId, info, [])
      };
    }
    return out;
  }
  function labelled(list) {
    for (var i = 0; i < list.length; i++) if (list[i].label !== '') return true;
    return false;
  }
  function find(list, kind, label) {
    for (var i = 0; i < list.length; i++) {
      var entry = list[i];
      if (entry.kind === kind && real(entry) && entry.label === label) return entry;
    }
    return null;
  }
  function bestCamera(list) {
    var best = null;
    var rank = -1;
    for (var i = 0; i < list.length; i++) {
      var entry = list[i];
      if (entry.kind !== 'videoinput' || !real(entry) || entry.label === '') continue;
      var next = cameraRank(entry.label);
      if (next > rank) {
        best = entry;
        rank = next;
      }
    }
    return best;
  }
  function inputKind(kind) {
    return kind === 'video' ? 'videoinput' : 'audioinput';
  }

  // 'skip' asks nothing of the kind; 'legacy' uses constraints this script
  // leaves alone; 'exact' names a device; 'none' and 'ideal' leave room.
  function mode(value) {
    if (value === undefined || value === null || value === false) return 'skip';
    if (value === true) return 'none';
    if (typeof value !== 'object') return 'skip';
    if (apply(hasOwn, value, ['mandatory']) || apply(hasOwn, value, ['optional']) ||
        value.advanced !== undefined) return 'legacy';
    var id = value.deviceId;
    if (id === undefined) return 'none';
    if (id !== null && typeof id === 'object' && !isArray(id) && id.exact !== undefined) {
      return 'exact';
    }
    return 'ideal';
  }
  function siteIdeal(value) {
    var id = value && typeof value === 'object' ? value.deviceId : undefined;
    if (typeof id === 'string') return id;
    if (id && typeof id === 'object' && !isArray(id) && typeof id.ideal === 'string') return id.ideal;
    return null;
  }
  function withDevice(value, id) {
    var copy = {};
    if (value && typeof value === 'object') {
      var names = keys(value);
      for (var i = 0; i < names.length; i++) copy[names[i]] = value[names[i]];
    }
    copy.deviceId = {exact: id};
    return copy;
  }

  // What to do for one kind: {id} now, {after: label|null} once granted
  // (null is the automatic camera), or null to leave the request alone.
  function decide(kind, value, list) {
    var how = mode(value);
    if (how === 'skip' || how === 'legacy') return null;
    var stored = kind === 'video' ? pref.camera : pref.microphone;
    var named = list !== null && labelled(list);
    if (stored !== null) {
      if (!named) return {__proto__: null, after: stored};
      var chosen = find(list, inputKind(kind), stored);
      if (chosen) return {__proto__: null, id: chosen.id};
    }
    if (kind !== 'video' || how === 'exact') return null;
    if (!named) return {__proto__: null, after: null};
    var best = bestCamera(list);
    if (!best) return null;
    if (how === 'ideal') {
      var wanted = siteIdeal(value);
      for (var i = 0; i < list.length; i++) {
        var entry = list[i];
        // The site's own preference stands unless it is a virtual camera.
        if (entry.kind === 'videoinput' && entry.id === wanted && cameraRank(entry.label) > 0) {
          return null;
        }
      }
    }
    return {__proto__: null, id: best.id};
  }

  function waitForHost() {
    if (delivered) return null;
    return new PromiseCtor(function (resolve) {
      // A host that never answers delays only the first request.
      apply(setTimer, root, [function () {
        delivered = true;
        resolve();
      }, WAIT_MS]);
      apply(promiseThen, ready, [resolve, resolve]);
    });
  }

  function firstTrack(stream, kind) {
    var tracks = apply(getTracks, stream, []);
    for (var i = 0; i < tracks.length; i++) {
      if (apply(trackKind, tracks[i], []) === kind) return tracks[i];
    }
    return null;
  }

  // Moves the stream's `kind` track to the chosen device once labels exist.
  async function follow(self, stream, kind, target, value) {
    try {
      var track = firstTrack(stream, kind);
      if (!track) return;
      var current = '' + apply(trackLabel, track, []);
      var list = await devices(self);
      var entry = target !== null ? find(list, inputKind(kind), target) : bestCamera(list);
      if (!entry && target !== null && kind === 'video') entry = bestCamera(list);
      if (!entry || entry.label === current) return;
      if ((target === null || !find(list, inputKind(kind), target)) &&
          cameraRank(current) >= cameraRank(entry.label)) return;
      var request = {};
      request[kind] = withDevice(value === true ? null : value, entry.id);
      var extra = await apply(getUserMedia, self, [request]);
      var replacement = firstTrack(extra, kind);
      if (!replacement) return;
      apply(removeTrack, stream, [track]);
      apply(addTrack, stream, [replacement]);
      apply(trackStop, track, []);
    } catch (_) {}
  }

  async function choose(target, self, args) {
    var constraints = args[0];
    if (!constraints || typeof constraints !== 'object') return apply(target, self, args);
    var plan = null;
    var request = null;
    try {
      var waiting = waitForHost();
      if (waiting) await waiting;
      var video = constraints.video;
      var audio = constraints.audio;
      var list = null;
      if (mode(video) !== 'skip' || mode(audio) !== 'skip') {
        try { list = await devices(self); } catch (_) { list = null; }
      }
      plan = {__proto__: null, video: decide('video', video, list), audio: decide('audio', audio, list)};
      if ((plan.video && plan.video.id !== undefined) || (plan.audio && plan.audio.id !== undefined)) {
        request = {};
        var names = keys(constraints);
        for (var i = 0; i < names.length; i++) request[names[i]] = constraints[names[i]];
        if (plan.video && plan.video.id !== undefined) request.video = withDevice(video, plan.video.id);
        if (plan.audio && plan.audio.id !== undefined) request.audio = withDevice(audio, plan.audio.id);
      }
    } catch (_) {
      plan = null;
      request = null;
    }
    var stream;
    if (request !== null) {
      try {
        stream = await apply(target, self, [request]);
      } catch (_) {
        // A chosen device that cannot start leaves the site's own request.
        stream = await apply(target, self, args);
        return stream;
      }
    } else {
      stream = await apply(target, self, args);
    }
    if (plan !== null) {
      if (plan.video && plan.video.after !== undefined) {
        await follow(self, stream, 'video', plan.video.after, constraints.video);
      }
      if (plan.audio && plan.audio.after !== undefined) {
        await follow(self, stream, 'audio', plan.audio.after, constraints.audio);
      }
    }
    return stream;
  }

  // Chosen first, then by rank; other kinds keep their places.
  function ordered(all, list) {
    var result = [];
    for (var i = 0; i < all.length; i++) result[i] = all[i];
    if (!labelled(list)) return result;
    function weight(entry) {
      if (entry.kind === 'videoinput') {
        return (pref.camera !== null && entry.label === pref.camera ? 4 : 0) + cameraRank(entry.label);
      }
      return pref.microphone !== null && entry.label === pref.microphone ? 4 : 0;
    }
    var kinds = ['videoinput', 'audioinput'];
    for (var k = 0; k < kinds.length; k++) {
      var slots = bare([]);
      var entries = bare([]);
      for (var j = 0; j < list.length; j++) {
        if (list[j].kind === kinds[k] && real(list[j])) {
          slots[slots.length] = j;
          entries[entries.length] = list[j];
        }
      }
      // Stable insertion sort of at most 64.
      for (var a = 1; a < entries.length; a++) {
        var moving = entries[a];
        var b = a - 1;
        while (b >= 0 && weight(entries[b]) < weight(moving)) {
          entries[b + 1] = entries[b];
          b--;
        }
        entries[b + 1] = moving;
      }
      for (var s = 0; s < slots.length; s++) result[slots[s]] = entries[s].info;
    }
    return result;
  }

  function disguise(original, call) {
    return new Proxy(original, {
      __proto__: null,
      apply: function (target, self, args) { return call(target, self, args); }
    });
  }
  function replaceMethod(proto, name, call) {
    try {
      var descriptor = describe(proto, name);
      if (!descriptor || typeof descriptor.value !== 'function') return;
      defineProperty(proto, name, {
        __proto__: null,
        value: disguise(descriptor.value, call),
        writable: descriptor.writable,
        enumerable: descriptor.enumerable,
        configurable: descriptor.configurable
      });
    } catch (_) {}
  }

  if (supported) {
    replaceMethod(Devices.prototype, 'getUserMedia', choose);
    replaceMethod(Devices.prototype, 'enumerateDevices', async function (target, self, args) {
      var all = await apply(target, self, args);
      try {
        var list = bare([]);
        for (var i = 0; i < all.length && i < MAX_DEVICES; i++) {
          var info = all[i];
          list[list.length] = {
            __proto__: null,
            info: info,
            kind: '' + apply(infoKind, info, []),
            label: '' + apply(infoLabel, info, []),
            id: '' + apply(infoId, info, [])
          };
        }
        return all.length > MAX_DEVICES ? all : ordered(all, list);
      } catch (_) {
        return all;
      }
    });
  }

  function clean(value) {
    return typeof value === 'string' && value.length > 0 && value.length <= MAX_LABEL ? value : null;
  }
  function prefer(given, camera, microphone) {
    if (typeof given !== 'string' || given.length < 16 || given.length > 64) return 'refused';
    if (token !== null && given !== token) return 'refused';
    token = given;
    pref.camera = clean(camera);
    pref.microphone = clean(microphone);
    delivered = true;
    announce();
    return 'ok';
  }
  async function list() {
    if (!supported || !mediaDevices) return stringify({__proto__: null, l: 0, c: bare([]), m: bare([]), d: -1});
    var all = await devices(mediaDevices);
    var named = labelled(all);
    var cameras = bare([]);
    var microphones = bare([]);
    var automatic = -1;
    var best = named ? bestCamera(all) : null;
    for (var i = 0; i < all.length; i++) {
      var entry = all[i];
      if (!named || !real(entry) || entry.label === '') continue;
      var label = apply(slice, entry.label, [0, MAX_LABEL]);
      if (entry.kind === 'videoinput' && cameras.length < MAX_LISTED) {
        if (entry === best) automatic = cameras.length;
        cameras[cameras.length] = label;
      } else if (entry.kind === 'audioinput' && microphones.length < MAX_LISTED) {
        microphones[microphones.length] = label;
      }
    }
    return stringify({__proto__: null, l: named ? 1 : 0, c: cameras, m: microphones, d: automatic});
  }

  try {
    defineProperty(root, key, {
      __proto__: null,
      value: freeze({__proto__: null, prefer: prefer, list: list})
    });
  } catch (_) {}
})();
