import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./worker-compat.js', import.meta.url), 'utf8');
// Values made inside the worker's context have that context's prototypes; strict
// deepEqual compares prototypes, so they are copied into this realm first.
const plain = value => JSON.parse(JSON.stringify(value));
function event() {
  const listeners = new Set();
  return {listeners, addListener: fn => listeners.add(fn), removeListener: fn => listeners.delete(fn),
    emit: (...args) => [...listeners].map(fn => fn(...args))};
}
function fixture() {
  const calls = [], timers = new Set();
  const chrome = {
    runtime: {id: 'a'.repeat(32), onMessage: event(), getURL: path => `chrome-extension://${'a'.repeat(32)}/${path.replace(/^\/+/, '')}`},
    tabs: {onCreated: event(), create: (properties, callback) => calls.push({properties, callback}),
      get: async id => ({id, url: 'https://example.com/'})},
    action: {onClicked: event(), isEnabled: async () => true, getPopup: async () => ''}
  };
  const context = vm.createContext({chrome, URL, setTimeout: fn => { timers.add(fn); return fn; }, clearTimeout: fn => timers.delete(fn)});
  vm.runInContext(source, context);
  return {chrome, calls, timers, context};
}

test('create and the action relay keep working after the worker replaces its chrome global', async () => {
  // Proton Pass swaps `chrome` for a locked Proxy once its worker starts.
  const {chrome, calls, context} = fixture();
  const {runtime} = chrome;
  context.chrome = new Proxy({}, {get: () => undefined});
  const result = chrome.tabs.create({url: 'https://example.com/'});
  calls[0].callback({id: 7});
  assert.equal((await result).id, 7);
  const host = {id: runtime.id, url: runtime.getURL('zephium-windows-host/host.html')};
  const seen = [];
  chrome.action.onClicked.addListener(tab => seen.push(tab.id));
  const reply = await new Promise(resolve => runtime.onMessage.emit({__zephiumActionClick: true, tabId: 5}, host, resolve));
  assert.equal(reply.dispatched, true);
  assert.deepEqual(seen, [5]);
});

test('native Tab result wins and the temporary listener is removed', async () => {
  const {chrome, calls, timers} = fixture();
  const result = chrome.tabs.create({url: 'https://example.com/'});
  calls[0].callback({id: 7});
  assert.equal((await result).id, 7);
  assert.equal(chrome.tabs.onCreated.listeners.size, 0);
  assert.equal(timers.size, 0);
});

test('concurrent same-URL creates settle FIFO in promise and callback forms', async () => {
  const {chrome, calls} = fixture();
  const first = chrome.tabs.create({url: 'https://example.com/'});
  let callbackTab;
  assert.equal(chrome.tabs.create({url: 'https://example.com/'}, tab => callbackTab = tab), undefined);
  chrome.tabs.onCreated.emit({id: 11});
  calls[0].callback(undefined);
  calls[1].callback(undefined);
  chrome.tabs.onCreated.emit({id: 12});
  assert.equal((await first).id, 11);
  await Promise.resolve();
  assert.equal(callbackTab.id, 12);
  assert.equal(chrome.tabs.onCreated.listeners.size, 0);
});

test('a user-created tab is ignored and different URLs settle out of order', async () => {
  const {chrome, calls, timers} = fixture();
  const first = chrome.tabs.create({url: 'https://EXAMPLE.com:443'});
  let callbackTab;
  chrome.tabs.create({url: 'https://example.org/login'}, tab => callbackTab = tab);
  calls.forEach(call => call.callback());
  chrome.tabs.onCreated.emit({id: 90, url: 'https://unrelated.example/'});
  await Promise.resolve();
  assert.equal(callbackTab, undefined);
  assert.equal(timers.size, 2);
  chrome.tabs.onCreated.emit({id: 12, pendingUrl: 'https://example.org/login', url: 'about:blank'});
  chrome.tabs.onCreated.emit({id: 11, url: 'https://example.com/'});
  assert.equal((await first).id, 11);
  assert.equal(callbackTab.id, 12);
  assert.equal(timers.size, 0);
  assert.equal(chrome.tabs.onCreated.listeners.size, 0);
});

test('relative extension URLs match native absolute URLs before FIFO', async () => {
  const {chrome, calls} = fixture();
  const first = chrome.tabs.create({url: 'first.html'});
  const second = chrome.tabs.create({url: 'second.html'});
  calls.forEach(call => call.callback());
  chrome.tabs.onCreated.emit({id: 22, url: chrome.runtime.getURL('second.html')});
  chrome.tabs.onCreated.emit({id: 21, url: chrome.runtime.getURL('first.html')});
  assert.equal((await first).id, 21);
  assert.equal((await second).id, 22);
});

test('native errors reject promises and expose callback lastError only during callback', async () => {
  const {chrome, calls} = fixture();
  const first = chrome.tabs.create({url: 'invalid'});
  chrome.runtime.lastError = {message: 'Native rejection'};
  calls[0].callback();
  delete chrome.runtime.lastError;
  await assert.rejects(first, /Native rejection/);
  let message;
  chrome.tabs.create({url: 'invalid'}, () => message = chrome.runtime.lastError?.message);
  chrome.runtime.lastError = {message: 'Callback rejection'};
  calls[1].callback();
  delete chrome.runtime.lastError;
  await Promise.resolve();
  assert.equal(message, 'Callback rejection');
  assert.equal(chrome.runtime.lastError, undefined);
  assert.equal(chrome.tabs.onCreated.listeners.size, 0);
});

test('a denied create with no native event times out without leaking listeners', async () => {
  const {chrome, calls, timers} = fixture();
  const result = chrome.tabs.create({url: 'https://example.com/'});
  calls[0].callback();
  for (const timer of [...timers]) timer();
  await assert.rejects(result, /timed out/);
  assert.equal(timers.size, 0);
  assert.equal(chrome.tabs.onCreated.listeners.size, 0);
});

test('action relay checks host identity and honors listener removal and popup changes', async () => {
  const {chrome} = fixture();
  const seen = [];
  const removed = () => assert.fail('removed listener called');
  chrome.action.onClicked.addListener(removed);
  chrome.action.onClicked.removeListener(removed);
  chrome.action.onClicked.addListener(tab => seen.push(tab.id));
  const host = {id: chrome.runtime.id, url: chrome.runtime.getURL('zephium-windows-host/host.html')};
  const message = {__zephiumActionClick: true, tabId: 23};
  chrome.runtime.onMessage.emit(message, {...host, url: 'https://example.com/'}, () => assert.fail('web sender accepted'));
  const dispatch = () => new Promise(resolve => chrome.runtime.onMessage.emit(message, host, resolve));
  assert.equal((await dispatch()).dispatched, true);
  assert.deepEqual(seen, [23]);
  chrome.action.getPopup = async () => chrome.runtime.getURL('popup.html');
  assert.match((await dispatch()).error, /Action changed/);
  assert.deepEqual(seen, [23]);
});

// Fork (T-769, T-796): the passkey popout path. WebView2 gives `windows.create`
// no usable Window when Zephium opens the extension page as an ordinary tab.
// The fixture is a small native browser: one real window (9) and its tabs.
function windowFixture({create, follows = true} = {}) {
  const created = [], timers = new Set(), calls = [];
  const id = 'b'.repeat(32);
  const open = new Map();
  const reply = (callback, value) => typeof callback === 'function' ? callback(value) : Promise.resolve(value);
  const fail = (callback, message) => {
    if (typeof callback !== 'function') return Promise.reject(new Error(message));
    chrome.runtime.lastError = {message};
    try { callback(); } finally { delete chrome.runtime.lastError; }
  };
  const copy = tab => ({...tab});
  const last = args => args.find(arg => typeof arg === 'function');
  const chrome = {
    runtime: {id, onMessage: event(), getURL: path => `chrome-extension://${id}/${path.replace(/^\/+/, '')}`},
    tabs: {
      onCreated: event(), onUpdated: event(), onRemoved: event(), create: () => {},
      get: (tabId, callback) => open.has(tabId) ? reply(callback, copy(open.get(tabId))) : fail(callback, `No tab with id: ${tabId}.`),
      query: (info, callback) => {
        calls.push(['tabs.query', info, callback]);
        const found = [...open.values()].filter(tab => Object.entries(info || {}).every(([key, value]) => tab[key] === value));
        return reply(callback, found.map(copy));
      },
      remove: (tabId, callback) => {
        calls.push(['tabs.remove', tabId]);
        if (!open.has(tabId)) return fail(callback, `No tab with id: ${tabId}.`);
        const result = reply(callback);
        browser.close(tabId);
        return result;
      },
      update: (tabId, properties, callback) => {
        calls.push(['tabs.update', tabId, properties]);
        if (properties?.active) browser.activate(tabId);
        return reply(callback, copy(open.get(tabId)));
      },
    },
    windows: {
      create: create || ((properties, callback) => created.push({properties, callback})),
      onRemoved: event(), onFocusChanged: event(),
      get: (windowId, ...rest) => { calls.push(['windows.get', windowId, ...rest]); return reply(last(rest), {id: windowId, type: 'normal'}); },
      getAll: (...rest) => {
        calls.push(['windows.getAll', ...rest]);
        const populate = rest[0]?.populate === true;
        const tabs = [...open.values()].filter(tab => tab.windowId === 9).map(copy);
        return reply(last(rest), [{id: 9, type: 'normal', ...(populate ? {tabs} : {})}]);
      },
      getCurrent: (...rest) => { calls.push(['windows.getCurrent', ...rest]); return reply(last(rest), {id: 9, type: 'normal', focused: true}); },
      update: (windowId, info, callback) => { calls.push(['windows.update', windowId, info]); return reply(callback, {id: windowId}); },
      remove: (windowId, callback) => { calls.push(['windows.remove', windowId]); return reply(callback); },
    },
  };
  if (!follows) delete chrome.tabs.onRemoved;
  const browser = {
    open(tab) {
      open.set(tab.id, {active: false, ...tab});
      if (tab.active) browser.activate(tab.id);
      chrome.tabs.onCreated.emit({...tab});
    },
    activate(tabId) {
      const shown = open.get(tabId);
      for (const tab of open.values()) if (tab.windowId === shown.windowId) tab.active = tab === shown;
    },
    // The person closes the tab: the native event names the real window.
    close(tabId) {
      const tab = open.get(tabId);
      open.delete(tabId);
      chrome.tabs.onRemoved?.emit(tabId, {windowId: tab.windowId, isWindowClosing: false});
    },
    flush() {
      for (const timer of [...timers]) { timers.delete(timer); timer(); }
    },
  };
  const context = vm.createContext({chrome, URL, setTimeout: fn => { timers.add(fn); return fn; }, clearTimeout: fn => timers.delete(fn)});
  vm.runInContext(source, context);
  return {chrome, created, timers, context, calls, browser};
}
const popoutPath = 'popup/index.html?uilocation=popout&singleActionPopout=vault_Fido2Popout_s1#/fido2?sessionId=s1&senderTabId=4';
const listening = chrome => chrome.tabs.onCreated.listeners.size + chrome.tabs.onUpdated.listeners.size;
// Every popout window id lies above any real Chromium window id.
const FIRST_POPOUT = 2000000000;
const tick = () => new Promise(resolve => setImmediate(resolve));
// Bitwarden's openFido2Popout: a popup window for its page, answered by a tab.
function openPopout({chrome, created, browser}, {tabId = 31, path = popoutPath} = {}) {
  const url = chrome.runtime.getURL(path);
  const result = chrome.windows.create({url, type: 'popup', focused: true, width: 380, height: 570});
  created.at(-1).callback(undefined);
  browser.open({id: tabId, windowId: 9, url, active: true});
  return result;
}

test('a popout opened as a tab gets a window of its own in callback form', async () => {
  const {chrome, created, timers, browser} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  let window;
  assert.equal(chrome.windows.create({url, type: 'popup', focused: true, width: 380, height: 570}, w => window = w), undefined);
  assert.equal(created[0].properties.url, url);
  created[0].callback(undefined);
  browser.open({id: 31, windowId: 9, pendingUrl: url});
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(window.id, FIRST_POPOUT);
  assert.equal(window.type, 'popup');
  assert.equal(window.focused, true);
  assert.equal(window.tabs.length, 1);
  assert.equal(window.tabs[0].id, 31);
  assert.equal(window.tabs[0].windowId, window.id);
  assert.equal(listening(chrome), 0);
  assert.equal(timers.size, 0);
});

test('a denied native window still resolves once the tab navigates to the page', async () => {
  // A reused blank view reports the page only through onUpdated, and the
  // router may already have rewritten the fragment.
  const {chrome, created, browser} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url, type: 'popup'});
  browser.open({id: 40, windowId: 9, url: 'about:blank'});
  chrome.runtime.lastError = {message: 'Failed to create window'};
  created[0].callback();
  delete chrome.runtime.lastError;
  const navigated = url.replace('#/fido2', '#/fido2-redirected');
  chrome.tabs.onUpdated.emit(41, {url: navigated}, {id: 40, windowId: 9, url: navigated});
  chrome.tabs.onUpdated.emit(40, {url: navigated}, {id: 40, windowId: 9, url: navigated});
  const window = await result;
  assert.equal(window.id, FIRST_POPOUT);
  assert.equal(window.tabs[0].id, 40);
  assert.equal(listening(chrome), 0);
});

test('a real native Window wins over a matching tab and is returned untouched', async () => {
  const {chrome, created, timers} = windowFixture();
  const url = chrome.runtime.getURL('popup/index.html');
  const result = chrome.windows.create({url});
  const native = {id: 77, tabs: [{id: 78}]};
  created[0].callback(native);
  assert.equal(await result, native);
  assert.equal(listening(chrome), 0);
  assert.equal(timers.size, 0);
  // Nothing was taken for a popout: tab removals keep their native shape.
  assert.equal(chrome.tabs.onRemoved.listeners.size, 0);
});

test('a matched tab settles after a grace period when the native callback never comes', async () => {
  const {chrome, timers, browser} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url: [url]});
  browser.open({id: 50, windowId: 9, url});
  assert.equal(timers.size, 2);
  const [grace] = [...timers].slice(-1);
  grace();
  const window = await result;
  assert.equal(window.id, FIRST_POPOUT);
  assert.equal(window.tabs[0].id, 50);
  assert.equal(timers.size, 0);
  assert.equal(listening(chrome), 0);
});

test('other tabs are never taken for the popout, and an unmatched request keeps the native answer', async () => {
  const {chrome, created, timers} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url});
  chrome.tabs.onCreated.emit({id: 60, windowId: 20, url: 'https://github.com/login'});
  chrome.tabs.onCreated.emit({id: 61, windowId: 21});
  chrome.tabs.onCreated.emit({id: 62, url});
  chrome.tabs.onUpdated.emit(63, {title: 'x'}, {id: 63, windowId: 22, url});
  created[0].callback(undefined);
  for (const timer of [...timers]) timer();
  assert.equal(await result, undefined);
  assert.equal(listening(chrome), 0);
});

test('an unmatched native error rejects the promise and reaches a callback only as lastError', async () => {
  const {chrome, created, timers} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const first = chrome.windows.create({url});
  let message, argument = 'unset';
  chrome.windows.create({url: chrome.runtime.getURL('other.html')}, value => {
    argument = value;
    message = chrome.runtime.lastError?.message;
  });
  chrome.runtime.lastError = {message: 'Failed to create window'};
  created.forEach(call => call.callback());
  delete chrome.runtime.lastError;
  for (const timer of [...timers]) timer();
  await assert.rejects(first, /Failed to create window/);
  await Promise.resolve();
  assert.equal(message, 'Failed to create window');
  assert.equal(argument, undefined);
  assert.equal(chrome.runtime.lastError, undefined);
  assert.equal(listening(chrome), 0);
});

test('two popouts match their own URLs in any order and get windows of their own', async () => {
  const {chrome, created, browser} = windowFixture();
  const first = chrome.windows.create({url: chrome.runtime.getURL('popup/index.html?singleActionPopout=a')});
  const second = chrome.windows.create({url: chrome.runtime.getURL('popup/index.html?singleActionPopout=b')});
  created.forEach(call => call.callback());
  browser.open({id: 72, windowId: 9, url: chrome.runtime.getURL('popup/index.html?singleActionPopout=b')});
  browser.open({id: 71, windowId: 9, url: chrome.runtime.getURL('popup/index.html?singleActionPopout=a')});
  const [a, b] = [await first, await second];
  assert.equal(a.tabs[0].id, 71);
  assert.equal(b.tabs[0].id, 72);
  assert.notEqual(a.id, b.id);
  assert.ok(a.id >= FIRST_POPOUT && b.id >= FIRST_POPOUT);
  // Each closes alone.
  const removed = [];
  chrome.windows.onRemoved.addListener(id => removed.push(id));
  browser.close(72);
  browser.flush();
  assert.deepEqual(removed, [b.id]);
  assert.equal((await chrome.windows.get(a.id)).id, a.id);
});

test('a synchronous native refusal rejects at once without leaking listeners or timers', async () => {
  const {chrome, timers} = windowFixture({create: () => { throw new Error('Invalid value for bounds'); }});
  await assert.rejects(chrome.windows.create({url: chrome.runtime.getURL(popoutPath)}), /Invalid value for bounds/);
  assert.equal(listening(chrome), 0);
  assert.equal(timers.size, 0);
});

test('a create without a URL passes straight through to the native call', () => {
  const {chrome, created} = windowFixture();
  const callback = () => {};
  chrome.windows.create({type: 'normal'}, callback);
  chrome.windows.create(callback);
  assert.equal(created.length, 2);
  assert.equal(created[0].callback, callback);
  assert.equal(created[1].properties, undefined);
  assert.equal(created[1].callback, callback);
  assert.equal(listening(chrome), 0);
});

test('the popout shim keeps the native objects after the worker replaces its chrome global', async () => {
  const {chrome, created, context, browser} = windowFixture();
  const windows = chrome.windows;
  const url = chrome.runtime.getURL(popoutPath);
  context.chrome = new Proxy({}, {get: () => undefined});
  const result = windows.create({url});
  created[0].callback();
  browser.open({id: 80, windowId: 9, url});
  const window = await result;
  assert.equal(window.id, FIRST_POPOUT);
  assert.equal(window.tabs[0].id, 80);
});

test('without the events to follow a popout, the tab\'s own window is answered', async () => {
  const {chrome, created, browser} = windowFixture({follows: false});
  const window = await openPopout({chrome, created, browser});
  assert.equal(window.id, 9);
  assert.equal(window.tabs[0].id, 31);
});

// Fork (T-796): closing the popout tab must remove its window, or Bitwarden's
// passkey session and the site's request wait forever.
test('closing the popout tab fires windows.onRemoved once, after tabs.onRemoved, then focus returns', async () => {
  const fixture = windowFixture();
  const {chrome, browser} = fixture;
  const order = [];
  chrome.tabs.onRemoved.addListener((tabId, info) => order.push(['tab', tabId, info.windowId, info.isWindowClosing]));
  chrome.windows.onRemoved.addListener(windowId => order.push(['window', windowId]));
  chrome.windows.onFocusChanged.addListener(windowId => order.push(['focus', windowId]));
  const window = await openPopout(fixture);
  browser.close(31);
  // Every tab listener sees the tab leave its popout before the window goes.
  assert.deepEqual(order, [['tab', 31, window.id, true]]);
  browser.flush();
  assert.deepEqual(order, [['tab', 31, window.id, true], ['window', window.id], ['focus', 9]]);
  // A repeated native event for the tab removes nothing more.
  chrome.tabs.onRemoved.emit(31, {windowId: 9, isWindowClosing: false});
  browser.flush();
  assert.deepEqual(order.slice(3), [['tab', 31, 9, false]]);
  // Only the extension's own listener stays on the native event.
  assert.equal(chrome.tabs.onRemoved.listeners.size, 1);
});

test('Bitwarden\'s fido2 session follows its popout id to the tab close', async () => {
  // browser-fido2-user-interface.service: windowClosed$ filters
  // windows.onRemoved by the id openFido2Popout returned.
  const fixture = windowFixture();
  const {chrome, browser} = fixture;
  let aborted = 0;
  const popoutId = (await openPopout(fixture)).id;
  chrome.windows.onRemoved.addListener(windowId => { if (windowId === popoutId) aborted++; });
  browser.close(31);
  browser.flush();
  assert.equal(aborted, 1);
});

test('windows.remove on a popout closes its tab, never a real window', async () => {
  const fixture = windowFixture();
  const {chrome, browser, calls} = fixture;
  const window = await openPopout(fixture);
  const removed = [];
  chrome.windows.onRemoved.addListener(id => removed.push(id));
  let done = false;
  assert.equal(chrome.windows.remove(window.id, () => done = true), undefined);
  await tick();
  assert.equal(done, true);
  assert.deepEqual(calls.filter(([name]) => name.startsWith('windows.remove') || name === 'tabs.remove'), [['tabs.remove', 31]]);
  browser.flush();
  assert.deepEqual(removed, [window.id]);
  // The window is gone; its id now means nothing here and reaches the native API.
  await chrome.windows.remove(window.id);
  assert.deepEqual(calls.at(-1), ['windows.remove', window.id]);
});

test('Bitwarden\'s closeSingleActionPopout finds the tab in its popout and removes that window', async () => {
  const fixture = windowFixture();
  const {chrome, browser, calls} = fixture;
  const window = await openPopout(fixture);
  browser.open({id: 5, windowId: 9, url: 'https://github.com/login'});
  const url = chrome.runtime.getURL(popoutPath);
  const [tab] = await chrome.tabs.query({url});
  assert.equal(tab.id, 31);
  assert.equal(tab.windowId, window.id);
  assert.equal((await chrome.tabs.get(31)).windowId, window.id);
  assert.equal((await chrome.tabs.get(5)).windowId, 9);
  // The popout's tabs are asked for in the window the tab really stands in.
  const inPopout = await chrome.tabs.query({windowId: window.id});
  assert.deepEqual(plain(inPopout.map(tab => tab.id)), [31]);
  assert.deepEqual(plain(calls.filter(([name]) => name === 'tabs.query').at(-1)[1]), {windowId: 9});
  const removed = [];
  chrome.windows.onRemoved.addListener(id => removed.push(id));
  await chrome.windows.remove(tab.windowId);
  browser.flush();
  assert.deepEqual(removed, [window.id]);
  assert.ok(!calls.some(([name]) => name === 'windows.remove'));
});

test('windows.update focuses a popout by activating its tab, and real windows pass through', async () => {
  const fixture = windowFixture();
  const {chrome, browser, calls} = fixture;
  const window = await openPopout(fixture);
  browser.open({id: 5, windowId: 9, url: 'https://github.com/login', active: true});
  const updated = await chrome.windows.update(window.id, {focused: true, width: 380, height: 570});
  assert.equal(updated.id, window.id);
  assert.equal(updated.focused, true);
  assert.deepEqual(plain(calls.filter(([name]) => name === 'tabs.update')), [['tabs.update', 31, {active: true}]]);
  // A tab has no bounds of its own: nothing else moves.
  await chrome.windows.update(window.id, {width: 400});
  assert.equal(calls.filter(([name]) => name === 'tabs.update').length, 1);
  assert.ok(!calls.some(([name, id]) => name === 'windows.update' && id === window.id));
  await chrome.windows.update(9, {focused: true});
  assert.deepEqual(calls.at(-1), ['windows.update', 9, {focused: true}]);
});

test('windows.get, getAll and getCurrent answer for the popout and leave real windows native', async () => {
  const fixture = windowFixture();
  const {chrome, browser, calls} = fixture;
  browser.open({id: 5, windowId: 9, url: 'https://github.com/login', active: true});
  const window = await openPopout(fixture);
  const got = await chrome.windows.get(window.id, {populate: true});
  assert.equal(got.id, window.id);
  assert.equal(got.type, 'popup');
  assert.equal(got.focused, true);
  assert.deepEqual(plain(got.tabs.map(tab => [tab.id, tab.windowId])), [[31, window.id]]);
  assert.equal((await chrome.windows.get(window.id)).tabs, undefined);
  let viaCallback;
  chrome.windows.get(window.id, value => viaCallback = value);
  await tick();
  assert.equal(viaCallback.id, window.id);
  // A real id reaches the native API with the caller's own arguments.
  const info = {populate: true}, callback = () => {};
  chrome.windows.get(9, info, callback);
  assert.deepEqual(calls.at(-1), ['windows.get', 9, info, callback]);
  const all = await chrome.windows.getAll({populate: true});
  assert.deepEqual(plain(all.map(window => window.id)), [9, window.id]);
  assert.deepEqual(plain(all[0].tabs.map(tab => tab.id)), [5]);
  assert.deepEqual(plain((await chrome.windows.getAll({windowTypes: ['normal']})).map(window => window.id)), [9]);
  // The current window is the popout while its tab is the one showing.
  assert.equal((await chrome.windows.getCurrent({populate: true})).tabs[0].id, 31);
  browser.activate(5);
  assert.equal((await chrome.windows.getCurrent()).id, 9);
  // Once its tab closes, the popout's id means nothing here any more.
  browser.close(31);
  browser.flush();
  await chrome.windows.get(window.id);
  assert.deepEqual(calls.at(-1), ['windows.get', window.id]);
});

test('unrelated tabs and window events are left as the native API gives them', async () => {
  const fixture = windowFixture();
  const {chrome, browser, calls} = fixture;
  // No popout yet: calls reach the native API with the caller's own arguments.
  const callback = () => {};
  chrome.tabs.query({active: true}, callback);
  assert.equal(calls.at(-1)[2], callback);
  const window = await openPopout(fixture);
  browser.open({id: 5, windowId: 9, url: 'https://example.com/'});
  const seen = [], windowsRemoved = [];
  chrome.tabs.onRemoved.addListener((tabId, info) => seen.push([tabId, info]));
  chrome.windows.onRemoved.addListener(id => windowsRemoved.push(id));
  browser.close(5);
  browser.flush();
  assert.deepEqual(seen, [[5, {windowId: 9, isWindowClosing: false}]]);
  assert.deepEqual(windowsRemoved, []);
  assert.equal((await chrome.windows.get(window.id)).id, window.id);
});

test('removed or filtered listeners are not called, and a throwing one stops no other', async () => {
  const fixture = windowFixture();
  const {chrome, browser} = fixture;
  const window = await openPopout(fixture);
  const seen = [];
  const gone = () => assert.fail('removed listener called');
  chrome.windows.onRemoved.addListener(gone);
  chrome.windows.onRemoved.removeListener(gone);
  chrome.tabs.onRemoved.addListener(gone);
  chrome.tabs.onRemoved.removeListener(gone);
  chrome.windows.onRemoved.addListener(() => { throw new Error('listener failed'); });
  chrome.windows.onRemoved.addListener(id => seen.push(['normal only', id]), {windowTypes: ['normal']});
  chrome.windows.onRemoved.addListener(id => seen.push(['any', id]));
  browser.close(31);
  browser.flush();
  assert.deepEqual(seen, [['any', window.id]]);
});

test('a popout whose tab closed before its window was answered is removed at once', async () => {
  const {chrome, created, browser} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url, type: 'popup'});
  created[0].callback(undefined);
  // The tab is announced but already gone from the native browser.
  chrome.tabs.onCreated.emit({id: 33, windowId: 9, url});
  const window = await result;
  const removed = [];
  chrome.windows.onRemoved.addListener(id => removed.push(id));
  await tick();
  browser.flush();
  assert.deepEqual(removed, [window.id]);
  assert.equal(chrome.tabs.onRemoved.listeners.size, 0);
});

const privacySource = readFileSync(new URL('./privacy-compat.js', import.meta.url), 'utf8');

test('privacy shim exposes passwordSavingEnabled and persists set/clear with onChange', async () => {
  const store = {};
  const onChanged = event();
  const chrome = {
    runtime: {id: 'a'.repeat(32)},
    permissions: {
      contains: async () => false,
      request: async () => false,
    },
    storage: {
      onChanged,
      local: {
        get: (keys, cb) => {
          const out = {};
          for (const k of keys) if (k in store) out[k] = store[k];
          cb(out);
        },
        set: (items, cb) => {
          const prev = store.__zephium_privacy_overrides ? {...store.__zephium_privacy_overrides} : undefined;
          Object.assign(store, items);
          onChanged.emit({__zephium_privacy_overrides: {oldValue: prev, newValue: store.__zephium_privacy_overrides}}, 'local');
          cb?.();
        },
      },
    },
  };
  const context = vm.createContext({chrome, location: {protocol: 'chrome-extension:'}});
  vm.runInContext(privacySource, context);

  const initial = await chrome.privacy.services.passwordSavingEnabled.get({});
  assert.equal(initial.value, false);
  assert.equal(initial.levelOfControl, 'controllable_by_this_extension');
  assert.equal(await chrome.permissions.contains({permissions: ['privacy']}), true);
  assert.equal(await chrome.permissions.request({permissions: ['privacy']}), true);

  const events = [];
  chrome.privacy.services.passwordSavingEnabled.onChange.addListener(d => events.push(d));
  await new Promise(resolve => chrome.privacy.services.passwordSavingEnabled.set({value: false}, resolve));
  const controlled = await chrome.privacy.services.passwordSavingEnabled.get({});
  assert.equal(controlled.value, false);
  assert.equal(controlled.levelOfControl, 'controlled_by_this_extension');
  assert.equal(events[0].levelOfControl, 'controlled_by_this_extension');

  await chrome.privacy.services.passwordSavingEnabled.clear({});
  const cleared = await chrome.privacy.services.passwordSavingEnabled.get({});
  assert.equal(cleared.value, false);
  assert.equal(cleared.levelOfControl, 'controllable_by_this_extension');
});

test('privacy shim does not run on web origins', () => {
  const chrome = {runtime: {id: 'a'.repeat(32)}};
  const context = vm.createContext({chrome, location: {protocol: 'https:'}});
  vm.runInContext(privacySource, context);
  assert.equal(chrome.privacy, undefined);
});
