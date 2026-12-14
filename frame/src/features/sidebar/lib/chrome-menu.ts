import {
  Add01Icon,
  ArrowReloadHorizontalIcon,
  Bookmark02Icon,
  BookmarkAdd01Icon,
  BookOpen01Icon,
  LanguageSquareIcon,
  Camera01Icon,
  File01Icon,
  IncognitoIcon,
  LayoutTwoColumnIcon,
  Link01Icon,
  PanelRightIcon,
  QrCodeIcon,
  Settings01Icon,
  SidebarLeft01Icon,
} from "@hugeicons/core-free-icons";
import * as m from "$shared/i18n/messages";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";

export const SIDEBAR_COMPACT_COMMAND = "sidebar.toggleCompact";

export type ChromeMenuContext = {
  page: boolean;
  /** A private window pins nothing (fork T-957). */
  private?: boolean;
  /** Whether this platform can stand a site in the tool column (Windows). */
  sidePanels?: boolean;
  canSplit: boolean;
  keys: (id: string) => string | undefined;
};

export function chromeMenu(ctx: ChromeMenuContext): {
  actions: MenuAction[];
  entries: MenuEntry[];
} {
  const actions: MenuAction[] = [
    { id: "tab.new", label: m.native_new_tab(), icon: Add01Icon },
    { id: "window.newPrivate", label: m.native_new_private_window(), icon: IncognitoIcon },
    { id: "tab.reopen", label: m.native_reopen_closed_tab(), icon: ArrowReloadHorizontalIcon },
    { id: "tool.bookmarks", label: m.native_bookmarks(), icon: Bookmark02Icon },
    { id: "browser.settings", label: m.native_settings_more(), icon: Settings01Icon },
  ];

  const entries: MenuEntry[] = [
    {
      kind: "item",
      id: "pdf.open",
      label: m.native_open_pdf_more(),
      icon: File01Icon,
      hint: ctx.keys("pdf.open"),
    },
    { kind: "separator" },
    {
      kind: "item",
      id: "bookmark.add",
      label: m.native_bookmark_this_page(),
      icon: BookmarkAdd01Icon,
      hint: ctx.keys("bookmark.add"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "reading_list.add",
      label: m.reading_list_add_page(),
      icon: BookOpen01Icon,
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "web_panel.pin",
      label: m.web_panel_pin(),
      icon: PanelRightIcon,
      disabled: !ctx.page || (ctx.private ?? false) || !(ctx.sidePanels ?? true),
    },
    {
      kind: "item",
      id: "page.copyLink",
      label: m.native_copy_link(),
      icon: Link01Icon,
      hint: ctx.keys("page.copyLink"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.qr",
      label: m.native_show_qr_code(),
      icon: QrCodeIcon,
      hint: ctx.keys("page.qr"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.reader",
      label: m.reader_title(),
      icon: BookOpen01Icon,
      hint: ctx.keys("page.reader"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.translate",
      label: m.translate_title(),
      icon: LanguageSquareIcon,
      hint: ctx.keys("page.translate"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.screenshot.visible",
      label: m.screenshot_visible(),
      icon: Camera01Icon,
      hint: ctx.keys("page.screenshot.visible"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.screenshot.region",
      label: m.screenshot_region(),
      icon: Camera01Icon,
      hint: ctx.keys("page.screenshot.region"),
      disabled: !ctx.page,
    },
    {
      kind: "item",
      id: "page.screenshot.full",
      label: m.screenshot_full(),
      icon: Camera01Icon,
      hint: ctx.keys("page.screenshot.full"),
      disabled: !ctx.page,
    },
    { kind: "separator" },
    {
      kind: "item",
      id: "split.choose",
      label: m.native_split_view_more(),
      icon: LayoutTwoColumnIcon,
      hint: ctx.keys("split.choose"),
      disabled: !ctx.canSplit,
    },
    {
      kind: "item",
      id: SIDEBAR_COMPACT_COMMAND,
      label: m.native_toggle_sidebar(),
      icon: SidebarLeft01Icon,
      hint: ctx.keys(SIDEBAR_COMPACT_COMMAND),
    },
  ];

  return { actions, entries };
}
