/**
 * Whether the compact rail's extension icons and Essentials are folded away
 * (fork T-825). A per-window convenience kept in localStorage, like Mail's
 * folder rail (T-716); missing or broken storage shows them.
 */
const DOCK_FOLD_KEY = "zephium.rail.dock-fold.v1";

function read(): boolean {
  try {
    return globalThis.localStorage?.getItem(DOCK_FOLD_KEY) === "folded";
  } catch {
    return false;
  }
}

class DockFold {
  folded = $state(read());

  toggle(): void {
    this.folded = !this.folded;
    try {
      globalThis.localStorage?.setItem(DOCK_FOLD_KEY, this.folded ? "folded" : "shown");
    } catch {
      // Storage can be missing, full or blocked: the choice stays in memory.
    }
  }
}

/** The one dock fold of this window's rail. */
export const dockFold = new DockFold();
