import * as m from "$shared/i18n/messages";
import type { MailScopeV1, PageAssistAttachmentV1 } from "$shared/ipc/bindings";

/** What a sent Mail attachment is called: how much mail, never any of its text. */
export function mailLabel(scope: MailScopeV1, count: number): string {
  switch (scope) {
    case "message":
      return m.assist_attached_mail_message();
    case "thread":
      return m.assist_attached_mail_thread();
    case "selection":
      return m.assist_attached_mail_selection({ count });
  }
}

/** The words on an attached chip, also its tooltip. */
export function attachmentText(attachment: PageAssistAttachmentV1): string {
  switch (attachment.kind) {
    case "page":
      return attachment.title;
    case "element":
      return attachment.label;
    case "selection":
      return attachment.excerpt;
    case "mail":
      return mailLabel(attachment.scope, attachment.count);
  }
}
