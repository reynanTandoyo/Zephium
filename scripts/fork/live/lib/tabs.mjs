// Finds the tab a check opened, and never one of the person's own (LES-035, T-1627).

const nap = (ms) => new Promise((done) => setTimeout(done, ms));

const originOf = (url) => {
  try {
    return new URL(url).origin;
  } catch {
    return null;
  }
};

/**
 * The first tab that is not in `before` and shows the site of `url`. Right after a
 * start the sidebar fills late, so a tab that is merely new to the list may be the person's.
 */
export function newTabOf(tabs, before, url) {
  const origin = originOf(url);
  if (!origin || origin === "null") return undefined;
  return tabs.find((tab) => !before.has(tab.id) && originOf(tab.url) === origin);
}

/** The ids of all open tabs, once the sidebar has shown the same ones for a second. */
export async function settledTabIds(list, { stepMs = 250, steps = 4, limitMs = 10_000 } = {}) {
  let last = null;
  let same = 0;
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(stepMs)) {
    const ids = (await list()).map((tab) => tab.id);
    const key = ids.join();
    same = key === last ? same + 1 : 0;
    last = key;
    if (ids.length && same >= steps) return new Set(ids);
  }
  throw new Error("the tabs in the sidebar did not settle");
}
