import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./page-windows.js', import.meta.url), 'utf8');

function page(protocol = 'chrome-extension:') {
  const calls = [];
  const record = name => (...args) => { calls.push([name, ...args]); return name; };
  const windows = {update: record('update'), get: record('get')};
  const native = windows.update;
  vm.runInContext(source, vm.createContext({chrome: {windows}, location: {protocol}, Reflect}));
  // Copied out of the page's realm, whose objects have their own prototypes.
  return {windows, native, seen: () => JSON.parse(JSON.stringify(calls))};
}

test('a page that sizes its own window is answered with the window as it stands', () => {
  const {windows, seen} = page();
  assert.equal(windows.update(7, {width: 480}), 'get');
  windows.update(7, {left: 1, top: 2, width: 3, height: 4, state: 'normal'});
  assert.deepEqual(seen(), [['get', 7], ['get', 7]]);
});

test('the callback is handed to the native call that answers', () => {
  const calls = [];
  const chrome = {windows: {update: () => {}, get: (id, callback) => { calls.push(id); callback({id}); }}};
  vm.runInContext(source, vm.createContext({chrome, location: {protocol: 'chrome-extension:'}, Reflect}));
  let answer = null;
  chrome.windows.update(7, {width: 480}, window => { answer = window.id; });
  assert.deepEqual(calls, [7]);
  assert.equal(answer, 7);
});

test('focus and attention go on without the placement', () => {
  const {windows, seen} = page();
  assert.equal(windows.update(7, {focused: true, width: 480, left: 0}), 'update');
  windows.update(7, {focused: true});
  assert.deepEqual(seen(), [['update', 7, {focused: true}], ['update', 7, {focused: true}]]);
});

test('a malformed request reaches the native call unchanged, and web pages are left alone', () => {
  const {windows, seen} = page();
  windows.update(7, null);
  windows.update(7, 'wide');
  assert.deepEqual(seen(), [['update', 7, null], ['update', 7, 'wide']]);
  const web = page('https:');
  assert.equal(web.windows.update, web.native);
});
