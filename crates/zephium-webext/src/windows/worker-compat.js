// WebView2 creates native tabs but may omit the tabs.create result. Keep native
// ownership and events; match URLs first, then FIFO when URLs are unavailable.
(() => {
  // The worker's `chrome` global can be replaced later (Proton Pass does);
  // keep the native objects seen at load time.
  const tabs = chrome.tabs;
  const runtime = chrome.runtime;
  if (!tabs?.create || !tabs.onCreated || !runtime) return;
  const create = tabs.create;
  const pending = [];
  const normalize = value => {
    if (typeof value !== 'string' || !value) return null;
    try { return new URL(value, runtime.getURL('/')).href; } catch { return null; }
  };
  const onCreated = tab => {
    if (!Number.isInteger(tab?.id)) return;
    const url = normalize(tab.pendingUrl || tab.url);
    const candidates = pending.filter(request => !request.tab);
    // A known mismatch may be a user-created tab: never return it merely
    // because it arrived first. FIFO is only for indistinguishable events.
    const request = (url && candidates.find(request => request.url === url)) ||
      candidates.find(request => !url || !request.url);
    if (request) {
      request.tab = tab;
      request.finish();
    }
  };
  tabs.create = function (properties, callback) {
    const promise = new Promise((resolve, reject) => {
      const request = {url: normalize(properties?.url), tab: null, nativeDone: false, finish: null};
      const remove = () => {
        clearTimeout(timer);
        const index = pending.indexOf(request);
        if (index !== -1) pending.splice(index, 1);
        if (!pending.length) tabs.onCreated.removeListener(onCreated);
      };
      request.finish = () => {
        if (!request.nativeDone || !request.tab) return;
        remove(); resolve(request.tab);
      };
      const timer = setTimeout(() => { remove(); reject(new Error('Native tab creation timed out')); }, 15000);
      if (!pending.length) tabs.onCreated.addListener(onCreated);
      pending.push(request);
      try {
        Reflect.apply(create, this, [properties, tab => {
          const error = runtime.lastError;
          if (error) { remove(); reject(new Error(error.message)); return; }
          request.nativeDone = true;
          if (Number.isInteger(tab?.id)) request.tab = tab;
          request.finish();
        }]);
      } catch (error) { remove(); reject(error); }
    });
    if (typeof callback !== 'function') return promise;
    promise.then(callback, error => {
      // Match the callback API's synchronous lastError lifetime.
      const descriptor = Object.getOwnPropertyDescriptor(runtime, 'lastError');
      try {
        Object.defineProperty(runtime, 'lastError', {configurable: true, value: {message: error.message}});
        callback();
      } finally {
        if (descriptor) Object.defineProperty(runtime, 'lastError', descriptor);
        else delete runtime.lastError;
      }
    });
  };
})();

// Fork (T-769): WebView2 answers `windows.create` with no usable Window. On
// Windows Zephium opens an extension page asked for in a new window as an
// ordinary tab (T-650), and the native result is undefined or an error, so a
// password manager's passkey popout (Bitwarden reads `.id` to follow it) lost
// its session before the page could connect. Resolve with a window for the tab
// this request opened, matched by its exact URL; never by arrival order.
//
// Fork (T-796): that window is the popout's own, as in Chrome. It has an id no
// real window has, holds only that tab, and closing the tab removes it:
// `windows.onRemoved` fires for it, which is how Bitwarden learns the person
// closed its passkey popout and ends the site's request. `windows.get`,
// `getAll`, `getCurrent`, `getLastFocused`, `update` and `remove` answer for
// it through its tab, and `tabs.get`/`tabs.query` report the tab in it. Real
// windows and every other tab keep their native answers.
(() => {
  const windows = chrome.windows;
  const tabs = chrome.tabs;
  const runtime = chrome.runtime;
  if (!windows?.create || !tabs?.onCreated || !tabs.onUpdated || !runtime) return;
  const create = windows.create;
  // Long enough for a new tab's controller to start, short enough that a
  // caller whose window never appears still gets the native answer.
  const WAIT_MS = 8000;
  // A matched tab whose native callback never arrives still settles.
  const GRACE_MS = 1000;
  const pending = [];
  const normalize = value => {
    if (typeof value !== 'string' || !value) return null;
    try { return new URL(value, runtime.getURL('/')).href; } catch { return null; }
  };
  const withoutFragment = href => href.split('#')[0];
  const requestedUrl = properties => {
    const url = properties?.url;
    return normalize(Array.isArray(url) ? (url.length === 1 ? url[0] : null) : url);
  };
  const match = (tab, url) => {
    if (!url || !Number.isInteger(tab?.id) || !Number.isInteger(tab.windowId)) return;
    const candidates = pending.filter(request => !request.tab);
    const request = candidates.find(request => request.url === url) ||
      candidates.find(request => withoutFragment(request.url) === withoutFragment(url));
    if (request) {
      request.tab = tab;
      request.matched();
    }
  };
  const onCreated = tab => match(tab, normalize(tab?.pendingUrl || tab?.url));
  const onUpdated = (tabId, change, tab) => {
    if (typeof change?.url === 'string' && tab?.id === tabId) match(tab, normalize(change.url));
  };
  // Native callback form, settled as a promise; lastError becomes a rejection.
  const invoke = (method, self, args) => new Promise((resolve, reject) => {
    try {
      Reflect.apply(method, self, [...args, value => {
        const error = runtime.lastError;
        if (error) reject(new Error(error.message));
        else resolve(value);
      }]);
    } catch (error) {
      reject(error);
    }
  });
  // Answers in the caller's form: the promise, or the callback with lastError
  // set only while it runs, as the callback API does.
  const answer = (promise, callback) => {
    if (typeof callback !== 'function') return promise;
    promise.then(value => callback(value), error => {
      const descriptor = Object.getOwnPropertyDescriptor(runtime, 'lastError');
      try {
        Object.defineProperty(runtime, 'lastError', {configurable: true, value: {message: error.message}});
        callback();
      } finally {
        if (descriptor) Object.defineProperty(runtime, 'lastError', descriptor);
        else delete runtime.lastError;
      }
    });
  };
  // `fn(info?, callback?)` with the info left out.
  const split = (info, callback) =>
    typeof info === 'function' && callback === undefined ? [undefined, info] : [info, callback];

  // The popout windows (T-796). Chromium counts window ids up from 1, so ids
  // from here never meet a real one, and stay positive and 32-bit like one.
  const FIRST_POPOUT_ID = 2000000000;
  const {onRemoved: tabRemovedEvent, get: getTab, query: queryTabs, remove: removeTab, update: updateTab} = tabs;
  const {addListener: addRemoved, removeListener: removeRemoved, hasListener: hasRemoved} = tabRemovedEvent || {};
  const {onRemoved: windowRemovedEvent, onFocusChanged: focusChangedEvent} = windows;
  const {get: getWindow, getAll: getAllWindows, getCurrent, getLastFocused, update: updateWindow,
    remove: removeWindow} = windows;
  const popouts = typeof addRemoved === 'function' && typeof removeRemoved === 'function' &&
    typeof getTab === 'function' && typeof removeTab === 'function' &&
    typeof windowRemovedEvent?.addListener === 'function'
    ? new Map() : null;
  let nextPopoutId = FIRST_POPOUT_ID;
  const popoutOfTab = tabId => {
    for (const popout of popouts?.values() || []) if (popout.tabId === tabId) return popout;
    return null;
  };
  const open = id => {
    const popout = popouts?.get(id);
    return popout && !popout.closing ? popout : null;
  };
  // The tab as it stands in its popout: alone there.
  const inPopout = (tab, popout) => ({...tab, windowId: popout.id, index: 0});
  const relabel = tab => {
    const popout = Number.isInteger(tab?.id) ? popoutOfTab(tab.id) : null;
    return popout ? inPopout(tab, popout) : tab;
  };
  const windowOf = (popout, tab, populate, focused = tab.active === true) => {
    const window = {id: popout.id, focused, incognito: tab.incognito === true, alwaysOnTop: false,
      state: 'normal', type: popout.type};
    if (populate) window.tabs = [inPopout(tab, popout)];
    return window;
  };
  const describe = (popout, getInfo) => invoke(getTab, tabs, [popout.tabId]).then(
    tab => windowOf(popout, tab, getInfo?.populate === true),
    () => { throw new Error(`No window with id: ${popout.id}.`); });
  // The extension's own listeners for the window events this layer fires,
  // with their window type filters; native listeners stay registered, so
  // real windows still reach them.
  const listenersOf = event => {
    const listeners = new Map();
    if (!popouts || typeof event?.addListener !== 'function') return listeners;
    const add = event.addListener, remove = event.removeListener;
    event.addListener = function (listener, filter) {
      Reflect.apply(add, this, [...arguments]);
      if (typeof listener === 'function')
        listeners.set(listener, Array.isArray(filter?.windowTypes) ? filter.windowTypes : null);
    };
    event.removeListener = function (listener) {
      if (typeof remove === 'function') Reflect.apply(remove, this, [...arguments]);
      listeners.delete(listener);
    };
    return listeners;
  };
  const windowRemovedListeners = listenersOf(windowRemovedEvent);
  const focusChangedListeners = listenersOf(focusChangedEvent);
  const fire = (listeners, type, windowId) => {
    for (const [listener, types] of [...listeners]) {
      if (types && !types.includes(type)) continue;
      try { Promise.resolve(listener(windowId)).catch(() => {}); } catch { /* Other listeners still run. */ }
    }
  };
  const close = popout => {
    if (popouts.get(popout.id) !== popout) return;
    popouts.delete(popout.id);
    if (!popouts.size) Reflect.apply(removeRemoved, tabRemovedEvent, [tabRemoved]);
    fire(windowRemovedListeners, popout.type, popout.id);
    // Focus goes back to the window the popout was opened over.
    fire(focusChangedListeners, 'normal', popout.windowId);
  };
  const tabRemoved = tabId => {
    const popout = popoutOfTab(tabId);
    if (!popout || popout.closing) return;
    popout.closing = true;
    // After every tabs.onRemoved listener has seen the tab leave its popout.
    setTimeout(() => close(popout), 0);
  };
  const adopt = (tab, properties) => {
    const type = properties?.type === 'popup' || properties?.type === 'panel' ? 'popup' : 'normal';
    const popout = {id: nextPopoutId++, tabId: tab.id, windowId: tab.windowId, type, closing: false};
    if (!popouts.size) Reflect.apply(addRemoved, tabRemovedEvent, [tabRemoved]);
    popouts.set(popout.id, popout);
    // The tab may have closed before its window was answered.
    invoke(getTab, tabs, [tab.id]).catch(() => tabRemoved(tab.id));
    return windowOf(popout, tab, true, properties?.focused !== false);
  };
  // A Shell tab answered the request: its window, or (without the events to
  // follow it) the window the tab stands in.
  const windowFor = (tab, properties) => popouts ? adopt(tab, properties) : {
    id: tab.windowId, focused: properties?.focused !== false, incognito: tab.incognito === true,
    alwaysOnTop: false, state: 'normal', type: 'normal', tabs: [tab]
  };

  windows.create = function (properties, callback) {
    [properties, callback] = split(properties, callback);
    const url = requestedUrl(properties);
    if (!url) return Reflect.apply(create, this, typeof callback === 'function' ? [properties, callback] : [properties]);
    const promise = new Promise((resolve, reject) => {
      const request = {url, tab: null, native: undefined, nativeDone: false, error: null, matched: null};
      let settled = false, grace = null;
      const remove = () => {
        clearTimeout(timer);
        if (grace !== null) clearTimeout(grace);
        const index = pending.indexOf(request);
        if (index !== -1) pending.splice(index, 1);
        if (!pending.length) {
          tabs.onCreated.removeListener(onCreated);
          tabs.onUpdated.removeListener(onUpdated);
        }
      };
      const settle = () => {
        if (settled) return;
        settled = true;
        remove();
        if (request.tab) resolve(windowFor(request.tab, properties));
        else if (request.error) reject(request.error);
        else resolve(request.native);
      };
      request.matched = () => {
        if (request.nativeDone) settle();
        else if (grace === null) grace = setTimeout(() => settle(), GRACE_MS);
      };
      const timer = setTimeout(settle, WAIT_MS);
      if (!pending.length) {
        tabs.onCreated.addListener(onCreated);
        tabs.onUpdated.addListener(onUpdated);
      }
      pending.push(request);
      try {
        Reflect.apply(create, this, [properties, created => {
          const error = runtime.lastError;
          request.nativeDone = true;
          if (error) request.error = new Error(error.message);
          else request.native = created;
          // A real Window wins; otherwise wait for the tab it opened.
          if (!error && Number.isInteger(created?.id)) {
            request.tab = null;
            settle();
          } else if (request.tab) {
            settle();
          }
        }]);
      } catch (error) {
        settled = true;
        remove();
        reject(error);
      }
    });
    return answer(promise, callback);
  };
  if (!popouts) return;

  windows.get = function (windowId, getInfo, callback) {
    const popout = open(windowId);
    if (!popout) return Reflect.apply(getWindow, this, [...arguments]);
    [getInfo, callback] = split(getInfo, callback);
    return answer(describe(popout, getInfo), callback);
  };
  if (typeof getAllWindows === 'function') windows.getAll = function (getInfo, callback) {
    if (!popouts.size) return Reflect.apply(getAllWindows, this, [...arguments]);
    [getInfo, callback] = split(getInfo, callback);
    const types = Array.isArray(getInfo?.windowTypes) ? getInfo.windowTypes : null;
    const listed = invoke(getAllWindows, windows, getInfo === undefined ? [] : [getInfo]).then(async list => {
      const hidden = new Set([...popouts.values()].map(popout => popout.tabId));
      const native = (Array.isArray(list) ? list : []).map(window => Array.isArray(window?.tabs)
        ? {...window, tabs: window.tabs.filter(tab => !hidden.has(tab?.id))} : window);
      for (const popout of [...popouts.values()]) {
        if (popout.closing || (types && !types.includes(popout.type))) continue;
        try { native.push(await describe(popout, getInfo)); } catch { /* Its tab just closed. */ }
      }
      return native;
    });
    return answer(listed, callback);
  };
  // The current window is the popout while its tab is the one showing.
  const current = method => function (getInfo, callback) {
    if (!popouts.size) return Reflect.apply(method, this, [...arguments]);
    [getInfo, callback] = split(getInfo, callback);
    const found = invoke(method, windows, getInfo === undefined ? [] : [getInfo]).then(async window => {
      if (!Number.isInteger(window?.id) || typeof queryTabs !== 'function') return window;
      const shown = await invoke(queryTabs, tabs, [{active: true, windowId: window.id}]).catch(() => null);
      const active = Array.isArray(shown) ? shown[0] : null;
      const popout = Number.isInteger(active?.id) ? popoutOfTab(active.id) : null;
      return popout && !popout.closing ? windowOf(popout, active, getInfo?.populate === true) : window;
    });
    return answer(found, callback);
  };
  if (typeof getCurrent === 'function') windows.getCurrent = current(getCurrent);
  if (typeof getLastFocused === 'function') windows.getLastFocused = current(getLastFocused);
  windows.update = function (windowId, updateInfo, callback) {
    const popout = open(windowId);
    if (!popout) return Reflect.apply(updateWindow, this, [...arguments]);
    // A tab has no bounds or state of its own; only focus carries over.
    const focus = updateInfo?.focused === true && typeof updateTab === 'function'
      ? invoke(updateTab, tabs, [popout.tabId, {active: true}]) : Promise.resolve();
    return answer(focus.then(() => describe(popout)), callback);
  };
  windows.remove = function (windowId, callback) {
    const popout = open(windowId);
    if (!popout) return Reflect.apply(removeWindow, this, [...arguments]);
    const removed = invoke(removeTab, tabs, [popout.tabId]).then(() => undefined,
      () => { throw new Error(`No window with id: ${windowId}.`); });
    return answer(removed, callback);
  };
  tabs.get = function (tabId, callback) {
    if (!popouts.size) return Reflect.apply(getTab, this, [...arguments]);
    return answer(invoke(getTab, tabs, [tabId]).then(relabel), callback);
  };
  if (typeof queryTabs === 'function') tabs.query = function (queryInfo, callback) {
    if (!popouts.size) return Reflect.apply(queryTabs, this, [...arguments]);
    // A popout's tabs are asked for in the window the tab really stands in.
    const popout = open(queryInfo?.windowId);
    const info = popout ? {...queryInfo, windowId: popout.windowId} : queryInfo;
    const found = invoke(queryTabs, tabs, [info]).then(list => (Array.isArray(list) ? list : [])
      .filter(tab => !popout || tab?.id === popout.tabId).map(relabel));
    return answer(found, callback);
  };
  // The tab's removal names the popout as its window, which closes with it.
  const wrappers = new Map();
  const wrapperOf = listener => {
    let wrapper = wrappers.get(listener);
    if (!wrapper) {
      wrapper = function (tabId, removeInfo, ...rest) {
        const popout = popoutOfTab(tabId);
        const info = popout && removeInfo && typeof removeInfo === 'object'
          ? {...removeInfo, windowId: popout.id, isWindowClosing: true} : removeInfo;
        return Reflect.apply(listener, this, [tabId, info, ...rest]);
      };
      wrappers.set(listener, wrapper);
    }
    return wrapper;
  };
  tabRemovedEvent.addListener = function (listener, ...rest) {
    return Reflect.apply(addRemoved, this, [typeof listener === 'function' ? wrapperOf(listener) : listener, ...rest]);
  };
  tabRemovedEvent.removeListener = function (listener) {
    const wrapper = wrappers.get(listener);
    wrappers.delete(listener);
    return Reflect.apply(removeRemoved, this, [wrapper || listener]);
  };
  if (typeof hasRemoved === 'function') tabRemovedEvent.hasListener = function (listener) {
    return Reflect.apply(hasRemoved, this, [wrappers.get(listener) || listener]);
  };
})();

// The host relays an explicit toolbar click through our own extension page.
// Native listeners stay registered so any future native action route still works.
(() => {
  const {action, tabs, runtime} = chrome;
  const event = action?.onClicked;
  if (!event || !runtime) return;
  const listeners = new Set();
  const add = event.addListener, remove = event.removeListener;
  event.addListener = function (listener) {
    Reflect.apply(add, this, [listener]); listeners.add(listener);
  };
  event.removeListener = function (listener) {
    Reflect.apply(remove, this, [listener]); listeners.delete(listener);
  };
  runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== runtime.id ||
        sender.url !== runtime.getURL('zephium-windows-host/host.html') ||
        message?.__zephiumActionClick !== true || !Number.isInteger(message.tabId)) return;
    (async () => {
      const tab = await tabs.get(message.tabId);
      if (!await action.isEnabled(tab.id) || await action.getPopup({tabId: tab.id}))
        throw new Error('Action changed before click');
      for (const listener of [...listeners]) {
        try { Promise.resolve(listener(tab)).catch(() => {}); } catch { /* Other listeners still run. */ }
      }
      return {dispatched: true};
    })().then(reply, error => reply({error: String(error)}));
    return true;
  });
})();
