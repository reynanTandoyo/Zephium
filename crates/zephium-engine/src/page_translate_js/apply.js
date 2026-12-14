// Fork (T-959): closed page-translation program, see page_translate.rs.
// Placeholders (__NAME__) are replaced by Rust with numbers or JSON it serialised.
(() => {
  "use strict";
  const KEY = "__zephiumTranslateV1";
  try {
    const state = window[KEY];
    if (!state || !state.nodes) return JSON.stringify({ applied: -1 });
    const offset = __OFFSET__, texts = __TEXTS__;
    let applied = 0;
    for (let k = 0; k < texts.length; k += 1) {
      const i = offset + k;
      if (i >= state.nodes.length) break;
      const node = state.nodes[i];
      if (typeof texts[k] !== "string" || !node.isConnected || node.data !== state.cur[i]) continue;
      const next = state.lead[i] + texts[k] + state.trail[i];
      state.trans[i] = next;
      node.data = next;
      state.cur[i] = next;
      applied += 1;
    }
    return JSON.stringify({ applied });
  } catch (error) {
    return JSON.stringify({ applied: -1 });
  }
})()
