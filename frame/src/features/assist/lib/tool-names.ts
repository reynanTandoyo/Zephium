import * as m from "$shared/i18n/messages";
import type { PageAssistBlockV1 } from "$shared/ipc/bindings";

/**
 * The fixed name of each tool, keyed by the name Rust sends. A card keeps this
 * name in every state, so a call that failed and a call that worked read alike.
 * A name missing here shows `ask_tool_unknown`; a test keeps this table in step
 * with `messages/en.json`.
 */
export const TOOL_NAMES: Record<string, () => string> = {
  list_all_tabs: m.ask_tool_list_all_tabs,
  focus_tab: m.ask_tool_focus_tab,
  close_tab: m.ask_tool_close_tab,
  pdf_list_open: m.ask_tool_pdf_list_open,
  pdf_read: m.ask_tool_pdf_read,
  mail_search: m.ask_tool_mail_search,
  mail_read: m.ask_tool_mail_read,
  mail_mark_read: m.ask_tool_mail_mark_read,
  mail_flag: m.ask_tool_mail_flag,
  mail_move: m.ask_tool_mail_move,
  mail_archive: m.ask_tool_mail_archive,
  mail_trash: m.ask_tool_mail_trash,
  mail_delete: m.ask_tool_mail_delete,
  mail_compose: m.ask_tool_mail_compose,
  mail_send: m.ask_tool_mail_send,
  calendar_list: m.ask_tool_calendar_list,
  calendar_free_slots: m.ask_tool_calendar_free_slots,
  calendar_create: m.ask_tool_calendar_create,
  calendar_update: m.ask_tool_calendar_update,
  calendar_delete: m.ask_tool_calendar_delete,
  calendar_respond: m.ask_tool_calendar_respond,
  bookmarks_search: m.ask_tool_bookmarks_search,
  bookmark_add: m.ask_tool_bookmark_add,
  bookmark_remove: m.ask_tool_bookmark_remove,
  history_search: m.ask_tool_history_search,
  downloads_list: m.ask_tool_downloads_list,
  notes_search: m.ask_tool_notes_search,
  note_read: m.ask_tool_note_read,
  note_create: m.ask_tool_note_create,
  note_edit: m.ask_tool_note_edit,
  note_delete: m.ask_tool_note_delete,
  tasks_list: m.ask_tool_tasks_list,
  task_create: m.ask_tool_task_create,
  task_edit: m.ask_tool_task_edit,
  task_complete: m.ask_tool_task_complete,
  task_delete: m.ask_tool_task_delete,
  settings_read: m.ask_tool_settings_read,
  settings_change: m.ask_tool_settings_change,
  run_sandbox_script: m.ask_tool_run_sandbox_script,
  mail_accounts: m.ask_tool_mail_accounts,
  mail_folders: m.ask_tool_mail_folders,
  mail_list: m.ask_tool_mail_list,
  mail_label: m.ask_tool_mail_label,
  calendar_calendars: m.ask_tool_calendar_calendars,
  mail_invitation: m.ask_tool_mail_invitation,
  list_tabs: m.ask_tool_list_tabs,
  read_page: m.ask_tool_read_page,
  show_items: m.ask_tool_show_items,
  open_tabs: m.ask_tool_open_tabs,
  go_to: m.ask_tool_go_to,
  act: m.ask_tool_act,
  inspect_style: m.ask_tool_inspect_style,
  restyle: m.ask_tool_restyle,
  hand_off: m.ask_tool_hand_off,
  app_open: m.ask_tool_app_open,
  focus_timer: m.ask_tool_focus_timer,
  calendar_search: m.ask_tool_calendar_search,
  calendar_event: m.ask_tool_calendar_event,
  calendar_show: m.ask_tool_calendar_show,
  calendar_sync: m.ask_tool_calendar_sync,
  calendar_copy: m.ask_tool_calendar_copy,
  calendar_move: m.ask_tool_calendar_move,
  calendar_invite: m.ask_tool_calendar_invite,
  calendar_change_meeting: m.ask_tool_calendar_change_meeting,
  calendar_cancel_meeting: m.ask_tool_calendar_cancel_meeting,
  calendar_import: m.ask_tool_calendar_import,
  calendar_export: m.ask_tool_calendar_export,
  calendar_holidays: m.ask_tool_calendar_holidays,
  mail_junk: m.ask_tool_mail_junk,
  mail_not_junk: m.ask_tool_mail_not_junk,
  mail_restore: m.ask_tool_mail_restore,
  mail_copy: m.ask_tool_mail_copy,
  mail_unlabel: m.ask_tool_mail_unlabel,
  mail_folder_create: m.ask_tool_mail_folder_create,
  mail_folder_rename: m.ask_tool_mail_folder_rename,
  mail_folder_mark_read: m.ask_tool_mail_folder_mark_read,
  mail_folder_delete: m.ask_tool_mail_folder_delete,
  mail_snooze: m.ask_tool_mail_snooze,
  mail_unsnooze: m.ask_tool_mail_unsnooze,
  mail_snoozed: m.ask_tool_mail_snoozed,
  mail_scheduled: m.ask_tool_mail_scheduled,
  mail_reschedule: m.ask_tool_mail_reschedule,
  mail_cancel_scheduled: m.ask_tool_mail_cancel_scheduled,
  mail_send_later: m.ask_tool_mail_send_later,
  mail_search_server: m.ask_tool_mail_search_server,
  mail_conversation: m.ask_tool_mail_conversation,
  mail_drafts: m.ask_tool_mail_drafts,
  mail_draft_read: m.ask_tool_mail_draft_read,
  mail_draft_change: m.ask_tool_mail_draft_change,
  mail_draft_delete: m.ask_tool_mail_draft_delete,
  mail_draft: m.ask_tool_mail_draft,
  mail_reply: m.ask_tool_mail_reply,
  mail_forward: m.ask_tool_mail_forward,
  mail_attach: m.ask_tool_mail_attach,
  mail_attachments: m.ask_tool_mail_attachments,
  mail_attachment_read: m.ask_tool_mail_attachment_read,
  mail_attachment_save: m.ask_tool_mail_attachment_save,
  mail_contacts: m.ask_tool_mail_contacts,
  mail_contact_save: m.ask_tool_mail_contact_save,
  mail_contact_remove: m.ask_tool_mail_contact_remove,
  mail_saved_searches: m.ask_tool_mail_saved_searches,
  mail_saved_searches_add: m.ask_tool_mail_saved_searches_add,
  mail_saved_searches_remove: m.ask_tool_mail_saved_searches_remove,
  mail_check_new: m.ask_tool_mail_check_new,
  mail_rules: m.ask_tool_mail_rules,
  mail_rule_add: m.ask_tool_mail_rule_add,
  mail_rule_change: m.ask_tool_mail_rule_change,
  mail_rule_delete: m.ask_tool_mail_rule_delete,
  page_reader: m.ask_tool_page_reader,
  page_translate: m.ask_tool_page_translate,
  page_screenshot: m.ask_tool_page_screenshot,
  page_read: m.ask_tool_page_read,
  tabs_list: m.ask_tool_tabs_list,
  browse_open: m.ask_tool_browse_open,
  browse_read: m.ask_tool_browse_read,
  browse_scroll: m.ask_tool_browse_scroll,
  browse_click: m.ask_tool_browse_click,
  browse_type: m.ask_tool_browse_type,
  browse_select: m.ask_tool_browse_select,
  tab_reload: m.ask_tool_tab_reload,
  tab_back: m.ask_tool_tab_back,
  tab_forward: m.ask_tool_tab_forward,
  tab_duplicate: m.ask_tool_tab_duplicate,
  tab_mute: m.ask_tool_tab_mute,
  tab_sleep: m.ask_tool_tab_sleep,
  tab_essential: m.ask_tool_tab_essential,
  tab_split: m.ask_tool_tab_split,
  tab_unsplit: m.ask_tool_tab_unsplit,
  tab_group_create: m.ask_tool_tab_group_create,
  tab_group_rename: m.ask_tool_tab_group_rename,
  tab_group_end: m.ask_tool_tab_group_end,
  tab_group_move: m.ask_tool_tab_group_move,
  tab_group_close: m.ask_tool_tab_group_close,
  tabs_closed: m.ask_tool_tabs_closed,
  tab_reopen: m.ask_tool_tab_reopen,
  spaces_list: m.ask_tool_spaces_list,
  space_create: m.ask_tool_space_create,
  space_rename: m.ask_tool_space_rename,
  space_switch: m.ask_tool_space_switch,
  tab_to_space: m.ask_tool_tab_to_space,
  space_delete: m.ask_tool_space_delete,
  bookmarks_list: m.ask_tool_bookmarks_list,
  bookmark_folder_create: m.ask_tool_bookmark_folder_create,
  bookmark_rename: m.ask_tool_bookmark_rename,
  bookmark_move: m.ask_tool_bookmark_move,
  bookmark_folder_delete: m.ask_tool_bookmark_folder_delete,
  reading_list: m.ask_tool_reading_list,
  reading_list_add: m.ask_tool_reading_list_add,
  reading_list_read: m.ask_tool_reading_list_read,
  reading_list_remove: m.ask_tool_reading_list_remove,
  download_pause: m.ask_tool_download_pause,
  download_resume: m.ask_tool_download_resume,
  download_cancel: m.ask_tool_download_cancel,
  download_show: m.ask_tool_download_show,
};

/** The closed reason codes Rust sends for a failed call; `invalid` reads as `argument`. */
const REASONS: Record<string, () => string> = {
  private: m.ask_tool_reason_private,
  disabled: m.ask_tool_reason_disabled,
  argument: m.ask_tool_reason_argument,
  invalid: m.ask_tool_reason_argument,
  not_found: m.ask_tool_reason_not_found,
  unavailable: m.ask_tool_reason_unavailable,
  too_large: m.ask_tool_reason_too_large,
};

/** The fixed name of a tool; a name this table does not know reads as "Use a tool". */
export function toolName(name: string): string {
  const text = Object.hasOwn(TOOL_NAMES, name) ? TOOL_NAMES[name] : undefined;
  return text ? text() : m.ask_tool_unknown();
}

/** The sentence for a failed call's reason code, or null when there is no known code. */
export function reasonText(code: string | null | undefined): string | null {
  const text = code && Object.hasOwn(REASONS, code) ? REASONS[code] : undefined;
  return text ? text() : null;
}

/**
 * True when block `index` is a failed call and the next block of the same reply
 * is the same tool trying again: the failed card is not drawn.
 */
export function retriedFailure(blocks: PageAssistBlockV1[], index: number): boolean {
  const block = blocks[index];
  const next = blocks[index + 1];
  return (
    block?.kind === "tool" &&
    block.tool.state === "failed" &&
    next?.kind === "tool" &&
    next.tool.name === block.tool.name
  );
}
