import { commands } from "$shared/ipc/bindings";
import { setMenuFloat } from "$shared/ui/Menu/float";

/**
 * Tells native where the frame's open context menu stands, so the chrome can
 * come over a page for it. Installed by the browser window only.
 */
export function installMenuFloat(): () => void {
  return setMenuFloat((rects) => void commands.chromeMenuFloat(rects).catch(() => {}));
}
