/**
 * The entries of the Mail right-click menus (T-362). Plain functions: they say
 * which rows each menu shows and which are disabled or dangerous, so the rules
 * can be tested without rendering. The ids are stable; the component maps them
 * to actions. "Open in new tab" is left out (T-367).
 */
import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";

/** A row of a Mail menu; structurally a subset of the shared `MenuEntry`. */
export type MailMenuEntry =
  | { kind: "item"; id: string; label: string; danger?: boolean; disabled?: boolean }
  | { kind: "submenu"; id: string; label: string; entries: MailMenuEntry[] }
  | { kind: "separator" };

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

const item = (id: string, label: string, flags: ItemFlags = {}): MailMenuEntry => ({
  kind: "item",
  id,
  label,
  ...flags,
});

const SEPARATOR: MailMenuEntry = { kind: "separator" };

/** Entries for one message, or for several chosen conversations. */
export function messageMenu(ctx: MessageMenuContext): MailMenuEntry[] {
  const several = ctx.count > 1;
  const entries: MailMenuEntry[] = [
    item("message.reply", m.mail_action_reply(), { disabled: several }),
    item("message.reply_all", m.mail_menu_reply_all(), { disabled: several }),
    item("message.forward", m.mail_action_forward(), { disabled: several }),
    item("message.toggle_read", ctx.seen ? m.mail_action_mark_unread() : m.mail_action_mark_read()),
    item("message.toggle_flag", ctx.flagged ? m.mail_action_unflag() : m.mail_action_flag()),
    item("message.move", m.mail_action_move()),
    item("message.copy", m.mail_menu_copy_to(), { disabled: !ctx.sameAccount }),
    item("message.archive", m.mail_action_archive()),
    item("message.junk", m.mail_action_junk()),
    item("message.delete", m.mail_action_delete(), { danger: true }),
    SEPARATOR,
    item("message.copy_sender", m.mail_menu_copy_sender(), { disabled: several }),
    item("message.view_source", m.mail_menu_view_source(), { disabled: several }),
    item("message.print", m.mail_menu_print(), { disabled: several }),
    item("message.export_eml", m.mail_menu_export_eml(), { disabled: several }),
  ];
  if (ctx.calendar || ctx.tasks) entries.push(SEPARATOR);
  if (ctx.calendar) {
    entries.push(item("message.create_event", m.mail_menu_create_event(), { disabled: several }));
  }
  if (ctx.tasks) {
    entries.push(item("message.create_task", m.mail_menu_create_task(), { disabled: several }));
  }
  if (ctx.ai) {
    // The same three actions as the toolbar's Ask AI menu (T-454), in a submenu.
    entries.push(SEPARATOR, {
      kind: "submenu",
      id: "message.ask",
      label: m.assist_mail_ask(),
      entries: [
        item("message.ask.summarize", m.assist_suggest_summarize()),
        item("message.ask.draft_reply", m.assist_mail_menu_draft_reply()),
        item("message.ask.translate", m.assist_mail_menu_translate()),
      ],
    });
  }
  return entries;
}

/** Entries for a folder: user folders can be changed, system folders only read or emptied. */
export function folderMenu(ctx: FolderMenuContext): MailMenuEntry[] {
  const entries: MailMenuEntry[] = [
    item("folder.mark_read", m.mail_menu_mark_all_read(), { disabled: ctx.unread === 0 }),
    item("folder.refresh", m.mail_sync()),
    SEPARATOR,
    item("folder.new", m.mail_menu_new_folder()),
    item("folder.new_sub", m.mail_menu_new_subfolder()),
  ];
  if (!ctx.protected) {
    entries.push(
      item("folder.rename", m.mail_menu_rename()),
      item("folder.move", m.mail_menu_move()),
      item("folder.delete", m.mail_menu_delete_folder(), { danger: true }),
    );
  }
  if (ctx.role === "trash" || ctx.role === "junk") {
    entries.push(
      SEPARATOR,
      item(
        "folder.empty",
        ctx.role === "trash" ? m.mail_menu_empty_trash() : m.mail_menu_empty_junk(),
        { danger: true },
      ),
    );
  }
  return entries;
}

/** Entries for an account header. */
export function accountMenu(ctx: AccountMenuContext): MailMenuEntry[] {
  return [
    item("account.refresh", m.mail_sync()),
    item(
      "account.toggle",
      ctx.collapsed
        ? m.mail_account_expand({ name: ctx.name })
        : m.mail_account_collapse({ name: ctx.name }),
    ),
    item("account.rules", m.mail_menu_rules()),
    item("account.settings", m.mail_menu_account_settings()),
    item("account.remove", m.mail_menu_remove_account(), { danger: true }),
  ];
}
