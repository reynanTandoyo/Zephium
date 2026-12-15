// Fork (T-958): keyboard link hints. Run on demand in the page's main world;
// it leaves nothing behind once it ends. Letters appear on the links and
// buttons in view, typing them clicks one (Shift opens a link in a new
// background tab), Escape or anything else ends it. Running it again while
// hints are showing ends them.
(function () {
  "use strict";
  var KEY = Symbol.for("zephium.linkHints");
  if (window[KEY]) {
    window[KEY]();
    return;
  }
  var ALPHABET = "asdfghjklqwertyuiopzxcvbnm";
  var SELECTOR =
    'a[href],button,input:not([type="hidden"]),select,textarea,summary,[role="button"],[role="link"],[role="tab"],[role="menuitem"],[role="checkbox"],[role="switch"],[onclick],[contenteditable=""],[contenteditable="true"],[tabindex]:not([tabindex="-1"])';
  var MAX = 676;
  var host = null;
  var items = [];
  var typed = "";
  var length = 1;
  var done = false;

  function visible(el) {
    var rect = el.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4) return null;
    if (rect.bottom < 0 || rect.right < 0 || rect.top > innerHeight || rect.left > innerWidth)
      return null;
    var style = getComputedStyle(el);
    if (style.visibility !== "visible" || style.display === "none" || style.opacity === "0")
      return null;
    var x = Math.min(Math.max(rect.left + Math.min(rect.width / 2, 12), 0), innerWidth - 1);
    var y = Math.min(Math.max(rect.top + Math.min(rect.height / 2, 8), 0), innerHeight - 1);
    var top = document.elementFromPoint(x, y);
    if (!top || !(top === el || el.contains(top) || top.contains(el))) return null;
    return rect;
  }

  function collect() {
    var found = [];
    var nodes = document.querySelectorAll(SELECTOR);
    for (var i = 0; i < nodes.length && found.length < MAX; i++) {
      var el = nodes[i];
      if (el.disabled) continue;
      var rect = visible(el);
      if (rect) found.push({ el: el, rect: rect, code: "", label: null });
    }
    return found;
  }

  function assign() {
    var base = ALPHABET.length;
    length = 1;
    while (Math.pow(base, length) < items.length) length++;
    for (var i = 0; i < items.length; i++) {
      var n = i;
      var code = "";
      for (var d = 0; d < length; d++) {
        code = ALPHABET.charAt(n % base) + code;
        n = Math.floor(n / base);
      }
      items[i].code = code;
    }
  }

  function draw() {
    host = document.createElement("div");
    host.setAttribute("style", "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none");
    var root = host.attachShadow({ mode: "closed" });
    var style = document.createElement("style");
    style.textContent =
      "span{position:fixed;box-sizing:border-box;padding:1px 4px;border-radius:3px;border:1px solid #b58900;background:#ffd54a;color:#1b1b1b;font:700 11px/14px ui-monospace,Consolas,monospace;text-transform:uppercase;box-shadow:0 1px 3px rgba(0,0,0,.35)}span i{font-style:normal;color:#a33}span[hidden]{display:none}";
    root.appendChild(style);
    for (var i = 0; i < items.length; i++) {
      var label = document.createElement("span");
      label.style.left = Math.max(0, Math.min(items[i].rect.left, innerWidth - 24)) + "px";
      label.style.top = Math.max(0, Math.min(items[i].rect.top, innerHeight - 16)) + "px";
      label.textContent = items[i].code;
      items[i].label = label;
      root.appendChild(label);
    }
    (document.documentElement || document.body).appendChild(host);
  }

  function repaint() {
    for (var i = 0; i < items.length; i++) {
      var item = items[i];
      var match = item.code.indexOf(typed) === 0;
      item.label.hidden = !match;
      if (match && typed) {
        item.label.textContent = "";
        var typedPart = document.createElement("i");
        typedPart.textContent = typed;
        item.label.appendChild(typedPart);
        item.label.appendChild(document.createTextNode(item.code.slice(typed.length)));
      }
    }
  }

  function stop() {
    if (done) return;
    done = true;
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("keyup", swallow, true);
    window.removeEventListener("scroll", stop, true);
    window.removeEventListener("resize", stop, true);
    window.removeEventListener("blur", stop, true);
    window.removeEventListener("pagehide", stop, true);
    if (host && host.parentNode) host.parentNode.removeChild(host);
    host = null;
    items = [];
    try {
      delete window[KEY];
    } catch (e) {
      window[KEY] = undefined;
    }
  }

  var TEXTUAL = /^(button|submit|reset|checkbox|radio|file|image|color|range)$/;
  function activate(el, background) {
    var tag = el.tagName;
    if (tag === "SELECT" || tag === "TEXTAREA" || el.isContentEditable) {
      el.focus();
      return;
    }
    if (tag === "INPUT" && !TEXTUAL.test(el.type)) {
      el.focus();
      return;
    }
    if (background && tag === "A" && el.href) {
      var mac = /Mac|iPhone|iPad/.test(navigator.platform || "");
      el.dispatchEvent(
        new MouseEvent("click", {
          bubbles: true,
          cancelable: true,
          view: window,
          button: 0,
          ctrlKey: !mac,
          metaKey: mac,
        })
      );
      return;
    }
    el.click();
  }

  function swallow(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
  }

  function onKey(event) {
    var key = event.key;
    if (key === "Shift" || key === "Control" || key === "Alt" || key === "Meta") return;
    if (event.ctrlKey || event.altKey || event.metaKey) {
      stop();
      return;
    }
    if (key === "Escape") {
      swallow(event);
      stop();
      return;
    }
    if (key === "Backspace") {
      swallow(event);
      typed = typed.slice(0, -1);
      repaint();
      return;
    }
    if (key.length === 1 && ALPHABET.indexOf(key.toLowerCase()) >= 0) {
      swallow(event);
      typed += key.toLowerCase();
      var matches = items.filter(function (item) {
        return item.code.indexOf(typed) === 0;
      });
      if (matches.length === 0) {
        stop();
        return;
      }
      if (typed.length === length) {
        var target = matches[0].el;
        var background = event.shiftKey;
        stop();
        activate(target, background);
        return;
      }
      repaint();
      return;
    }
    stop();
  }

  items = collect();
  if (items.length === 0) return;
  assign();
  draw();
  window[KEY] = stop;
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", swallow, true);
  window.addEventListener("scroll", stop, true);
  window.addEventListener("resize", stop, true);
  window.addEventListener("blur", stop, true);
  window.addEventListener("pagehide", stop, true);
})();
