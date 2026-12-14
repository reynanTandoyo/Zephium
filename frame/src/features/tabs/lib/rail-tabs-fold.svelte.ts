import { remembered } from "$domain/remembered";

/**
 * Whether the compact rail's tab icons are folded away (fork T-821). The
 * choice is remembered across restarts in the native `ui.remembered` setting
 * (T-936); until it loads, or when it cannot be read, the tabs show.
 */
export const RAIL_TABS_FOLD_KEY = "zephium.rail.tabs-fold.v1";

class RailTabsFold {
  get folded(): boolean {
    return remembered.get(RAIL_TABS_FOLD_KEY) === "folded";
  }

  toggle(): void {
    remembered.set(RAIL_TABS_FOLD_KEY, this.folded ? "shown" : "folded");
  }
}

/** The one tab fold of this window's rail. */
export const railTabsFold = new RailTabsFold();
