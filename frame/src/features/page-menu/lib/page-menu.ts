import {
  ArrowLeft02Icon,
  ArrowRight02Icon,
  ArrowTurnBackwardIcon,
  ArrowTurnForwardIcon,
  BookmarkAdd01Icon,
  BookOpen01Icon,
  Camera01Icon,
  ClipboardPasteIcon,
  Copy01Icon,
  Download01Icon,
  FloppyDiskIcon,
  Image01Icon,
  InspectCodeIcon,
  LanguageSquareIcon,
  Link01Icon,
  PictureInPictureOnIcon,
  PlusSignSquareIcon,
  PrinterIcon,
  PuzzleIcon,
  QrCodeIcon,
  Refresh01Icon,
  RepeatIcon,
  Scissor01Icon,
  SourceCodeIcon,
  SquareArrowUpRightIcon,
  TextSelectionIcon,
  ViewIcon,
} from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/svelte";
import * as m from "$shared/i18n/messages";
import type { PageMenuRowV1 } from "$shared/ipc/bindings";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";

/** The runtime's own row names and the ids of Zephium's commands. */
const ICONS: Record<string, IconSvgElement> = {
  back: ArrowLeft02Icon,
  forward: ArrowRight02Icon,
  "nav.forward": ArrowRight02Icon,
  reload: Refresh01Icon,
  undo: ArrowTurnBackwardIcon,
  redo: ArrowTurnForwardIcon,
  cut: Scissor01Icon,
  copy: Copy01Icon,
  paste: ClipboardPasteIcon,
  pasteAndMatchStyle: ClipboardPasteIcon,
  selectAll: TextSelectionIcon,
  copyLink: Link01Icon,
  copyLinkLocation: Link01Icon,
  copyImage: Image01Icon,
  copyImageLocation: Link01Icon,
  saveLinkAs: Download01Icon,
  saveImageAs: Download01Icon,
  saveVideoAs: Download01Icon,
  saveAudioAs: Download01Icon,
  saveMediaAs: Download01Icon,
  openLinkInNewTab: PlusSignSquareIcon,
  openImageInNewTab: PlusSignSquareIcon,
  openLinkInNewWindow: SquareArrowUpRightIcon,
  openImageInNewWindow: SquareArrowUpRightIcon,
  loop: RepeatIcon,
  pictureInPciture: PictureInPictureOnIcon,
  pictureInPicture: PictureInPictureOnIcon,
  inspectElement: InspectCodeIcon,
  glance: ViewIcon,
  "page.save": FloppyDiskIcon,
  "page.print": PrinterIcon,
  "page.reader": BookOpen01Icon,
  "page.translate": LanguageSquareIcon,
  "page.screenshot": Camera01Icon,
  "page.qr": QrCodeIcon,
  "page.viewSource": SourceCodeIcon,
};

/** Rows that stand as icons above the list, in this order. */
const QUICK = ["back", "forward", "nav.forward", "reload", "undo", "redo", "cut", "copy", "paste"];
/** Fewer than this look lost in a row of their own and stay in the list. */
const QUICK_LEAST = 3;

const ROW = "row:";
const COMMAND = "command:";

export type PageMenuChoice = { row: number } | { command: string };

export function pageMenuChoice(id: string): PageMenuChoice | null {
  if (id.startsWith(COMMAND)) return { command: id.slice(COMMAND.length) };
  const row = id.startsWith(ROW) ? Number(id.slice(ROW.length)) : Number.NaN;
  return Number.isInteger(row) && row >= 0 ? { row } : null;
}

/** Takes the separators away that stand first, last or beside another. */
function tidy(entries: MenuEntry[]): MenuEntry[] {
  const kept = entries.filter(
    (entry, at) => entry.kind !== "separator" || (at > 0 && entries[at - 1]!.kind !== "separator"),
  );
  while (kept[0]?.kind === "separator") kept.shift();
  while (kept.at(-1)?.kind === "separator") kept.pop();
  return kept;
}

/** An installed extension's mark by the short name its row has: "NordVPN" is
 *  the row of "VPN for Chrome: NordVPN proxy protection". */
export function extensionMark(
  label: string,
  installed: readonly { name: string; icon: string | null }[],
): string | undefined {
  const wanted = label.trim().toLowerCase();
  if (!wanted) return undefined;
  return installed.find((entry) => entry.name.toLowerCase().includes(wanted))?.icon ?? undefined;
}

/** The menu for a page's rows; every row is in it exactly once. */
export function pageMenu(
  rows: readonly PageMenuRowV1[],
  installed: readonly { name: string; icon: string | null }[] = [],
): {
  actions: MenuAction[];
  entries: MenuEntry[];
} {
  const quick = QUICK.flatMap((name) => {
    const at = rows.findIndex((row) => row.depth === 0 && row.name === name);
    return at < 0 ? [] : [at];
  });
  const lifted = new Set(quick.length >= QUICK_LEAST ? quick : []);
  const actions: MenuAction[] = [...lifted].map((at) => ({
    id: `${ROW}${at}`,
    label: rows[at]!.label,
    icon: ICONS[rows[at]!.name]!,
    disabled: !rows[at]!.enabled,
  }));
  // The page itself was clicked, not a link, a picture or a field on it.
  if (lifted.size > 0 && rows.some((row) => row.name === "page.save"))
    actions.push(
      {
        id: `${COMMAND}bookmark.add`,
        label: m.native_bookmark_this_page(),
        icon: BookmarkAdd01Icon,
      },
      { id: `${COMMAND}page.copyLink`, label: m.native_copy_link(), icon: Link01Icon },
    );

  let next = 0;
  const list = (depth: number): MenuEntry[] => {
    const entries: MenuEntry[] = [];
    while (next < rows.length && rows[next]!.depth >= depth) {
      const at = next++;
      const row = rows[at]!;
      if (lifted.has(at)) continue;
      if (row.kind === "separator") {
        entries.push({ kind: "separator" });
        continue;
      }
      const extension = row.name === "extension" && depth === 0;
      const icon = extension ? PuzzleIcon : ICONS[row.name];
      const image = row.icon ?? (extension ? extensionMark(row.label, installed) : undefined);
      const mark = image ? { image } : {};
      if (row.kind === "submenu") {
        entries.push({
          kind: "submenu",
          label: row.label,
          icon,
          ...mark,
          entries: list(depth + 1),
        });
        continue;
      }
      entries.push({
        kind: "item",
        id: `${ROW}${at}`,
        label: row.label,
        icon,
        ...mark,
        hint: row.hint ?? undefined,
        disabled: !row.enabled,
        ...(row.kind === "command" ? {} : { checked: row.checked }),
      });
    }
    return tidy(entries);
  };
  return { actions, entries: list(0) };
}
