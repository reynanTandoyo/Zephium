// Fork (T-959): closed page-translation program, see page_translate.rs.
// Placeholders (__NAME__) are replaced by Rust with numbers or JSON it serialised.
(() => {
  "use strict";
  const KEY = "__zephiumTranslateV1";
  try {
    const state = window[KEY];
    if (!state || !state.nodes) return JSON.stringify({ applied: 0 });
    let applied = 0;
    for (let i = 0; i < state.nodes.length; i += 1) {
      const node = state.nodes[i];
      if (node.isConnected && node.data === state.cur[i] && node.data !== state.orig[i]) {
        node.data = state.orig[i];
        applied += 1;
      }
    }
    delete window[KEY];
    return JSON.stringify({ applied });
  } catch (error) {
    return JSON.stringify({ applied: -1 });
  }
})()
