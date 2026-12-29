import { calendarIncoming } from "$domain/calendar-link";
import { surface } from "$domain/surface";
import * as notices from "$session/notice.svelte";
import * as m from "$shared/i18n/messages";
import { commands, type OutsideOpenV1, type OutsideRefusalV1 } from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";

/** Items one announcement may take. Native keeps only a few waiting (T-1539). */
const MAX_TAKES = 8;

const refusalText: Record<OutsideRefusalV1, () => string> = {
  private: () => m.outside_private(),
  mail_off: () => m.outside_mail_off(),
  no_account: () => m.outside_mail_no_account(),
  calendar_off: () => m.outside_calendar_off(),
  bad_file: () => m.outside_bad_file(),
  bad_link: () => m.outside_bad_link(),
};

/** Hands one taken item to the surface that shows it. */
async function apply(item: OutsideOpenV1): Promise<void> {
  switch (item.kind) {
    case "mail": {
      const { mailtoInbox } = await import("$domain/mail");
      mailtoInbox.receive(item.mailto);
      void surface.open("mail");
      return;
    }
    case "calendar_file":
      calendarIncoming.request({
        kind: "file",
        name: item.name,
        total: item.total,
        events: item.events,
      });
      void surface.open("calendar");
      return;
    case "subscribe":
      calendarIncoming.request({ kind: "subscribe", url: item.url });
      void surface.open("calendar");
      return;
    case "refused":
      notices.show(refusalText[item.reason](), "data");
      return;
  }
}

/** Takes waiting items one at a time, stopping at the first null. */
async function drain(): Promise<void> {
  for (let taken = 0; taken < MAX_TAKES; taken++) {
    const item = await commands.outsideTake();
    if (item === null) return;
    await apply(item);
  }
}

/** Takes outside items (mail links, calendar files, webcal links) that native
 *  queued, once now and again each time native announces one. Drains run one
 *  after another so the items keep their order. Returns the function that
 *  stops listening. */
export function startOutsideOpen(): () => void {
  let queue: Promise<void> = Promise.resolve();
  const drainQueued = () => {
    queue = queue.then(() => drain()).catch(() => console.error("outside item could not be taken"));
  };
  const listening = events.outsideOpenRequested.listen(() => drainQueued());
  void listening.then(() => drainQueued());
  return () => void listening.then((stop) => stop());
}
