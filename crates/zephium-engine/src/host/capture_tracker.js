// Fork (T-781): which of this document's camera and microphone tracks are
// live, for the in-use indicator on Windows, where WebView2 reports no
// capture state. Installed at document start in the page world of the top
// document, before any page script, so every getUserMedia call goes through
// it. It keeps strong references only to live tracks the page itself asked
// for (at most 64), forgets them once they end, and exposes one frozen,
// non-configurable function `__zephium_capture_v1__(last)` that the host
// calls through a host-initiated evaluation: it answers a two-character
// string at once when the state differs from `last`, else when it next
// changes (gathered for 250 ms). Each character is 0 (no live track),
// 1 (a live track that is enabled and delivering) or 2 (live tracks, all
// disabled or muted); camera first, then microphone. `.stop()` stops every
// live track it knows. Screen sharing (display capture) is not a camera or
// microphone and is not counted. Every intrinsic it uses is captured before
// the page runs, and its own lists have no prototype, so later page script
// cannot intercept or alter what it records.
(function () {
  'use strict';
  var root = globalThis;
  var key = '__zephium_capture_v1__';
  if (Object.prototype.hasOwnProperty.call(root, key)) return;
  var apply = Reflect.apply;
  var defineProperty = Object.defineProperty;
  var describe = Object.getOwnPropertyDescriptor;
  var freeze = Object.freeze;
  var setPrototype = Object.setPrototypeOf;
  var PromiseCtor = Promise;
  var promiseResolve = Promise.resolve;
  var promiseThen = Promise.prototype.then;
  var setTimer = root.setTimeout;
  var Devices = root.MediaDevices;
  var Track = root.MediaStreamTrack;
  var Stream = root.MediaStream;
  var Target = root.EventTarget;
  var WeakSetCtor = root.WeakSet;

  var MAX_TRACKS = 64;
  var MAX_WAITERS = 4;
  var GATHER_MS = 250;

  function list() {
    var value = [];
    setPrototype(value, null);
    return value;
  }
  var tracks = list();
  var waiters = list();
  var timer = 0;

  function getter(proto, name) {
    try {
      var descriptor = describe(proto, name);
      return descriptor && typeof descriptor.get === 'function' ? descriptor.get : null;
    } catch (_) {
      return null;
    }
  }
  // A hook is the native function behind a proxy: its name, length and
  // source text stay native. The handler has no prototype, so no trap can be
  // added to it later through Object.prototype.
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

  var supported = typeof Devices === 'function' && typeof Track === 'function' &&
      typeof Stream === 'function' && typeof Target === 'function' &&
      typeof WeakSetCtor === 'function';
  var trackKind = supported ? getter(Track.prototype, 'kind') : null;
  var trackState = supported ? getter(Track.prototype, 'readyState') : null;
  var trackMuted = supported ? getter(Track.prototype, 'muted') : null;
  var enabled = supported ? describe(Track.prototype, 'enabled') : null;
  var trackEnabled = enabled && typeof enabled.get === 'function' ? enabled.get : null;
  var setEnabled = enabled && typeof enabled.set === 'function' ? enabled.set : null;
  var trackStop = supported ? Track.prototype.stop : null;
  var streamTracks = supported ? Stream.prototype.getTracks : null;
  var listen = supported ? Target.prototype.addEventListener : null;
  supported = supported && !!trackKind && !!trackState && !!trackEnabled &&
      typeof trackStop === 'function' && typeof streamTracks === 'function' &&
      typeof listen === 'function';
  var known = supported ? new WeakSetCtor() : null;
  var knownAdd = supported ? WeakSetCtor.prototype.add : null;
  var knownHas = supported ? WeakSetCtor.prototype.has : null;

  function isKnown(track) {
    try { return apply(knownHas, known, [track]); } catch (_) { return false; }
  }
  function live(track) {
    try { return apply(trackState, track, []) === 'live'; } catch (_) { return false; }
  }
  function prune() {
    var kept = 0;
    for (var i = 0; i < tracks.length; i++) {
      if (live(tracks[i])) tracks[kept++] = tracks[i];
    }
    tracks.length = kept;
  }
  function device(kind) {
    var found = 0;
    for (var i = 0; i < tracks.length; i++) {
      var track = tracks[i];
      try {
        if (apply(trackKind, track, []) !== kind || !live(track)) continue;
        var muted = trackMuted ? apply(trackMuted, track, []) === true : false;
        if (apply(trackEnabled, track, []) === true && !muted) return 1;
        found = 2;
      } catch (_) {}
    }
    return found;
  }
  function state() {
    if (!supported) return '00';
    prune();
    return '' + device('video') + device('audio');
  }
  function flush() {
    timer = 0;
    var now = state();
    var kept = 0;
    for (var i = 0; i < waiters.length; i++) {
      var waiter = waiters[i];
      if (waiter.s !== now) {
        try { waiter.r(now); } catch (_) {}
      } else {
        waiters[kept++] = waiter;
      }
    }
    waiters.length = kept;
  }
  function changed() {
    if (timer) return;
    try {
      timer = apply(setTimer, root, [flush, GATHER_MS]) || 0;
      if (!timer) flush();
    } catch (_) {
      timer = 0;
      flush();
    }
  }
  function remember(track) {
    try {
      if (!track || isKnown(track)) return;
      var kind = apply(trackKind, track, []);
      if ((kind !== 'audio' && kind !== 'video') || !live(track)) return;
      prune();
      if (tracks.length >= MAX_TRACKS) return;
      apply(knownAdd, known, [track]);
      tracks[tracks.length] = track;
      apply(listen, track, ['ended', changed]);
      apply(listen, track, ['mute', changed]);
      apply(listen, track, ['unmute', changed]);
      changed();
    } catch (_) {}
  }
  function observe(stream) {
    try {
      var list = apply(streamTracks, stream, []);
      for (var i = 0; i < list.length && i < MAX_TRACKS; i++) remember(list[i]);
    } catch (_) {}
    return stream;
  }

  if (supported) {
    replaceMethod(Devices.prototype, 'getUserMedia', function (target, self, args) {
      var result = apply(target, self, args);
      return apply(promiseThen, apply(promiseResolve, PromiseCtor, [result]), [observe]);
    });
    // The callback form some calling sites still use.
    var NavigatorCtor = root.Navigator;
    var legacy = function (target, self, args) {
      var success = args[1];
      if (typeof success === 'function') {
        args[1] = function (stream) {
          observe(stream);
          return apply(success, this, arguments);
        };
      }
      return apply(target, self, args);
    };
    if (typeof NavigatorCtor === 'function') {
      replaceMethod(NavigatorCtor.prototype, 'webkitGetUserMedia', legacy);
      replaceMethod(NavigatorCtor.prototype, 'getUserMedia', legacy);
    }
    // A copy of a camera or microphone track holds the device as well.
    replaceMethod(Track.prototype, 'clone', function (target, self, args) {
      var copy = apply(target, self, args);
      if (isKnown(self)) remember(copy);
      return copy;
    });
    replaceMethod(Stream.prototype, 'clone', function (target, self, args) {
      var copy = apply(target, self, args);
      try {
        var from = apply(streamTracks, self, []);
        var to = apply(streamTracks, copy, []);
        for (var i = 0; i < from.length && i < to.length && i < MAX_TRACKS; i++) {
          if (isKnown(from[i])) remember(to[i]);
        }
      } catch (_) {}
      return copy;
    });
    // stop() fires no event and enabled has none, so both are observed here.
    replaceMethod(Track.prototype, 'stop', function (target, self, args) {
      var result = apply(target, self, args);
      if (isKnown(self)) changed();
      return result;
    });
    if (setEnabled && enabled.configurable) {
      try {
        defineProperty(Track.prototype, 'enabled', {
          __proto__: null,
          get: trackEnabled,
          set: disguise(setEnabled, function (target, self, args) {
            var result = apply(target, self, args);
            if (isKnown(self)) changed();
            return result;
          }),
          enumerable: enabled.enumerable,
          configurable: true
        });
      } catch (_) {}
    }
  }

  function watch(last) {
    var answer = null;
    var promise = new PromiseCtor(function (resolve) { answer = resolve; });
    var now = state();
    if (last !== now) {
      answer(now);
      return promise;
    }
    if (waiters.length >= MAX_WAITERS) {
      // The oldest waiter gets the unchanged state and asks again.
      var oldest = waiters[0];
      for (var i = 1; i < waiters.length; i++) waiters[i - 1] = waiters[i];
      waiters.length = waiters.length - 1;
      try { oldest.r(now); } catch (_) {}
    }
    waiters[waiters.length] = {__proto__: null, s: now, r: answer};
    return promise;
  }
  function stop() {
    var stopped = 0;
    for (var i = 0; i < tracks.length; i++) {
      if (!live(tracks[i])) continue;
      try {
        apply(trackStop, tracks[i], []);
        stopped++;
      } catch (_) {}
    }
    changed();
    return stopped;
  }
  try {
    defineProperty(watch, 'stop', {__proto__: null, value: stop});
    freeze(watch);
    defineProperty(root, key, {__proto__: null, value: watch});
  } catch (_) {}
})();
