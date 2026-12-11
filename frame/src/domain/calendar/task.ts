import * as m from "$shared/i18n/messages";
import type { TaskSession } from "$domain/resources";
import { dayKey, timeKey, type PlacedEvent } from "$domain/calendar-agenda";
import { eventUrl, linkOf } from "$domain/calendar-link";

type TaskInput = Parameters<TaskSession["create"]>[0];

/** A task for an event: its title, due when the event starts (the day only for
 *  an all-day event) and a link back, in the task's own link field, that the
 *  Tasks views recognise and open in Calendar. */
export function taskInputOf(event: PlacedEvent): TaskInput {
  const { occurrence } = event;
  const title = occurrence.summary.trim() || m.calendar_untitled();
  return {
    title,
    dueDate: dayKey(event.start),
    dueTime: event.allDay ? null : timeKey(event.start),
    context: { url: eventUrl(linkOf(occurrence)), title },
  };
}

/** The longest and shortest block a task makes on the calendar, in minutes. */
const BLOCK_MIN = 15;
const BLOCK_MAX = 480;

/** How long a block for a task lasts: its own length, else an hour. */
export function blockMinutes(duration: number | null | undefined): number {
  if (!duration || !Number.isFinite(duration)) return 60;
  return Math.min(BLOCK_MAX, Math.max(BLOCK_MIN, Math.round(duration)));
}

/** What a task takes from the event that blocks time for it (T-724): the
 *  event's day, start and length, and a link back to the event. */
export function timeBlockOf(event: PlacedEvent, minutes: number, fallbackTitle: string) {
  const title = event.occurrence.summary.trim() || fallbackTitle;
  return {
    date: dayKey(event.start),
    time: timeKey(event.start),
    minutes,
    context: { url: eventUrl(linkOf(event.occurrence)), title },
  };
}

/** A task carried by a drag from the Tasks drawer onto the grid. */
export type DraggedTask = { id: string; title: string; duration: number | null };

/** The drag type a task travels under; nothing else carries it. */
export const TASK_DRAG = "application/x-zephium-task";

/** The task a drag carries, or null for anything malformed. */
export function readDraggedTask(text: string): DraggedTask | null {
  if (!text || text.length > 2048) return null;
  try {
    const value: unknown = JSON.parse(text);
    if (!value || typeof value !== "object") return null;
    const { id, title, duration } = value as Record<string, unknown>;
    if (typeof id !== "string" || !id || id.length > 64) return null;
    if (typeof title !== "string" || !title.trim()) return null;
    const minutes = typeof duration === "number" && Number.isFinite(duration) ? duration : null;
    return { id, title: title.trim().slice(0, 256), duration: minutes };
  } catch {
    return null;
  }
}
