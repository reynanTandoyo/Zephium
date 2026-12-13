/**
 * Pure builders for Calendar right-click menus (T-903).
 *
 * Each builder returns the top quick-action icon row (`actions`) and the list
 * (`entries`) for the shared `ContextMenu`. IDs are plain strings so the
 * components can map them to existing CalendarPage / CalendarList actions.
 */
import {
  Calendar03Icon,
  CalendarAdd01Icon,
  Copy01Icon,
  Delete02Icon,
  FolderTransferIcon,
  Home01Icon,
  PaintBrush01Icon,
  PencilEdit02Icon,
  RefreshIcon,
  Task01Icon,
  Video01Icon,
  ViewIcon,
  ViewOffIcon,
} from "@hugeicons/core-free-icons";
import type { PlacedEvent } from "$domain/calendar";
import * as m from "$shared/i18n/messages";
import type { MenuAction, MenuEntry } from "$shared/ui/Menu";

export type CalendarMenuSpec = {
  actions: MenuAction[];
  entries: MenuEntry[];
};

export type CalendarContextTarget =
  | { kind: "event"; event: PlacedEvent }
  | { kind: "slot"; start: Date; end: Date; allDay: boolean };

export type EventMenuContext = {
  /** `editPolicy(event) === "edit"`. */
  editable: boolean;
  /** At least one writable calendar exists. */
  canCreate: boolean;
  /** `meetingLink(occurrence) !== null`. */
  meeting: boolean;
  /** Tasks can be created from events in this profile. */
  tasks: boolean;
  /** Writable calendars other than the event's own; empty when `!canMoveCalendar`. */
  moveTargets: { id: string; name: string }[];
};

export type SlotMenuContext = {
  /** At least one writable calendar exists. */
  canCreate: boolean;
};

export type CalendarItemMenuContext = {
  visible: boolean;
  /** Other calendars exist in the list. */
  others: boolean;
};

const SEPARATOR: MenuEntry = { kind: "separator" };

export function eventMenu(ctx: EventMenuContext): CalendarMenuSpec {
  const actions: MenuAction[] = [
    { id: "open", label: m.calendar_menu_open(), icon: ViewIcon },
    { id: "edit", label: m.calendar_edit(), icon: PencilEdit02Icon, disabled: !ctx.editable },
    { id: "duplicate", label: m.calendar_duplicate(), icon: Copy01Icon, disabled: !ctx.canCreate },
  ];
  if (ctx.meeting) {
    actions.push({ id: "join", label: m.calendar_join(), icon: Video01Icon });
  }
  actions.push({
    id: "delete",
    label: m.calendar_delete(),
    icon: Delete02Icon,
    danger: true,
    disabled: !ctx.editable,
  });

  const entries: MenuEntry[] = [];
  if (ctx.tasks) {
    entries.push({
      kind: "item",
      id: "task",
      label: m.calendar_create_task(),
      icon: Task01Icon,
    });
  }
  if (ctx.moveTargets.length > 0) {
    entries.push(
      {
        kind: "submenu",
        id: "move",
        label: m.calendar_menu_move_to(),
        icon: FolderTransferIcon,
        entries: ctx.moveTargets.map((target) => ({
          kind: "item",
          id: `move:${target.id}`,
          label: target.name,
          icon: Calendar03Icon,
        })),
      },
      {
        kind: "submenu",
        id: "copy",
        label: m.calendar_menu_copy_to(),
        icon: Copy01Icon,
        entries: ctx.moveTargets.map((target) => ({
          kind: "item",
          id: `copy:${target.id}`,
          label: target.name,
          icon: Calendar03Icon,
        })),
      },
    );
  }
  if (entries.length > 0) {
    entries.push(SEPARATOR);
  }
  entries.push({
    kind: "item",
    id: "copy_title",
    label: m.calendar_menu_copy_title(),
    icon: Copy01Icon,
  });

  return { actions, entries };
}

export function slotMenu(ctx: SlotMenuContext): CalendarMenuSpec {
  return {
    actions: [
      {
        id: "new",
        label: m.calendar_menu_new_here(),
        icon: CalendarAdd01Icon,
        disabled: !ctx.canCreate,
      },
      { id: "day", label: m.calendar_menu_go_to_day(), icon: Calendar03Icon },
    ],
    entries: [
      {
        kind: "item",
        id: "today",
        label: m.calendar_menu_today(),
        icon: Home01Icon,
      },
    ],
  };
}

export function calendarMenu(ctx: CalendarItemMenuContext): CalendarMenuSpec {
  return {
    actions: [
      {
        id: "only",
        label: m.calendar_menu_show_only(),
        icon: ViewIcon,
        disabled: !ctx.others,
      },
      {
        id: "toggle",
        label: ctx.visible ? m.calendar_menu_hide() : m.calendar_menu_show(),
        icon: ctx.visible ? ViewOffIcon : ViewIcon,
      },
      { id: "look", label: m.calendar_menu_look(), icon: PaintBrush01Icon },
      { id: "sync", label: m.calendar_sync(), icon: RefreshIcon },
    ],
    entries: [],
  };
}
