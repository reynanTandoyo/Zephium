import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
import PinIcon from "@hugeicons/core-free-icons/PinIcon";
import PinOffIcon from "@hugeicons/core-free-icons/PinOffIcon";
import PuzzleIcon from "@hugeicons/core-free-icons/PuzzleIcon";
import Settings01Icon from "@hugeicons/core-free-icons/Settings01Icon";
import Tick02Icon from "@hugeicons/core-free-icons/Tick02Icon";
import ViewIcon from "@hugeicons/core-free-icons/ViewIcon";
import ViewOffSlashIcon from "@hugeicons/core-free-icons/ViewOffSlashIcon";
import {
  commands,
  type ExtensionActionView,
  type ExtensionButtonChoice,
  type ExtensionButtonMenuEntry,
  type WebExtensionView,
} from "$shared/ipc/bindings";
import { extensions, isPasswordManager } from "$domain/extensions";
import { webext } from "$domain/webext";
import * as notices from "$session/notice.svelte";
import { IS_MAC } from "$shared/platform";
import * as m from "$shared/i18n/messages";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";

/** A choice the frame's menu can make: the native ones, plus Hide and Show (DEC-151). */
export type Choice = ExtensionButtonChoice | "hide" | "show";
/** An entry as built here. Native gets only Mac entries, which have no frame-only choice. */
type ButtonMenuEntry =
  | { kind: "item"; choice: Choice; label: string; enabled: boolean; checked?: boolean | null }
  | { kind: "separator" };

/** How native names a choice made in the menu, followed by `<choice>:<install>`. */
const CHOSEN = "extension.menu=";
const CHOICES: readonly ExtensionButtonChoice[] = [
  "pin",
  "unpin",
  "options",
  "use_here",
  "manage",
  "remove",
];

// The page's host while a pinned button's menu is open (T-617). Only the
// pinned buttons pass one, so the tray's menu never offers the choice.
let menuSite: string | null = null;

/**
 * "Use on this site" for a password manager, when a page is in front, two or
 * more managers are installed and the choice is available here (Windows).
 * Disabled once it is already the manager for that site.
 */
function useHereEntries(
  extension: WebExtensionView,
  site: string | null,
): ExtensionButtonMenuEntry[] {
  if (
    site === null ||
    !isPasswordManager(extension.id) ||
    !webext.managerChoiceAvailable() ||
    webext.managerChoices().length < 2
  ) {
    return [];
  }
  const preferred = webext.preferredFor(site) === extension.id;
  return [
    {
      kind: "item",
      choice: "use_here",
      label: m.extensions_use_here(),
      enabled: !preferred,
      checked: preferred,
    },
  ];
}

/**
 * The browser's own entries for an extension's toolbar button, which follow
 * the extension's own items where the platform lists them. Every platform
 * draws this one list; native only draws it and relays the choice.
 */
function buttonMenuEntries(
  extension: WebExtensionView | null,
  roomToPin: boolean,
  site: string | null,
): ButtonMenuEntry[] {
  const manage = {
    kind: "item",
    choice: "manage",
    label: m.webext_manage(),
    enabled: extension !== null,
  } satisfies ButtonMenuEntry;
  // The action snapshot can reach the tray before the install catalog.
  if (!extension) return [manage];
  return [
    // Windows hides or shows the sidebar button; pin stays on Mac only.
    IS_MAC
      ? extension.pinned
        ? { kind: "item", choice: "unpin", label: m.webext_unpin(), enabled: true }
        : {
            kind: "item",
            choice: "pin",
            label: roomToPin ? m.webext_pin() : m.webext_pin_full(),
            enabled: roomToPin,
          }
      : {
          kind: "item",
          choice: extension.hidden ? "show" : "hide",
          label: extension.hidden ? m.webext_show() : m.webext_hide(),
          enabled: true,
        },
    ...(extension.has_options && extension.enabled
      ? [
          {
            kind: "item",
            choice: "options",
            label: m.webext_options(),
            enabled: true,
          } satisfies ExtensionButtonMenuEntry,
        ]
      : []),
    ...useHereEntries(extension, site),
    { kind: "separator" },
    manage,
    { kind: "item", choice: "remove", label: `${m.webext_remove()}…`, enabled: true },
  ];
}

/**
 * Builds the shared DOM context menu for an extension's toolbar button on
 * Windows, where the frame owns the whole menu. Sets `menuSite` so choosing
 * "Use on this site" acts on the page that was in front when the menu opened.
 */
export function buttonMenu(
  action: ExtensionActionView,
  site: string | null = null,
): { label: string; actions: MenuAction[]; entries: MenuEntry[] } | null {
  const extension = webext.byInstall(action.runtime.install_id);
  if (!extension) return null;
  menuSite = site;
  const raw = buttonMenuEntries(extension, webext.pinnedCount() < webext.MAX_PINNED, site);
  const actions: MenuAction[] = [];
  const entries: MenuEntry[] = [];
  for (const entry of raw) {
    if (entry.kind !== "item") continue;
    const disabled = !entry.enabled;
    switch (entry.choice) {
      case "pin":
        actions.push({ id: "pin", label: entry.label, icon: PinIcon, disabled });
        break;
      case "unpin":
        actions.push({ id: "unpin", label: entry.label, icon: PinOffIcon, disabled });
        break;
      case "hide":
        actions.push({ id: "hide", label: entry.label, icon: ViewOffSlashIcon, disabled });
        break;
      case "show":
        actions.push({ id: "show", label: entry.label, icon: ViewIcon, disabled });
        break;
      case "options":
        actions.push({ id: "options", label: entry.label, icon: Settings01Icon, disabled });
        break;
      case "remove":
        actions.push({
          id: "remove",
          label: entry.label,
          icon: Delete02Icon,
          danger: true,
          disabled,
        });
        break;
      case "use_here":
        entries.push({
          kind: "item",
          id: "use_here",
          label: entry.label,
          icon: Tick02Icon,
          checked: Boolean(entry.checked),
          disabled,
        });
        break;
      case "manage":
        entries.push({
          kind: "item",
          id: "manage",
          label: entry.label,
          icon: PuzzleIcon,
          disabled,
        });
        break;
    }
  }
  return {
    label: action.label || extension.name || m.webext_action(),
    actions,
    entries,
  };
}

/**
 * A right click on an extension's toolbar button, pinned or in the tray. `site`
 * is the host of the page in front, given by the pinned buttons only.
 */
export function openButtonMenu(
  profileId: string,
  action: ExtensionActionView,
  anchor: DOMRect,
  site: string | null = null,
): void {
  const install = action.runtime.install_id;
  const extension = webext.byInstall(install);
  if (!extension && !IS_MAC) return;
  menuSite = site;
  const entries = buttonMenuEntries(extension, webext.pinnedCount() < webext.MAX_PINNED, site);
  // Only the Mac entries reach native: its list never has a frame-only choice.
  // Callers open this menu on Mac only; Windows builds its own with buttonMenu.
  const native = entries as ExtensionButtonMenuEntry[];
  // WebKit adds the extension's own `contexts: ["action"]` items.
  if (IS_MAC) {
    extensions.menu(profileId, action, anchor, native);
    return;
  }
  void commands
    .extensionButtonMenuPopup(install, native, anchor.left, anchor.bottom)
    .catch(() => {});
}

/** The choice a native menu relayed, or null when `command` is not one. */
export function buttonMenuChoice(
  command: string,
): { choice: ExtensionButtonChoice; install: string } | null {
  if (!command.startsWith(CHOSEN)) return null;
  const rest = command.slice(CHOSEN.length);
  const split = rest.indexOf(":");
  if (split <= 0) return null;
  const choice = CHOICES.find((known) => known === rest.slice(0, split));
  const install = rest.slice(split + 1);
  return choice && install ? { choice, install } : null;
}

/**
 * Acts on a choice from an extension's button menu. An extension gone since
 * the menu opened is left alone.
 */
export function actOnButtonChoice(
  choice: Choice,
  install: string,
  openExtensions: () => void,
): void {
  const extension = webext.byInstall(install);
  if (!extension) return;
  switch (choice) {
    case "pin":
    case "unpin":
      void webext.setPinned(extension.id, choice === "pin");
      break;
    case "hide":
      // The notice offers Undo: the sidebar button comes back at once.
      void webext.setHidden(extension.id, true);
      notices.show(m.webext_hidden_notice(), "extension", {
        label: m.notice_undo(),
        run: () => void webext.setHidden(extension.id, false),
      });
      break;
    case "show":
      void webext.setHidden(extension.id, false);
      break;
    case "options":
      void webext.openOptions(extension.id);
      break;
    case "use_here":
      if (menuSite !== null) void webext.setPreferred(menuSite, extension.id);
      break;
    case "manage":
      openExtensions();
      break;
    case "remove":
      // Its row on the Extensions page asks to confirm, as there.
      webext.requestRemoval(extension.id);
      openExtensions();
      break;
  }
}

/**
 * Acts on a choice relayed from a native extension button menu. Returns
 * whether `command` was one.
 */
export function chooseFromButtonMenu(command: string, openExtensions: () => void): boolean {
  const chosen = buttonMenuChoice(command);
  if (!chosen) return false;
  actOnButtonChoice(chosen.choice, chosen.install, openExtensions);
  return true;
}
