// Fork (T-1190): an extension's page never moves or resizes its own window. Zephium places every
// page. WebView2 answers `chrome.windows.update` by moving the page inside the frame Zephium gave
// it: Bitwarden's popout asks for its width as it loads, and slid out of sight. The rest of the
// request (focus, attention) goes on; with nothing left, the window is answered as it stands.
(() => {
  if (location.protocol !== 'chrome-extension:') return;
  const windows = typeof chrome === 'undefined' ? null : chrome.windows;
  const update = windows?.update;
  const get = windows?.get;
  if (typeof update !== 'function' || typeof get !== 'function') return;
  const PLACEMENT = ['left', 'top', 'width', 'height', 'state'];
  windows.update = function (windowId, updateInfo, ...callback) {
    if (!updateInfo || typeof updateInfo !== 'object' || !PLACEMENT.some(key => key in updateInfo))
      return Reflect.apply(update, this, [windowId, updateInfo, ...callback]);
    const rest = {...updateInfo};
    for (const key of PLACEMENT) delete rest[key];
    return Object.keys(rest).length
      ? Reflect.apply(update, this, [windowId, rest, ...callback])
      : Reflect.apply(get, this, [windowId, ...callback]);
  };
})();
