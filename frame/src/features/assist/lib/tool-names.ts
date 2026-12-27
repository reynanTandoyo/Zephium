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
