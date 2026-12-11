import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./worker-compat.js', import.meta.url), 'utf8');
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

// Fork (T-769): the passkey popout path. WebView2 gives `windows.create` no
// usable Window when Zephium opens the extension page as an ordinary tab.
function windowFixture({create} = {}) {
  const created = [], timers = new Set();
  const id = 'b'.repeat(32);
  const chrome = {
    runtime: {id, onMessage: event(), getURL: path => `chrome-extension://${id}/${path.replace(/^\/+/, '')}`},
    tabs: {onCreated: event(), onUpdated: event(), create: () => {}},
    windows: {create: create || ((properties, callback) => created.push({properties, callback}))},
  };
  const context = vm.createContext({chrome, URL, setTimeout: fn => { timers.add(fn); return fn; }, clearTimeout: fn => timers.delete(fn)});
  vm.runInContext(source, context);
  return {chrome, created, timers, context};
}
const popoutPath = 'popup/index.html?uilocation=popout&singleActionPopout=vault_Fido2Popout_s1#/fido2?sessionId=s1&senderTabId=4';
const listening = chrome => chrome.tabs.onCreated.listeners.size + chrome.tabs.onUpdated.listeners.size;

test('a popout opened as a tab resolves to that tab\'s window in callback form', async () => {
  const {chrome, created, timers} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  let window;
  assert.equal(chrome.windows.create({url, type: 'popup', focused: true, width: 380, height: 570}, w => window = w), undefined);
  assert.equal(created[0].properties.url, url);
  created[0].callback(undefined);
  chrome.tabs.onCreated.emit({id: 31, windowId: 9, pendingUrl: url});
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(window.id, 9);
  assert.equal(window.tabs[0].id, 31);
  assert.equal(window.focused, true);
  assert.equal(listening(chrome), 0);
  assert.equal(timers.size, 0);
});

test('a denied native window still resolves once the tab navigates to the page', async () => {
  // A reused blank view reports the page only through onUpdated, and the
  // router may already have rewritten the fragment.
  const {chrome, created} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url, type: 'popup'});
  chrome.tabs.onCreated.emit({id: 40, windowId: 12, url: 'about:blank'});
  chrome.runtime.lastError = {message: 'Failed to create window'};
  created[0].callback();
  delete chrome.runtime.lastError;
  const navigated = url.replace('#/fido2', '#/fido2-redirected');
  chrome.tabs.onUpdated.emit(41, {url: navigated}, {id: 40, windowId: 12, url: navigated});
  chrome.tabs.onUpdated.emit(40, {url: navigated}, {id: 40, windowId: 12, url: navigated});
  const window = await result;
  assert.equal(window.id, 12);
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
});

test('a matched tab settles after a grace period when the native callback never comes', async () => {
  const {chrome, timers} = windowFixture();
  const url = chrome.runtime.getURL(popoutPath);
  const result = chrome.windows.create({url: [url]});
  chrome.tabs.onCreated.emit({id: 50, windowId: 15, url});
  assert.equal(timers.size, 2);
  const [grace] = [...timers].slice(-1);
  grace();
  assert.equal((await result).id, 15);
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

test('two popouts match their own URLs in any order', async () => {
  const {chrome, created} = windowFixture();
  const first = chrome.windows.create({url: chrome.runtime.getURL('popup/index.html?singleActionPopout=a')});
  const second = chrome.windows.create({url: chrome.runtime.getURL('popup/index.html?singleActionPopout=b')});
  created.forEach(call => call.callback());
  chrome.tabs.onCreated.emit({id: 72, windowId: 32, url: chrome.runtime.getURL('popup/index.html?singleActionPopout=b')});
  chrome.tabs.onCreated.emit({id: 71, windowId: 31, url: chrome.runtime.getURL('popup/index.html?singleActionPopout=a')});
  assert.equal((await first).id, 31);
  assert.equal((await second).id, 32);
  assert.equal(listening(chrome), 0);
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
  const {chrome, created, context} = windowFixture();
  const windows = chrome.windows;
  const url = chrome.runtime.getURL(popoutPath);
  context.chrome = new Proxy({}, {get: () => undefined});
  const result = windows.create({url});
  created[0].callback();
  chrome.tabs.onCreated.emit({id: 80, windowId: 40, url});
  assert.equal((await result).id, 40);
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
