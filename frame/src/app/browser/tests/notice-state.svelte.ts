import type { PagePermissionPromptEntryView } from "$shared/ipc/bindings";

/** Reactive switches the notice-layer test flips from outside the Shell. */
export const notice = $state<{
  hiding: boolean;
  prompt: PagePermissionPromptEntryView | null;
}>({ hiding: false, prompt: null });
