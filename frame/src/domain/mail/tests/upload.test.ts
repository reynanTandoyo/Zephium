import { afterEach, expect, test, vi } from "vitest";
import type { MailDraftV1 } from "$shared/ipc/bindings";
import { fitsIpcLimit } from "$shared/ipc/payload-limit";
import { draftCanTravel, stagedSkeleton } from "../compose";

const host = vi.hoisted(() => ({
  send: vi.fn(),
  save: vi.fn(),
  schedule: vi.fn(),
  begin: vi.fn(),
  piece: vi.fn(),
  cancel: vi.fn(),
  sendStaged: vi.fn(),
  saveStaged: vi.fn(),
  scheduleStaged: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailSend: host.send,
    mailSaveDraft: host.save,
    mailScheduleSend: host.schedule,
    mailUploadBegin: host.begin,
    mailUploadPiece: host.piece,
    mailUploadCancel: host.cancel,
    mailSendStaged: host.sendStaged,
    mailSaveDraftStaged: host.saveStaged,
    mailScheduleSendStaged: host.scheduleStaged,
  });
});

const { saveDraft, scheduleDraft, sendDraft } = await import("../upload");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });

afterEach(() => {
  for (const mock of Object.values(host)) mock.mockReset();
});

function draft(over: Partial<MailDraftV1> = {}): MailDraftV1 {
  return {
    to: [{ name: null, email: "bob@example.com" }],
    cc: [],
    bcc: [],
    subject: "S",
    text: "hello",
    html: null,
    attachments: [],
    in_reply_to: null,
    references: [],
    calendar: null,
    protection: null,
    ...over,
  };
}

/** A big message: an HTML body and two attachments, one of them about 300 KB. */
function big(): MailDraftV1 {
  return draft({
    text: "plain ".repeat(5000),
    html: "<p>é€ line\r\n</p>".repeat(6000),
    attachments: [
      {
        filename: "a.bin",
        content_type: "application/octet-stream",
        data_base64: "QUJD".repeat(75_000),
      },
      { filename: "b.bin", content_type: "application/octet-stream", data_base64: "REVG" },
    ],
  });
}

/** Records what the host would hold: pieces joined per slot, in order. */
function stageOnHost() {
  const slots = new Map<number, string>();
  const seqs: number[] = [];
  const sizes: boolean[] = [];
  host.begin.mockReturnValue(ok("u123"));
  host.piece.mockImplementation((upload: string, slot: number, seq: number, piece: string) => {
    expect(upload).toBe("u123");
    seqs.push(seq);
    sizes.push(fitsIpcLimit({ upload, slot, seq, piece }));
    slots.set(slot, (slots.get(slot) ?? "") + piece);
    return ok(null);
  });
  return { slots, seqs, sizes };
}

test("a draft that fits one command goes whole, with no staging", async () => {
  host.send.mockReturnValue(ok({ sent: true, saved_copy: true }));
  const wire = draft();
  expect(await sendDraft("a1", wire)).toEqual({
    ok: true,
    value: { sent: true, saved_copy: true },
  });
  expect(host.send).toHaveBeenCalledWith("a1", wire);
  expect(host.begin).not.toHaveBeenCalled();
});

test("a big draft is staged in pieces that each fit one command, then sent with the rest", async () => {
  const wire = big();
  const staged = stageOnHost();
  host.sendStaged.mockReturnValue(ok({ sent: true, saved_copy: false }));
  const outcome = await sendDraft("a1", wire);
  expect(outcome).toEqual({ ok: true, value: { sent: true, saved_copy: false } });
  expect(host.send).not.toHaveBeenCalled();
  expect(staged.sizes.every(Boolean)).toBe(true);
  expect(staged.seqs).toEqual(staged.seqs.map((_, at) => at));
  expect(staged.seqs.length).toBeGreaterThan(5);
  expect(staged.slots.get(0)).toBe(wire.text);
  expect(staged.slots.get(1)).toBe(wire.html);
  expect(staged.slots.get(2)).toBe(wire.attachments[0]?.data_base64);
  expect(staged.slots.get(3)).toBe(wire.attachments[1]?.data_base64);
  const [account, upload, skeleton] = host.sendStaged.mock.calls[0] ?? [];
  expect([account, upload]).toEqual(["a1", "u123"]);
  expect(skeleton).toEqual(stagedSkeleton(wire));
  expect(skeleton.text).toBe("");
  expect(skeleton.attachments.map((a: { data_base64: string }) => a.data_base64)).toEqual(["", ""]);
  expect(fitsIpcLimit({ account, upload, draft: skeleton })).toBe(true);
  expect(host.cancel).not.toHaveBeenCalled();
});

test("save draft and schedule send use their own staged commands with their extra arguments", async () => {
  const wire = big();
  stageOnHost();
  host.saveStaged.mockReturnValue(ok("id@x"));
  host.scheduleStaged.mockReturnValue(ok("s1"));
  expect(await saveDraft("a1", wire, "old@x")).toEqual({ ok: true, value: "id@x" });
  expect(host.saveStaged.mock.calls[0]?.slice(0, 2)).toEqual(["a1", "u123"]);
  expect(host.saveStaged.mock.calls[0]?.[3]).toBe("old@x");
  expect(await scheduleDraft("a1", wire, 1234)).toEqual({ ok: true, value: "s1" });
  expect(host.scheduleStaged.mock.calls[0]?.[3]).toBe(1234);
  expect(host.save).not.toHaveBeenCalled();
  expect(host.schedule).not.toHaveBeenCalled();
});

test("text full of escapes and surrogate pairs is cut so that every piece fits and joins back exactly", async () => {
  const wire = draft({ text: "\u0001".repeat(40_000) + "😀".repeat(20_000) });
  const staged = stageOnHost();
  host.sendStaged.mockReturnValue(ok({ sent: true, saved_copy: true }));
  await sendDraft("a1", wire);
  expect(staged.sizes.every(Boolean)).toBe(true);
  expect(staged.slots.get(0)).toBe(wire.text);
});

test("a refused piece stops the upload, drops the staging area and reports the host's reason", async () => {
  host.begin.mockReturnValue(ok("u123"));
  host.piece.mockReturnValueOnce(ok(null)).mockReturnValueOnce(err("too_large"));
  host.cancel.mockReturnValue(ok(null));
  const outcome = await sendDraft("a1", big());
  expect(outcome).toEqual({ ok: false, error: "too_large" });
  expect(host.piece).toHaveBeenCalledTimes(2);
  expect(host.sendStaged).not.toHaveBeenCalled();
  expect(host.cancel).toHaveBeenCalledWith("u123");
});

test("a failed final command also drops the staging area", async () => {
  stageOnHost();
  host.cancel.mockReturnValue(ok(null));
  host.saveStaged.mockReturnValue(err("server_rejected"));
  expect(await saveDraft("a1", big(), null)).toEqual({ ok: false, error: "server_rejected" });
  expect(host.cancel).toHaveBeenCalledWith("u123");
});

test("a staging area that cannot be opened ends the send with that reason and sends nothing", async () => {
  host.begin.mockReturnValue(err("busy"));
  expect(await scheduleDraft("a1", big(), 99)).toEqual({ ok: false, error: "busy" });
  expect(host.piece).not.toHaveBeenCalled();
  expect(host.scheduleStaged).not.toHaveBeenCalled();
});

test("an aborted upload stops at once and drops the staging area", async () => {
  const controller = new AbortController();
  host.begin.mockReturnValue(ok("u123"));
  host.cancel.mockReturnValue(ok(null));
  host.piece.mockImplementation(() => {
    controller.abort();
    return new Promise(() => {});
  });
  const outcome = await sendDraft("a1", big(), controller.signal);
  expect(outcome).toEqual({ ok: "aborted" });
  expect(host.sendStaged).not.toHaveBeenCalled();
  expect(host.cancel).toHaveBeenCalledWith("u123");
});

test("what can travel: big messages in pieces, but not past the host's bounds", () => {
  expect(draftCanTravel(draft())).toBe(true);
  expect(draftCanTravel(big())).toBe(true);
  const attachment = { filename: "a", content_type: "x/y", data_base64: "QQ==" };
  expect(draftCanTravel(draft({ attachments: Array(65).fill(attachment) }))).toBe(false);
  const huge = { ...attachment, data_base64: "A".repeat(30 * 1024 * 1024) };
  expect(draftCanTravel(draft({ attachments: [huge, huge] }))).toBe(false);
  // Recipients that alone overflow one command cannot be sent in pieces either.
  const many = Array.from({ length: 4000 }, (_, at) => ({
    name: null,
    email: `person${at}@example.com`,
  }));
  expect(draftCanTravel(draft({ to: many, html: "x".repeat(100_000) }))).toBe(false);
});
