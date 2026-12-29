import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MailtoV1, OutsideRefusalV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { calendarIncoming } from "$domain/calendar-link";
import { startOutsideOpen } from "../outside-open";

const native = vi.hoisted(() => ({
  take: vi.fn(),
  listener: null as null | (() => void),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ outsideTake: native.take });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    outsideOpenRequested: {
      listen: (listener: () => void) => {
        native.listener = listener;
        return Promise.resolve(() => {
          native.listener = null;
        });
      },
    },
  },
}));

const host = vi.hoisted(() => ({
  surfaceOpen: vi.fn(),
  receive: vi.fn(),
  show: vi.fn(),
}));
vi.mock("$domain/surface", () => ({ surface: { open: host.surfaceOpen } }));
vi.mock("$domain/mail", () => ({ mailtoInbox: { receive: host.receive } }));
vi.mock("$session/notice.svelte", () => ({ show: host.show }));

const link: MailtoV1 = {
  to: ["ana@example.com"],
  cc: [],
  bcc: [],
  subject: "Hello",
  body: "Text",
};

const refusals: [OutsideRefusalV1, () => string][] = [
  ["private", () => m.outside_private()],
  ["mail_off", () => m.outside_mail_off()],
  ["no_account", () => m.outside_mail_no_account()],
  ["calendar_off", () => m.outside_calendar_off()],
  ["bad_file", () => m.outside_bad_file()],
  ["bad_link", () => m.outside_bad_link()],
];

beforeEach(() => {
  vi.resetAllMocks();
  native.listener = null;
  calendarIncoming.clear();
});

describe("outside items", () => {
  it("takes what is waiting when it starts, before any announcement", async () => {
    native.take.mockResolvedValueOnce({ kind: "mail", mailto: link }).mockResolvedValueOnce(null);
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(host.receive).toHaveBeenCalledWith(link));
    expect(host.surfaceOpen).toHaveBeenCalledWith("mail");
    stop();
  });

  it("takes an item after each announcement", async () => {
    native.take.mockResolvedValueOnce(null);
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(native.take).toHaveBeenCalledTimes(1));
    native.take.mockResolvedValueOnce({ kind: "mail", mailto: link }).mockResolvedValueOnce(null);
    expect(native.listener).not.toBeNull();
    native.listener?.();
    await vi.waitFor(() => expect(host.receive).toHaveBeenCalledWith(link));
    stop();
  });

  it.each(refusals)(
    "a refused item (%s) shows its own notice and opens nothing",
    async (reason, text) => {
      native.take.mockResolvedValueOnce({ kind: "refused", reason }).mockResolvedValueOnce(null);
      const stop = startOutsideOpen();
      await vi.waitFor(() => expect(host.show).toHaveBeenCalledWith(text(), "data"));
      expect(host.receive).not.toHaveBeenCalled();
      expect(host.surfaceOpen).not.toHaveBeenCalled();
      stop();
    },
  );

  it("holds a calendar file for Calendar and opens Calendar", async () => {
    native.take
      .mockResolvedValueOnce({
        kind: "calendar_file",
        name: "work.ics",
        total: 1,
        events: [{ title: "Review", date: "2026-12-30" }],
      })
      .mockResolvedValueOnce(null);
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(calendarIncoming.pending()).not.toBeNull());
    expect(calendarIncoming.pending()).toEqual({
      kind: "file",
      name: "work.ics",
      total: 1,
      events: [{ title: "Review", date: "2026-12-30" }],
    });
    expect(host.surfaceOpen).toHaveBeenCalledWith("calendar");
    stop();
  });

  it("holds a subscribe link for Calendar and opens Calendar", async () => {
    const url = "https://calendar.example.com/feed.ics";
    native.take.mockResolvedValueOnce({ kind: "subscribe", url }).mockResolvedValueOnce(null);
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(calendarIncoming.pending()).not.toBeNull());
    expect(calendarIncoming.pending()).toEqual({ kind: "subscribe", url });
    expect(host.surfaceOpen).toHaveBeenCalledWith("calendar");
    stop();
  });

  it("takes at most eight items for one announcement", async () => {
    native.take.mockResolvedValue({ kind: "refused", reason: "bad_link" });
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(host.show).toHaveBeenCalledTimes(8));
    expect(native.take).toHaveBeenCalledTimes(8);
    stop();
  });

  it("stops listening when the returned function is called", async () => {
    native.take.mockResolvedValue(null);
    const stop = startOutsideOpen();
    await vi.waitFor(() => expect(native.listener).not.toBeNull());
    stop();
    await vi.waitFor(() => expect(native.listener).toBeNull());
  });
});
