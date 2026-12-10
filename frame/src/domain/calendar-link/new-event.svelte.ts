import { surface } from "$domain/surface";

/** A new event another surface wants Calendar to start (Mail, T-713). */
export type NewEventRequest = {
  summary: string;
  description: string;
};

/** The bounds Calendar's editor would apply anyway; a long mail stays readable. */
const MAX_SUMMARY = 500;
const MAX_DESCRIPTION = 8000;

let wanted = $state.raw<NewEventRequest | null>(null);

/** The new event waiting for Calendar's editor, until Calendar has opened it. */
export const pending = (): NewEventRequest | null => wanted;

/** Calendar has opened its editor, or the person went elsewhere. */
export const clear = () => {
  wanted = null;
};

/** Opens Calendar with a new event filled in. Nothing is saved until the
 *  person saves it in the editor. */
export function open(request: NewEventRequest): void {
  wanted = {
    summary: request.summary.trim().slice(0, MAX_SUMMARY),
    description: request.description.trim().slice(0, MAX_DESCRIPTION),
  };
  void surface.open("calendar");
}
