import { remembered } from "$domain/remembered";

/**
 * Whether the compact rail's extension icons and Essentials are folded away
 * (fork T-825). The choice is remembered across restarts in the native
 * `ui.remembered` setting (T-936); until it loads, or when it cannot be read,
 * they show.
 */
export const DOCK_FOLD_KEY = "zephium.rail.dock-fold.v1";

class DockFold {
  get folded(): boolean {
    return remembered.get(DOCK_FOLD_KEY) === "folded";
  }

  toggle(): void {
    remembered.set(DOCK_FOLD_KEY, this.folded ? "shown" : "folded");
  }
}

/** The one dock fold of this window's rail. */
export const dockFold = new DockFold();
