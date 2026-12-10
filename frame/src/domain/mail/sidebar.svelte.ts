/**
 * Whether Mail's folder column is folded into a slim icon rail (T-716). A
 * per-window convenience kept in localStorage; missing or broken storage
 * leaves the full column.
 */
export const MAIL_SIDEBAR_KEY = "zephium.mail.sidebar.v1";

function readCompact(): boolean {
  try {
    return globalThis.localStorage?.getItem(MAIL_SIDEBAR_KEY) === "compact";
  } catch {
    return false;
  }
}

class MailSidebar {
  compact = $state(readCompact());

  toggle(): void {
    this.compact = !this.compact;
    try {
      globalThis.localStorage?.setItem(MAIL_SIDEBAR_KEY, this.compact ? "compact" : "full");
    } catch {
      // Storage can be missing, full or blocked: the choice stays in memory.
    }
  }
}

/** The one sidebar state of this window. */
export const mailSidebar = new MailSidebar();
