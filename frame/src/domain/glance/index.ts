import { commands, type GlanceActionV1 } from "$shared/ipc/bindings";

/** The toolbar's choice for the Glance it was drawn for; Rust ignores a press for an earlier one. */
const act = (action: GlanceActionV1, generation: number) =>
  void commands.glanceAction(action, generation).catch(() => {});
export const glance = { act };
