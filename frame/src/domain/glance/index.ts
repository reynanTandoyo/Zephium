import { commands, type GlanceActionV1 } from "$shared/ipc/bindings";

export type GlanceAction = GlanceActionV1;

/** The toolbar's choice for the Glance it was drawn for; Rust ignores a press for an earlier one. */
export const act = (action: GlanceAction, generation: number) =>
  void commands.glanceAction(action, generation).catch(() => {});
export const glance = { act };
