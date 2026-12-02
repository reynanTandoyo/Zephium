import { isPasswordManager, type PasswordManagerId } from "$domain/extensions";

/** The password manager the person picked in setup, kept until setup finishes
 *  and its store page is opened. Nothing is installed from here. */
let picked = $state<PasswordManagerId | null>(null);

export const chosen = (): PasswordManagerId | null => picked;

/** Takes a listed manager or null; anything else is ignored. */
export function choose(id: string | null): void {
  if (id === null) picked = null;
  else if (isPasswordManager(id)) picked = id;
}

export function reset(): void {
  picked = null;
}
