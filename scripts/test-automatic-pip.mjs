import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

const source = readFileSync(new URL('../crates/zephium-engine/src/platform/automatic_pip.js', import.meta.url), 'utf8');
function fixture() {
  const listeners = new Map();
  const doc = {
    defaultView: { innerWidth: 1200, innerHeight: 800 },
    pictureInPictureEnabled: true, pictureInPictureElement: null,
    nodes: [],
    createTreeWalker(root) {
      let index = 0;
      return { nextNode: () => root.nodes[index++] || null };
    },
    querySelectorAll(selector) { return this.nodes.filter(node => selector.split(',').includes(node.localName)); },
    querySelector: () => null,
    addEventListener() {}, removeEventListener() {},
    async exitPictureInPicture() {
      this.pictureInPictureElement = null;
      video.getRootNode().pictureInPictureElement = null;
      listeners.get('leavepictureinpicture')?.();
    },
  };
  const video = {
    ownerDocument: doc, localName: 'video', paused: false, ended: false, readyState: 4,
    currentSrc: 'https://example.com/video.mp4', currentTime: 1, duration: 120, playbackRate: 1,
    getRootNode: () => video.root || doc,
    play() { this.paused = false; }, pause() { this.paused = true; },
    muted: false, volume: 1, videoWidth: 640, videoHeight: 360,
    getBoundingClientRect: () => ({ x: 0, y: 0, left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 }),
    async requestPictureInPicture() { doc.pictureInPictureElement = video; },
    addEventListener: (type, listener) => listeners.set(type, listener),
    removeEventListener: type => listeners.delete(type),
  };
  doc.nodes.push(video);
  return { doc, video, run: runInNewContext(source, { document: doc }) };
}
test('switch back closes only automatically opened PiP', async () => {
  const { doc, video, run } = fixture();
  assert.equal(await run('leave', 1), true);
  assert.equal(doc.pictureInPictureElement, video);
  await run('return', 2);
  assert.equal(doc.pictureInPictureElement, null);
  doc.pictureInPictureElement = video;
  assert.equal(await run('leave', 3), false);
  await run('return', 4);
  assert.equal(doc.pictureInPictureElement, video);
});
test('return during native entry cancels the late presentation', async () => {
  const { doc, video, run } = fixture();
  let finish;
  video.requestPictureInPicture = () => new Promise(resolve => { finish = () => { doc.pictureInPictureElement = video; resolve(); }; });
  const entering = run('leave', 1);
  await run('return', 2);
  finish();
  assert.equal(await entering, false);
  assert.equal(doc.pictureInPictureElement, null);
  assert.equal(await run('leave', 1), false);
});
test('manual dismissal is respected until returning to the tab', async () => {
  const { doc, run } = fixture();
  await run('leave', 1);
  await doc.exitPictureInPicture();
  assert.equal(await run('leave', 2), false);
  await run('return', 3);
  assert.equal(await run('leave', 4), true);
});
test('rapid return and leave share a pending native entry', async () => {
  const { doc, video, run } = fixture();
  let finish;
  let calls = 0;
  video.requestPictureInPicture = () => new Promise(resolve => {
    calls++;
    finish = () => { doc.pictureInPictureElement = video; resolve(); };
  });
  const entering = run('leave', 1);
  await run('return', 2);
  await run('leave', 3);
  finish();
  assert.equal(await entering, true);
  assert.equal(calls, 1);
  assert.equal(doc.pictureInPictureElement, video);
  await run('return', 4);
  assert.equal(doc.pictureInPictureElement, null);
});
test('WebKit presentation uses the same ownership and return policy', async () => {
  const { doc, video, run } = fixture();
  doc.pictureInPictureEnabled = false;
  video.webkitPresentationMode = 'inline';
  video.webkitSupportsPresentationMode = mode => mode === 'picture-in-picture';
  video.webkitSetPresentationMode = mode => { video.webkitPresentationMode = mode; };
  assert.equal(await run('leave', 1), true);
  assert.equal(video.webkitPresentationMode, 'picture-in-picture');
  await run('return', 2);
  assert.equal(video.webkitPresentationMode, 'inline');
});
test('paused, muted, opted-out and fullscreen video never auto-opens', async () => {
  for (const key of ['paused', 'ended', 'muted', 'disablePictureInPicture']) {
    const { doc, video, run } = fixture();
    video[key] = true;
    assert.equal(await run('leave', 1), false, key);
    assert.equal(doc.pictureInPictureElement, null);
  }
  const { doc, run } = fixture();
  doc.fullscreenElement = {};
  assert.equal(await run('leave', 1), false);
});
test('native rejection leaves subsequent manual use available', async () => {
  const { doc, video, run } = fixture();
  video.requestPictureInPicture = async () => { throw new Error('policy denied'); };
  assert.equal(await run('leave', 1), false);
  doc.pictureInPictureElement = video;
  await run('return', 2);
  assert.equal(doc.pictureInPictureElement, video);
});

// Run the shared media chooser through the real watch and action scripts too.
const media = readFileSync(new URL('../crates/zephium-engine/src/host/media.rs', import.meta.url), 'utf8');
const rustScript = name => media.match(new RegExp(`const ${name}: &str = r#"([\\s\\S]*?)"#;`))[1];
const choose = rustScript('CHOOSE_JS');
const watch = rustScript('MEDIA_WATCH_JS').replace('__CHOOSE__', choose).replace('__LAST__', 'null');
const action = rustScript('MEDIA_ACTION_JS').replace('__CHOOSE__', choose);
function mediaContext(doc) {
  return { document: doc, navigator: {}, window: { setTimeout, clearTimeout } };
}

const watchFrom = last => rustScript('MEDIA_WATCH_JS')
  .replace('__CHOOSE__', choose).replace('__LAST__', JSON.stringify(last));

function trackListeners(target) {
  const listeners = new Map();
  target.addEventListener = (name, fn) => listeners.set(name, fn);
  target.removeEventListener = name => listeners.delete(name);
  return listeners;
}

for (const kind of ['shadow', 'frame']) {
  test(`an unchanged report follows a replacement ${kind} player and releases the old one`, async () => {
    const { doc, root } = insideShadow();
    const { doc: frame, video: player } = fixture();
    const next = kind === 'shadow' ? shadow(doc, [player]) : frame;
    player.ownerDocument = next.ownerDocument || next;
    player.root = next;
    const original = trackListeners(root), replacement = trackListeners(next);
    let subscriptions = 0, flush;
    doc.addEventListener = () => subscriptions++;
    const context = mediaContext(doc);
    context.window.setTimeout = fn => { flush = fn; return 1; };
    const initial = JSON.parse(await runInNewContext(watch, context));
    const waiting = runInNewContext(watchFrom(initial.k), context);
    const count = subscriptions;
    assert.ok(original.has('pause'));
    original.get('pause')({ type: 'pause' });
    doc.nodes = [kind === 'shadow'
      ? { localName: 'div', shadowRoot: next }
      : { localName: 'iframe', contentDocument: next }];
    flush();

    assert.equal(original.size, 0);
    assert.equal(subscriptions, count);
    assert.ok(replacement.has('seeked'));
    player.currentTime = 42;
    replacement.get('seeked')({ type: 'seeked' });
    flush();
    assert.equal(JSON.parse(await waiting).m.p, 42);
    assert.equal(replacement.size, 0);
    assert.equal(context.window.__zephium_media_stop__, undefined);
  });
}

for (const failure of ['read', 'subscribe']) {
  test(`a failed ${failure} during an event releases the media watch`, async () => {
    const { doc } = fixture();
    const context = mediaContext(doc);
    const listeners = trackListeners(doc);
    let flush;
    context.window.setTimeout = fn => { flush = fn; return 1; };
    const initial = JSON.parse(await runInNewContext(watch, context));
    const waiting = runInNewContext(watchFrom(initial.k), context);
    listeners.get('emptied')({ type: 'emptied' });
    const extra = shadow(doc), partial = trackListeners(extra);
    const lost = () => { throw new Error('document gone'); };
    if (failure === 'read') doc.createTreeWalker = lost;
    else {
      doc.nodes.push({ localName: 'div', shadowRoot: extra });
      extra.addEventListener = (name, fn) => partial.size ? lost() : partial.set(name, fn);
    }
    flush();
    assert.equal(listeners.size, 0);
    assert.equal(partial.size, 0);
    assert.equal(await waiting, null);
    assert.equal(context.window.__zephium_media_stop__, undefined);
  });
}

test('a paused picture-in-picture video is still the watched player', async () => {
  const { doc, video } = fixture();
  const other = { ...video };
  doc.nodes = [other, video];
  doc.pictureInPictureElement = video;
  video.paused = true;
  video.currentTime = 0;
  const report = JSON.parse(await runInNewContext(watch, mediaContext(doc)));
  assert.equal(report.m.i, 1);
  assert.equal(report.m.s, 0);
  assert.equal(await runInNewContext(action, mediaContext(doc))('play', 0), true);
  assert.equal(video.paused, false);
});

test('an idle video with unavailable PiP state does not interrupt playback reports', async () => {
  const { doc, video } = fixture();
  doc.nodes.unshift({
    ...video, paused: true, currentTime: 0,
    getRootNode() { throw new Error('unavailable'); },
    get webkitPresentationMode() { throw new Error('unavailable'); },
  });
  assert.equal(JSON.parse(await runInNewContext(watch, mediaContext(doc))).m.s, 1);
});

test('a finished PiP video yields to playing media', async () => {
  const { doc, video } = fixture();
  const finished = { ...video, ended: true, paused: true };
  doc.nodes.unshift(finished);
  doc.pictureInPictureElement = finished;
  const report = JSON.parse(await runInNewContext(watch, mediaContext(doc)));
  assert.equal(report.m.s, 1);
  assert.equal(report.m.i, 0);
});

test('media watch and actions find frames after the shadow node budget is exhausted', async () => {
  const parent = fixture();
  const child = fixture();
  parent.doc.nodes = [
    ...Array.from({ length: 4096 }, () => ({ localName: 'div' })),
    { localName: 'iframe', contentDocument: child.doc },
  ];
  assert.equal(JSON.parse(await runInNewContext(watch, mediaContext(parent.doc))).m.s, 1);
  assert.equal(await runInNewContext(action, mediaContext(parent.doc))('pause', 0), true);
  assert.equal(child.video.paused, true);
});

test('automatic PiP finds frames after the shadow node budget is exhausted', async () => {
  const parent = fixture();
  const child = fixture();
  parent.doc.nodes = [
    ...Array.from({ length: 4096 }, () => ({ localName: 'div' })),
    { localName: 'iframe', contentDocument: child.doc },
  ];
  assert.equal(await parent.run('leave', 1), true);
  assert.equal(child.doc.pictureInPictureElement, child.video);
});

test('frame discovery stays bounded when frames are inaccessible or numerous', async () => {
  for (const kind of ['inaccessible', 'documents']) {
    const parent = fixture();
    const child = fixture();
    const frames = kind === 'inaccessible'
      ? Array.from({ length: 64 }, () => ({ localName: 'iframe', get contentDocument() { throw new Error('cross origin'); } }))
      : Array.from({ length: 7 }, () => ({ localName: 'iframe', contentDocument: { ...fixture().doc, nodes: [] } }));
    parent.doc.nodes = [...frames, { localName: 'iframe', contentDocument: child.doc }];
    assert.equal(await parent.run('leave', 1), false, kind);
    assert.equal(await runInNewContext(action, mediaContext(parent.doc))('pause', 0), false, kind);
  }
});
function shadow(doc, nodes = []) {
  return { ownerDocument: doc, nodes, querySelectorAll: doc.querySelectorAll,
    addEventListener() {}, removeEventListener() {} };
}
function insideShadow(depth = 1) {
  const f = fixture();
  f.doc.nodes = [];
  let root = f.doc;
  for (let i = 0; i < depth; i++) {
    const next = shadow(f.doc);
    root.nodes.push({ localName: 'div', shadowRoot: next });
    root = next;
  }
  root.nodes.push(f.video);
  f.video.root = root;
  return { ...f, root };
}

test('open shadow media is watched, controlled and returned from automatic PiP', async () => {
  const { doc, video, root, run } = insideShadow(2);
  // Standard PiP retargets the document's element to the shadow host.
  video.requestPictureInPicture = async () => {
    root.pictureInPictureElement = video;
    doc.pictureInPictureElement = doc.nodes[0];
  };
  const context = mediaContext(doc);
  const act = runInNewContext(action, context);
  assert.equal(JSON.parse(await runInNewContext(watch, context)).m.s, 1);
  assert.equal(await act('pause', 0), true);
  assert.equal(video.paused, true);
  assert.equal(await act('play', 0), true);
  assert.equal(await run('leave', 1), true);
  assert.equal(JSON.parse(await runInNewContext(watch, context)).m.i, 1);
  await run('return', 2);
  assert.equal(root.pictureInPictureElement, null);
  assert.equal(await act('pip', 0), true);
  assert.equal(root.pictureInPictureElement, video);
  assert.equal(await act('pip', 0), true);
  assert.equal(root.pictureInPictureElement, null);
});

test('shadow discovery is bounded by depth, nodes and root count in both scripts', async () => {
  for (const kind of ['depth', 'nodes', 'roots']) {
    const f = insideShadow(kind === 'depth' ? 9 : 1);
    if (kind === 'nodes') f.doc.nodes.unshift(...Array.from({ length: 4096 }, () => ({ localName: 'div' })));
    if (kind === 'roots') f.doc.nodes.unshift(...Array.from({ length: 64 }, () => ({ localName: 'div', shadowRoot: shadow(f.doc) })));
    assert.equal(await f.run('leave', 1), false, kind);
    assert.equal(await runInNewContext(action, mediaContext(f.doc))('pause', 0), false, kind);
    assert.equal(JSON.parse(await runInNewContext(watch, mediaContext(f.doc))).m, null, kind);
  }
  const f = insideShadow(8);
  assert.equal(await f.run('leave', 1), true, 'the last admitted depth is usable');
  assert.equal(await runInNewContext(action, mediaContext(f.doc))('pause', 0), true);
});

test('shadow players in same-origin frames work while inaccessible frames stay out of scope', async () => {
  const parent = fixture();
  const child = insideShadow();
  parent.doc.nodes = [
    { localName: 'iframe', get contentDocument() { throw new Error('cross origin'); } },
    { localName: 'iframe', contentDocument: child.doc },
    { localName: 'div', shadowRoot: null }, // A closed root is not exposed.
  ];
  assert.equal(await parent.run('leave', 1), true);
  assert.equal(child.doc.pictureInPictureElement, child.video);
  assert.equal(await runInNewContext(action, mediaContext(parent.doc))('pause', 0), true);
  assert.equal(child.video.paused, true);
  parent.doc.nodes.splice(1, 1);
  await parent.run('return', 2);
  assert.equal(await parent.run('leave', 3), false);
  assert.equal(await runInNewContext(action, mediaContext(parent.doc))('pause', 0), false);
});


test('WebKit shadow video keeps automatic ownership and media controls', async () => {
  const { doc, video, run } = insideShadow();
  doc.pictureInPictureEnabled = false;
  video.webkitPresentationMode = 'inline';
  video.webkitSupportsPresentationMode = mode => mode === 'picture-in-picture';
  video.webkitSetPresentationMode = mode => { video.webkitPresentationMode = mode; };
  assert.equal(await run('leave', 1), true);
  assert.equal(video.webkitPresentationMode, 'picture-in-picture');
  assert.equal(JSON.parse(await runInNewContext(watch, mediaContext(doc))).m.i, 1);
  await run('return', 2);
  assert.equal(video.webkitPresentationMode, 'inline');
  const act = runInNewContext(action, mediaContext(doc));
  assert.equal(await act('pip', 0), true);
  assert.equal(video.webkitPresentationMode, 'picture-in-picture');
  assert.equal(await act('pip', 0), true);
  assert.equal(video.webkitPresentationMode, 'inline');
});

// T-806: Spotify plays from an element outside the page; its player bar stands in.
function spotify() {
  const button = {
    label: 'Pause', clicks: 0,
    getAttribute(name) { return name === 'aria-label' ? this.label : null; },
    click() { this.clicks++; },
  };
  const position = { textContent: '0:05' };
  const duration = { textContent: '3:21' };
  // The page's own short muted clip, which must not be taken for the music.
  const clip = fixture().video;
  Object.assign(clip, { muted: true, duration: 7, currentTime: 5 });
  const doc = {
    nodes: [clip],
    createTreeWalker(root) { let index = 0; return { nextNode: () => root.nodes[index++] || null }; },
    querySelectorAll(selector) { return this.nodes.filter(node => selector.split(',').includes(node.localName)); },
    querySelector(selector) {
      return {
        '[data-testid="control-button-playpause"]': button,
        '[data-testid="playback-position"]': position,
        '[data-testid="playback-duration"]': duration,
      }[selector] ?? null;
    },
    addEventListener() {}, removeEventListener() {},
  };
  clip.ownerDocument = doc;
  const session = { playbackState: 'none', metadata: { title: 'Lama-Lama', artist: 'Bernadya' } };
  const context = {
    document: doc, navigator: { mediaSession: session }, location: { hostname: 'open.spotify.com' },
    window: { setTimeout, clearTimeout },
    MutationObserver: class { observe() {} disconnect() {} },
  };
  const read = async () => JSON.parse(await runInNewContext(watch, context));
  return { button, position, duration, clip, session, context, read };
}

test('Spotify is read from its player bar: playing while its time moves, any button language', async () => {
  const bar = spotify();
  const first = await bar.read();
  assert.equal(first.m.t, 'Lama-Lama');
  assert.equal(first.m.p, 5);
  assert.equal(first.m.d, 201);
  // Nothing has moved yet: not taken as playing.
  assert.equal(first.m.s, 0);
  bar.position.textContent = '0:06';
  const moving = await bar.read();
  assert.equal(moving.m.s, 1);
  assert.equal(moving.m.p, 6);
  // Paused from the page: the button changes while the time has just moved.
  bar.button.label = 'Wiedergeben';
  const paused = await bar.read();
  assert.equal(paused.m.s, 0);
  assert.notEqual(paused.k, moving.k);
  // Playing again: the label it had while moving is playing.
  bar.button.label = 'Pause';
  assert.equal((await bar.read()).m.s, 1);
  // The page's own state wins where it gives one.
  bar.session.playbackState = 'paused';
  assert.equal((await bar.read()).m.s, 0);
});

test('Spotify remaining time, seeks and a new item are reported', async () => {
  const bar = spotify();
  await bar.read();
  bar.position.textContent = '0:06';
  bar.duration.textContent = '-3:15';
  const before = await bar.read();
  assert.equal(before.m.d, 201);
  // A jump the clock did not make changes the answer even with nothing else changed.
  bar.duration.textContent = '3:21';
  bar.position.textContent = '2:00';
  const jumped = await bar.read();
  assert.equal(jumped.m.p, 120);
  assert.notEqual(jumped.k, before.k);
  bar.session.metadata = { title: 'Next one', artist: 'Someone' };
  const next = await bar.read();
  assert.equal(next.m.t, 'Next one');
  assert.notEqual(next.m.n, jumped.m.n);
  // Unreadable times leave no duration rather than a wrong one.
  bar.duration.textContent = 'live';
  assert.equal((await bar.read()).m.d, null);
});

test('Spotify play and pause press its own button, never the muted clip', async () => {
  const bar = spotify();
  const act = runInNewContext(action, bar.context);
  assert.equal(await act('pause', 0), true);
  assert.equal(bar.button.clicks, 1);
  assert.equal(bar.clip.paused, false);
  // Where the page says it already is paused, pause does not press it back on.
  bar.session.playbackState = 'paused';
  assert.equal(await act('pause', 0), true);
  assert.equal(bar.button.clicks, 1);
  assert.equal(await act('play', 0), true);
  assert.equal(bar.button.clicks, 2);
  // Seek and picture in picture are not offered for it.
  assert.equal(await act('seek', 30), false);
  assert.equal(await act('pip', 0), false);
});

test('elsewhere the chooser still follows the page element', async () => {
  const { doc, video } = fixture();
  const context = { ...mediaContext(doc), location: { hostname: 'example.com' } };
  const answer = JSON.parse(await runInNewContext(watch, context));
  assert.equal(answer.m.s, 1);
  assert.equal(answer.m.d, 120);
  assert.equal(await runInNewContext(action, context)('pause', 0), true);
  assert.equal(video.paused, true);
});

test('Spotify paused right after it started is seen without polling', async () => {
  const bar = spotify();
  await bar.read();
  bar.position.textContent = '0:06';
  // The first move and the pause come in the same breath: the label it had
  // while moving is learnt from the change itself.
  assert.equal((await bar.read()).m.s, 1);
  bar.button.label = 'Play';
  bar.button.label = 'Putar';
  const paused = await bar.read();
  assert.equal(paused.m.s, 0);
});

// T-826: the page's cover art address, never its image.
test('the watch reports the Media Session artwork: smallest side of 128 or more, https only', async () => {
  const { doc } = fixture();
  const art = (src, sizes) => ({ src, sizes });
  const context = (artwork, location = {}) => ({
    ...mediaContext(doc), URL,
    navigator: { mediaSession: { metadata: { title: 'T', artist: 'A', artwork } } },
    location: { hostname: 'a.example', href: 'https://a.example/', search: '', ...location },
  });
  const read = async ctx => JSON.parse(await runInNewContext(watch, ctx));
  const sized = [art('https://a.example/64.jpg', '64x64'), art('https://a.example/300.jpg', '300x300'),
    art('https://a.example/640.jpg', '640x640')];
  assert.equal((await read(context(sized))).m.c, 'https://a.example/300.jpg');
  // None is big enough: the largest declared one; none declared: the first.
  assert.equal((await read(context([art('/s.jpg', '32x32'), art('/m.jpg', '96x96')]))).m.c, 'https://a.example/m.jpg');
  assert.equal((await read(context([art('https://a.example/x.jpg'), art('https://a.example/y.jpg')]))).m.c, 'https://a.example/x.jpg');
  // Not https: nothing, and the report still comes.
  for (const src of ['http://a.example/a.jpg', 'javascript:alert(1)', 'data:image/png;base64,AA==']) {
    const answer = await read(context([art(src, '300x300')]));
    assert.equal(answer.m.c, '', src);
    assert.equal(answer.m.s, 1);
  }
  assert.equal((await read(context([art('https://a.example/' + 'x'.repeat(2100), '300x300')]))).m.c, '');
  // Without a Media Session cover, YouTube's thumbnail; elsewhere nothing.
  const tube = { hostname: 'www.youtube.com', href: 'https://www.youtube.com/watch', search: '?v=dQw4w9WgXcQ&t=1' };
  const bare = { ...context([], tube), navigator: {} };
  assert.equal((await read(bare)).m.c, 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg');
  // On YouTube the JPEG thumbnail wins over its Media Session artwork, which
  // is served as AVIF (T-934).
  const sessionArt = [art('https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg?sqp=x&rs=y', '256x256')];
  assert.equal((await read(context(sessionArt, tube))).m.c, 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg');
  assert.equal((await read({ ...bare, location: { ...tube, hostname: 'example.com' } })).m.c, '');
  assert.equal((await read({ ...bare, location: { ...tube, search: '?v=short' } })).m.c, '');
  // A page without URL or location reports no address and still answers.
  const quiet = await read(mediaContext(doc));
  assert.equal(quiet.m.c, '');
  assert.equal(quiet.m.s, 1);
  // Only the cover changing is a new answer.
  const first = await read(context(sized));
  const second = await read(context([art('https://a.example/other.jpg', '300x300')]));
  assert.notEqual(first.k, second.k);
});

test('Spotify reports its cover and a new cover is a new answer', async () => {
  const bar = spotify();
  bar.context.URL = URL;
  bar.context.location = { hostname: 'open.spotify.com', href: 'https://open.spotify.com/', search: '' };
  bar.session.metadata.artwork = [{ src: 'https://i.scdn.co/image/aaa', sizes: '300x300' }];
  const first = await bar.read();
  assert.equal(first.m.c, 'https://i.scdn.co/image/aaa');
  bar.session.metadata.artwork = [{ src: 'https://i.scdn.co/image/bbb', sizes: '300x300' }];
  const second = await bar.read();
  assert.equal(second.m.c, 'https://i.scdn.co/image/bbb');
  assert.notEqual(first.k, second.k);
});
