import { mount, unmount } from "svelte";
import {
  ArrowReloadHorizontalIcon,
  BookmarkAdd01Icon,
  Cancel01Icon,
  Copy01Icon,
  Link01Icon,
  Pin02Icon,
} from "@hugeicons/core-free-icons";
import { ContextMenu } from "$shared/ui/Menu";

/**
 * Development only (T-830 probe): Ctrl+Shift+right-click anywhere in the
 * browser window opens the shared menu with a quick-action row, so a live run
 * can check that it shows over a page. Loaded only when `import.meta.env.DEV`
 * and removed again once the tab menu itself uses the shared menu.
 */
export function installMenuProbe(): () => void {
  const host = document.createElement("div");
  document.body.append(host);
  const menu = mount(ContextMenu, {
    target: host,
    props: {
      label: "Menu probe",
      actions: [
        { id: "reload", label: "Refresh", icon: ArrowReloadHorizontalIcon },
        { id: "copy", label: "Copy link", icon: Link01Icon },
        { id: "bookmark", label: "Bookmark", icon: BookmarkAdd01Icon },
        { id: "close", label: "Close", icon: Cancel01Icon, danger: true },
      ],
      entries: [
        { kind: "item", id: "duplicate", label: "Duplicate tab", icon: Copy01Icon },
        { kind: "item", id: "pin", label: "Add to Essentials", icon: Pin02Icon },
        { kind: "separator" },
        {
          kind: "submenu",
          label: "Move to Space",
          icon: Pin02Icon,
          entries: [
            { kind: "item", id: "space-1", label: "Space one" },
            { kind: "item", id: "space-2", label: "Space two" },
          ],
        },
      ],
      onselect: (id: string) => console.warn("menu probe chose", id),
    },
  });
  const onContextMenu = (event: MouseEvent) => {
    if (!event.ctrlKey || !event.shiftKey) return;
    event.preventDefault();
    event.stopPropagation();
    menu.open({ x: event.clientX, y: event.clientY });
  };
  window.addEventListener("contextmenu", onContextMenu, true);
  return () => {
    window.removeEventListener("contextmenu", onContextMenu, true);
    void unmount(menu);
    host.remove();
  };
}
