/**
 * Which accounts' sections are open in Mail's settings (T-791, DEC-086). Every
 * section starts closed (ASM-015); one the person opens stays open while this
 * window's document lives, so leaving Settings > Mail for another page and
 * coming back finds it as it was. Nothing is saved: a restart starts closed.
 */
import { SvelteSet } from "svelte/reactivity";

const open = new SvelteSet<string>();

export const accountSections = {
  /** The account's section shows its settings. */
  isOpen: (account: string): boolean => open.has(account),
  /** Opens or closes the account's section. */
  set(account: string, shown: boolean) {
    if (shown) open.add(account);
    else open.delete(account);
  },
  toggle(account: string) {
    accountSections.set(account, !open.has(account));
  },
  /** Closes every section, as a new window starts (tests). */
  reset() {
    open.clear();
  },
};
