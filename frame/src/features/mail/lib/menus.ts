/**
 * The entries of the Mail right-click menus (T-362). Plain functions: they say
 * which rows each menu shows and which are disabled or dangerous, so the rules
 * can be tested without rendering. The ids are stable; the component maps them
 * to actions. "Open in new tab" is left out (T-367).
 */
import AiChat02Icon from "@hugeicons/core-free-icons/AiChat02Icon";
import Archive01Icon from "@hugeicons/core-free-icons/Archive01Icon";
import ArrowDown01Icon from "@hugeicons/core-free-icons/ArrowDown01Icon";
import ArrowRight01Icon from "@hugeicons/core-free-icons/ArrowRight01Icon";
import ArrowTurnForwardIcon from "@hugeicons/core-free-icons/ArrowTurnForwardIcon";
import CalendarAdd01Icon from "@hugeicons/core-free-icons/CalendarAdd01Icon";
import Copy01Icon from "@hugeicons/core-free-icons/Copy01Icon";
import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
import FileExportIcon from "@hugeicons/core-free-icons/FileExportIcon";
import Flag01Icon from "@hugeicons/core-free-icons/Flag01Icon";
import FolderAddIcon from "@hugeicons/core-free-icons/FolderAddIcon";
import FolderTransferIcon from "@hugeicons/core-free-icons/FolderTransferIcon";
import LeftToRightListBulletIcon from "@hugeicons/core-free-icons/LeftToRightListBulletIcon";
import Mail01Icon from "@hugeicons/core-free-icons/Mail01Icon";
import MailOpen01Icon from "@hugeicons/core-free-icons/MailOpen01Icon";
import MailReply01Icon from "@hugeicons/core-free-icons/MailReply01Icon";
import MailReplyAll01Icon from "@hugeicons/core-free-icons/MailReplyAll01Icon";
import PencilEdit02Icon from "@hugeicons/core-free-icons/PencilEdit02Icon";
import PrinterIcon from "@hugeicons/core-free-icons/PrinterIcon";
import RefreshIcon from "@hugeicons/core-free-icons/RefreshIcon";
import Settings01Icon from "@hugeicons/core-free-icons/Settings01Icon";
import SourceCodeIcon from "@hugeicons/core-free-icons/SourceCodeIcon";
import SpamIcon from "@hugeicons/core-free-icons/SpamIcon";
import Task01Icon from "@hugeicons/core-free-icons/Task01Icon";
import Tick02Icon from "@hugeicons/core-free-icons/Tick02Icon";
import UserIcon from "@hugeicons/core-free-icons/UserIcon";
import type { IconSvgElement } from "@hugeicons/svelte";
import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import type { MenuAction } from "$shared/ui/Menu";

/** A row of a Mail menu; structurally a subset of the shared `MenuEntry`. */
export type MailMenuEntry =
  | {
      kind: "item";
      id: string;
      label: string;
      icon: IconSvgElement;
      danger?: boolean;
      disabled?: boolean;
    }
  | { kind: "submenu"; id: string; label: string; icon: IconSvgElement; entries: MailMenuEntry[] }
  | { kind: "separator" };

export type MailMenu = {
  actions: MenuAction[];
  entries: MailMenuEntry[];
};

export type MessageMenuContext = {
  /** How many conversations are chosen (1 for a right click on one row). */
  count: number;
  flagged: boolean;
  seen: boolean;
  /** Every chosen message is in one account, so it can be copied between its folders. */
  sameAccount: boolean;
  /** AI is on, outside a private window, and an AI app is ready: the Ask AI rows show (T-455). */
  ai: boolean;
  /** Calendar is on, so a message can become an event (T-713). */
  calendar: boolean;
  /** Tasks can be added for this profile (T-713). */
  tasks: boolean;
};

export type FolderMenuContext = {
  role: MailFolderV1["role"];
  /** System folders cannot be renamed, moved or deleted. */
  protected: boolean;
  unread: number;
};

export type AccountMenuContext = {
  name: string;
  collapsed: boolean;
};

type ItemFlags = { danger?: boolean; disabled?: boolean };

const item = (
  id: string,
  label: string,
  icon: IconSvgElement,
  flags: ItemFlags = {},
): MailMenuEntry => ({
  kind: "item",
  id,
  label,
  icon,
  ...flags,
});

const action = (
  id: string,
  label: string,
  icon: IconSvgElement,
  flags: ItemFlags = {},
): MenuAction => ({
  id,
  label,
  icon,
  ...flags,
});

const SEPARATOR: MailMenuEntry = { kind: "separator" };

/** Quick actions and entries for one message, or for several chosen conversations. */
export function messageMenu(ctx: MessageMenuContext): MailMenu {
  const several = ctx.count > 1;
  const actions: MenuAction[] = [
    action("message.reply", m.mail_action_reply(), MailReply01Icon, { disabled: several }),
    action("message.reply_all", m.mail_menu_reply_all(), MailReplyAll01Icon, { disabled: several }),
    action("message.forward", m.mail_action_forward(), ArrowTurnForwardIcon, { disabled: several }),
    action("message.archive", m.mail_action_archive(), Archive01Icon),
    action("message.delete", m.mail_action_delete(), Delete02Icon, { danger: true }),
  ];
  const entries: MailMenuEntry[] = [
    item(
      "message.toggle_read",
      ctx.seen ? m.mail_action_mark_unread() : m.mail_action_mark_read(),
      ctx.seen ? Mail01Icon : MailOpen01Icon,
    ),
    item(
      "message.toggle_flag",
      ctx.flagged ? m.mail_action_unflag() : m.mail_action_flag(),
      Flag01Icon,
    ),
    item("message.move", m.mail_action_move(), FolderTransferIcon),
    item("message.copy", m.mail_menu_copy_to(), Copy01Icon, { disabled: !ctx.sameAccount }),
    item("message.junk", m.mail_action_junk(), SpamIcon),
    SEPARATOR,
    item("message.copy_sender", m.mail_menu_copy_sender(), UserIcon, { disabled: several }),
    item("message.view_source", m.mail_menu_view_source(), SourceCodeIcon, { disabled: several }),
    item("message.print", m.mail_menu_print(), PrinterIcon, { disabled: several }),
    item("message.export_eml", m.mail_menu_export_eml(), FileExportIcon, { disabled: several }),
  ];
  if (ctx.calendar || ctx.tasks) entries.push(SEPARATOR);
  if (ctx.calendar) {
    entries.push(
      item("message.create_event", m.mail_menu_create_event(), CalendarAdd01Icon, {
        disabled: several,
      }),
    );
  }
  if (ctx.tasks) {
    entries.push(
      item("message.create_task", m.mail_menu_create_task(), Task01Icon, { disabled: several }),
    );
  }
  if (ctx.ai) {
    // The same three actions as the toolbar's Ask AI menu (T-454), in a submenu.
    entries.push(SEPARATOR, {
      kind: "submenu",
      id: "message.ask",
      label: m.assist_mail_ask(),
      icon: AiChat02Icon,
      entries: [
        item("message.ask.summarize", m.assist_suggest_summarize(), AiChat02Icon),
        item("message.ask.draft_reply", m.assist_mail_menu_draft_reply(), AiChat02Icon),
        item("message.ask.translate", m.assist_mail_menu_translate(), AiChat02Icon),
      ],
    });
  }
  return { actions, entries };
}

/** Quick actions and entries for a folder: user folders can be changed, system folders only read or emptied. */
export function folderMenu(ctx: FolderMenuContext): MailMenu {
  const actions: MenuAction[] = [
    action("folder.mark_read", m.mail_menu_mark_all_read(), Tick02Icon, {
      disabled: ctx.unread === 0,
    }),
    action("folder.refresh", m.mail_sync(), RefreshIcon),
    action("folder.new", m.mail_menu_new_folder(), FolderAddIcon),
  ];
  if (!ctx.protected) {
    actions.push(action("folder.rename", m.mail_menu_rename(), PencilEdit02Icon));
  }
  const entries: MailMenuEntry[] = [
    item("folder.new_sub", m.mail_menu_new_subfolder(), FolderAddIcon),
  ];
  if (!ctx.protected) {
    entries.push(
      item("folder.move", m.mail_menu_move(), FolderTransferIcon),
      item("folder.delete", m.mail_menu_delete_folder(), Delete02Icon, { danger: true }),
    );
  }
  if (ctx.role === "trash" || ctx.role === "junk") {
    entries.push(
      SEPARATOR,
      item(
        "folder.empty",
        ctx.role === "trash" ? m.mail_menu_empty_trash() : m.mail_menu_empty_junk(),
        Delete02Icon,
        { danger: true },
      ),
    );
  }
  return { actions, entries };
}

/** Quick actions and entries for an account header. */
export function accountMenu(ctx: AccountMenuContext): MailMenu {
  return {
    actions: [
      action("account.refresh", m.mail_sync(), RefreshIcon),
      action("account.settings", m.mail_menu_account_settings(), Settings01Icon),
    ],
    entries: [
      item(
        "account.toggle",
        ctx.collapsed
          ? m.mail_account_expand({ name: ctx.name })
          : m.mail_account_collapse({ name: ctx.name }),
        ctx.collapsed ? ArrowRight01Icon : ArrowDown01Icon,
      ),
      item("account.rules", m.mail_menu_rules(), LeftToRightListBulletIcon),
      item("account.remove", m.mail_menu_remove_account(), Delete02Icon, { danger: true }),
    ],
  };
}
