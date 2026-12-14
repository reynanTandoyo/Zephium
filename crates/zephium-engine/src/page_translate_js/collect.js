// Fork (T-959): closed page-translation program, see page_translate.rs.
// Placeholders (__NAME__) are replaced by Rust with numbers or JSON it serialised.
(() => {
  "use strict";
  const KEY = "__zephiumTranslateV1";
  const MAX_SEG = __MAX_SEG__, MAX_BYTES = __MAX_BYTES__, MAX_UNITS = __MAX_UNITS__;
  try {
    const doc = document;
    const old = window[KEY];
    if (old && old.nodes) {
      for (let i = 0; i < old.nodes.length; i += 1) {
        const node = old.nodes[i];
        if (node.isConnected && node.data === old.cur[i]) node.data = old.orig[i];
      }
    }
    const SKIP = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "TEXTAREA", "INPUT", "SELECT", "OPTION",
      "CODE", "PRE", "KBD", "SAMP", "VAR", "SVG", "CANVAS", "IFRAME", "OBJECT", "EMBED", "MATH", "HEAD", "TITLE"]);
    const memo = new Map();
    const allowed = (el) => {
      if (el === null || el === undefined) return true;
      const known = memo.get(el);
      if (known !== undefined) return known;
      let ok = !SKIP.has(String(el.tagName).toUpperCase());
      if (ok && (el.translate === false || el.isContentEditable === true ||
        (el.classList && el.classList.contains("notranslate")) || el.hidden === true)) ok = false;
      if (ok && el.getAttribute && el.getAttribute("aria-hidden") === "true") ok = false;
      if (ok) ok = allowed(el.parentElement);
      memo.set(el, ok);
      return ok;
    };
    const shown = new Map();
    const visible = (el) => {
      const known = shown.get(el);
      if (known !== undefined) return known;
      let ok = true;
      if (typeof el.checkVisibility === "function") ok = el.checkVisibility({ visibilityProperty: true });
      else ok = el.getClientRects().length > 0;
      shown.set(el, ok);
      return ok;
    };
    const bytes = (text) => {
      let n = 0;
      for (let i = 0; i < text.length; i += 1) {
        const c = text.charCodeAt(i);
        if (c < 0x80) n += 1; else if (c < 0x800) n += 2;
        else if (c >= 0xd800 && c <= 0xdbff) { n += 4; i += 1; } else n += 3;
      }
      return n;
    };
    const root = doc.body;
    const nodes = [], orig = [], lead = [], trail = [], texts = [];
    let total = 0, more = false;
    if (root) {
      const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
        const data = node.data;
        if (data.length === 0 || data.length > MAX_UNITS + 400) continue;
        const core = data.trim();
        if (core.length === 0 || core.length > MAX_UNITS || !/\p{L}/u.test(core)) continue;
        const parent = node.parentElement;
        if (parent === null || !allowed(parent) || !visible(parent)) continue;
        const size = bytes(core);
        if (nodes.length >= MAX_SEG || total + size > MAX_BYTES) { more = true; break; }
        const start = data.length - data.trimStart().length;
        const end = data.length - data.trimEnd().length;
        nodes.push(node); orig.push(data); texts.push(core);
        lead.push(data.slice(0, start)); trail.push(end > 0 ? data.slice(data.length - end) : "");
        total += size;
      }
    }
    Object.defineProperty(window, KEY, {
      value: { nodes, orig, lead, trail, cur: orig.slice(), trans: new Array(nodes.length).fill(null) },
      configurable: true, writable: true, enumerable: false,
    });
    const lang = String(doc.documentElement.getAttribute("lang") || "").slice(0, 35);
    return JSON.stringify({ v: 1, lang, n: texts.length, texts, more });
  } catch (error) {
    return JSON.stringify({ v: 0 });
  }
})()
