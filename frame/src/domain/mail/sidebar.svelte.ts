/**
 * Whether Mail's folder column is folded into a slim icon rail (T-716). The
 * choice is remembered across restarts in the native `ui.remembered` setting
 * (T-936); until it loads, or when it cannot be read, the full column shows.
 */
import { remembered } from "$domain/remembered";

export const MAIL_SIDEBAR_KEY = "zephium.mail.sidebar.v1";

class MailSidebar {
  get compact(): boolean {
    return remembered.get(MAIL_SIDEBAR_KEY) === "compact";
  }

  toggle(): void {
    remembered.set(MAIL_SIDEBAR_KEY, this.compact ? "full" : "compact");
  }
}

/** The one sidebar state of this window. */
export const mailSidebar = new MailSidebar();
