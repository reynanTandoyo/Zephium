import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./window-remove.js', import.meta.url), 'utf8');
function fixture() {
  const removed = [], nativeRemoved = [];
  const tabsByWindow = new Map([[3, [{id: 30, windowId: 3}]], [4, [{id: 40, windowId: 4}, {id: 41, windowId: 4}]]]);
  const chrome = {
    runtime: {},
    windows: {remove: async id => { nativeRemoved.push(id); }},
    tabs: {
      // Chromium takes WINDOW_ID_NONE (-1) as "every window".
      query: async ({windowId}) => windowId === -1 ? [...tabsByWindow.values()].flat() : tabsByWindow.get(windowId) ?? [],
      remove: async ids => { removed.push(ids); }
    }
  };
  vm.runInNewContext(source, {chrome});
  return {chrome, removed, nativeRemoved};
}

test('removing a window closes its tabs and never reaches the native window close', async () => {
  const {chrome, removed, nativeRemoved} = fixture();
  assert.equal(await chrome.windows.remove(3), undefined);
  await chrome.windows.remove(4);
  assert.deepEqual(removed, [[30], [40, 41]]);
  assert.deepEqual(nativeRemoved, []);
});

test('the callback form settles and reports unknown or invalid windows through lastError', async () => {
  const {chrome, removed, nativeRemoved} = fixture();
  const settle = id => new Promise(resolve => {
    assert.equal(chrome.windows.remove(id, () => resolve(chrome.runtime.lastError?.message)), undefined);
  });
  assert.deepEqual(await Promise.all([settle(3), settle(9), settle('3')]),
    [undefined, 'No window with id: 9.', 'windowId must be an integer.']);
  assert.equal('lastError' in chrome.runtime, false);
  await assert.rejects(chrome.windows.remove(9), /No window with id: 9/);
  assert.deepEqual(removed, [[30]]);
  assert.deepEqual(nativeRemoved, []);
});

test('documents without extension window access are left alone', () => {
  vm.runInNewContext(source, {});
  const chrome = {webview: {}};
  vm.runInNewContext(source, {chrome});
  assert.deepEqual(Object.keys(chrome), ['webview']);
});

test('WINDOW_ID_NONE is no window and never closes every tab', async () => {
  const {chrome, removed, nativeRemoved} = fixture();
  await assert.rejects(chrome.windows.remove(-1), /No window with id: -1/);
  assert.deepEqual(removed, []);
  assert.deepEqual(nativeRemoved, []);
});

// Fork (T-796, T-1506): the worker loads this guard before worker-compat.js,
// whose popout windows have ids no native window has.
test('in the worker the popout layer answers first and leaves real windows to the guard', async () => {
  const compat = readFileSync(new URL('./worker-compat.js', import.meta.url), 'utf8');
  const event = () => {
    const listeners = new Set();
    return {addListener: listener => listeners.add(listener), removeListener: listener => listeners.delete(listener),
      emit: (...args) => { for (const listener of [...listeners]) listener(...args); }};
  };
  const closed = [], nativeRemoved = [];
  const open = new Map([[5, {id: 5, windowId: 9}]]);
  const reply = (callback, value) => typeof callback === 'function' ? callback(value) : Promise.resolve(value);
  const chrome = {
    runtime: {getURL: path => new URL(path, `chrome-extension://${'b'.repeat(32)}/`).href},
    tabs: {
      onCreated: event(), onUpdated: event(), onRemoved: event(), create() {},
      get: (id, callback) => reply(callback, open.get(id)),
      query: ({windowId}, callback) => reply(callback, [...open.values()].filter(tab => tab.windowId === windowId)),
      remove: (ids, callback) => {
        for (const id of [ids].flat()) { closed.push(id); open.delete(id); }
        return reply(callback);
      }
    },
    windows: {
      onRemoved: event(), onFocusChanged: event(), get() {}, update() {},
      create: (_properties, callback) => callback(undefined),
      remove: async id => { nativeRemoved.push(id); }
    }
  };
  const context = vm.createContext({chrome, URL, setTimeout: () => 0, clearTimeout() {}});
  vm.runInContext(source, context);
  vm.runInContext(compat, context);

  const url = chrome.runtime.getURL('popup.html');
  const opening = chrome.windows.create({url, type: 'popup'});
  const tab = {id: 31, windowId: 12, url};
  open.set(tab.id, tab);
  chrome.tabs.onCreated.emit(tab);
  const popout = await opening;
  assert.notEqual(popout.id, tab.windowId);

  await chrome.windows.remove(popout.id);
  assert.deepEqual(closed, [31]);
  await chrome.windows.remove(9);
  assert.deepEqual(closed, [31, 5]);
  await assert.rejects(chrome.windows.remove(9), /No window with id: 9/);
  assert.deepEqual(nativeRemoved, []);
});
