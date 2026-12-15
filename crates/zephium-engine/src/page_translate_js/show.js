// Fork (T-959): closed page-translation program, see page_translate.rs.
// Placeholders (__NAME__) are replaced by Rust with numbers or JSON it serialised.
(() => {
  "use strict";
  const KEY = "__zephiumTranslateV1";
  try {
    const state = window[KEY];
    if (!state || !state.nodes) return JSON.stringify({ applied: -1 });
    const translated = __TRANSLATED__;
    let applied = 0;
    for (let i = 0; i < state.nodes.length; i += 1) {
      const node = state.nodes[i];
      const target = translated && state.trans[i] !== null ? state.trans[i] : state.orig[i];
      if (!node.isConnected || node.data !== state.cur[i] || node.data === target) continue;
      node.data = target;
      state.cur[i] = target;
      applied += 1;
    }
    return JSON.stringify({ applied });
  } catch (error) {
    return JSON.stringify({ applied: -1 });
  }
})()
