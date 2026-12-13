/**
 * Whether the compact rail's tab icons are folded away (fork T-821). A
 * per-window convenience kept in localStorage, like Mail's folder rail
 * (T-716); missing or broken storage shows the tabs.
 */
export const RAIL_TABS_FOLD_KEY = "zephium.rail.tabs-fold.v1";

function read(): boolean {
  try {
    return globalThis.localStorage?.getItem(RAIL_TABS_FOLD_KEY) === "folded";
  } catch {
    return false;
  }
}

class RailTabsFold {
  folded = $state(read());

  toggle(): void {
    this.folded = !this.folded;
    try {
      globalThis.localStorage?.setItem(RAIL_TABS_FOLD_KEY, this.folded ? "folded" : "shown");
    } catch {
      // Storage can be missing, full or blocked: the choice stays in memory.
    }
  }
}

/** The one tab fold of this window's rail. */
export const railTabsFold = new RailTabsFold();
