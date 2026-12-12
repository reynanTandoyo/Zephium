import { afterEach, expect, test, vi } from "vitest";
import { parseAddresses } from "../address";
import {
  buildDraft,
  composeFor,
  draftCompose,
  signatureText,
  swapSignature,
  withSignature,
} from "../compose";
import { account, message } from "./fixtures";

const host = vi.hoisted(() => ({
  send: vi.fn(),
  save: vi.fn(),
  remove: vi.fn(),
  schedule: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailSend: host.send,
    mailSaveDraft: host.save,
    mailDeleteDraft: host.remove,
    mailScheduleSend: host.schedule,
  });
});

const { AUTOSAVE_DELAY_MS, ComposeSession } = await import("../compose.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });

afterEach(() => {
  host.send.mockReset();
  host.save.mockReset();
  host.remove.mockReset();
  host.schedule.mockReset();
  vi.useRealTimers();
});

const original = {
  header: message(4, {
    subject: "Plan",
    message_id: "<m4@x>",
    references: ["<m1@x>"],
    from: [{ name: "Ann", email: "ann@x.org" }],
    to: [
      { name: null, email: "me@example.com" },
      { name: null, email: "bob@x.org" },
    ],
    cc: [{ name: null, email: "cy@x.org" }],
  }),
  reply_to: [],
  text: "Line one\r\n\r\nLine two",
  html: null,
  truncated: false,
  attachments: [],
  inline_images: [],
  invitations: [],
};

test("reply addresses the sender, quotes the text and threads the headers", () => {
  const f = composeFor(
    "reply",
    account("a1", { email: "me@example.com", signature: "Me" }),
    original,
  );
  expect(f.to).toBe("Ann <ann@x.org>");
  expect(f.cc).toBe("");
  expect(f.subject).toBe("Re: Plan");
  expect(f.in_reply_to).toBe("<m4@x>");
  expect(f.references).toEqual(["<m1@x>", "<m4@x>"]);
  expect(f.text).toContain("> Line one\n>\n> Line two");
  expect(f.text.indexOf("-- \nMe")).toBeLessThan(f.text.indexOf("> Line one"));
});

test("the reply's quote line writes the date day.month.year and the time 24-hour (T-738)", () => {
  const sent = new Date(2026, 11, 9, 21, 36, 31).getTime() / 1000;
  const f = composeFor("reply", account("a1", { email: "me@example.com" }), {
    ...original,
    header: { ...original.header, date: sent },
  });
  expect(f.text).toContain("09.12.2026 21:36, Ann <ann@x.org> wrote:\n> Line one");
});

test("reply all adds the others once and never the account itself", () => {
  const f = composeFor("reply_all", account("a1", { email: "ME@example.com" }), original);
  expect(f.to).toBe("Ann <ann@x.org>");
  expect(f.cc).toBe("bob@x.org, cy@x.org");
});

test("a Reply-To header wins, and replying to oneself keeps the recipient", () => {
  const withReplyTo = { ...original, reply_to: [{ name: null, email: "list@x.org" }] };
  expect(composeFor("reply", account("a1"), withReplyTo).to).toBe("list@x.org");
  const own = {
    ...original,
    header: { ...original.header, from: [{ name: null, email: "me@example.com" }] },
  };
  expect(composeFor("reply", account("a1", { email: "me@example.com" }), own).to).toBe(
    "me@example.com",
  );
});

test("forward quotes the original with its headers and has no recipients", () => {
  const f = composeFor("forward", account("a1"), original);
  expect(f.subject).toBe("Fwd: Plan");
  expect(f.to).toBe("");
  expect(f.text).toContain("---------- Forwarded message ----------");
  expect(f.text).toContain("Subject: Plan");
  expect(f.text).toContain("Line two");
  expect(f.in_reply_to).toBeNull();
});

test("signatures are inserted once and swapped with the From account", () => {
  expect(withSignature("hi", "Sig")).toBe("hi\n-- \nSig\n");
  expect(withSignature("hi\n-- \nSig\n", "Sig")).toBe("hi\n-- \nSig\n");
  expect(swapSignature("hi\n-- \nOld\n", "Old", "New")).toBe("hi\n-- \nNew\n");
  expect(swapSignature("hi\n-- \nOld\n", "Old", "")).toBe("hi");
  expect(swapSignature("hi", "", "New")).toBe("hi\n-- \nNew\n");
});

test("recipient fields accept names, quotes, commas and semicolons, and report bad entries", () => {
  expect(parseAddresses('"Doe, Jo" <jo@x.org>; b@x.org, nonsense, c@@x.org')).toEqual({
    addresses: [
      { name: "Doe, Jo", email: "jo@x.org" },
      { name: null, email: "b@x.org" },
    ],
    invalid: ["nonsense", "c@@x.org"],
  });
});

test("a draft needs a recipient to send, valid addresses and attachments within the cap", () => {
  const fields = { ...composeFor("new", account("a1")), to: "a@x.org", subject: "  S " };
  expect(buildDraft({ ...fields, to: "" }, [], [], true)).toMatchObject({
    ok: false,
    problem: "no_recipient",
  });
  expect(buildDraft({ ...fields, to: "" }, [], [], false).ok).toBe(true);
  expect(buildDraft({ ...fields, cc: "bad" }, [], [], true)).toMatchObject({
    ok: false,
    problem: "invalid_address",
    invalid: ["bad"],
  });
  expect(buildDraft(fields, [], [30 * 1024 * 1024], true)).toMatchObject({
    ok: false,
    problem: "too_large",
  });
  const good = buildDraft(fields, [], [], true);
  expect(good.ok && good.draft.subject).toBe("S");
});

const session = () =>
  new ComposeSession(
    {
      ...composeFor("new", account("a1", { signature: "A1" })),
      to: "x@y.org",
      subject: "S",
      text: "body",
    },
    () => [account("a1", { signature: "A1" }), account("a2", { signature: "A2" })],
  );

test("sent is claimed only after the server answered, and a failure keeps the message", async () => {
  const compose = session();
  let release!: (value: unknown) => void;
  host.send.mockReturnValueOnce(new Promise((resolve) => (release = resolve)));
  const sending = compose.send();
  expect(compose.state).toBe("sending");
  release({ status: "ok", data: { sent: true, saved_copy: false } });
  await sending;
  expect(compose.state).toBe("sent");
  expect(compose.savedCopy).toBe(false);

  const failing = session();
  host.send.mockReturnValueOnce(err("auth_failed"));
  expect(await failing.send()).toBe(false);
  expect(failing.state).toBe("failed");
  expect(failing.failure).toBe("auth_failed");
  expect(failing.text).toContain("body");
  failing.edited();
  expect(failing.state).toBe("editing");
});

test("a send that times out is a failure with an unknown outcome, never sent", async () => {
  vi.useFakeTimers();
  const compose = session();
  host.send.mockReturnValueOnce(new Promise(() => {}));
  const sending = compose.send();
  await vi.advanceTimersByTimeAsync(91_000);
  await sending;
  expect(compose.state).toBe("failed");
  expect(compose.unknownOutcome).toBe(true);
  vi.useRealTimers();
});

test("saving a draft marks it saved until the next edit, and refuses invalid recipients", async () => {
  const compose = session();
  host.save.mockReturnValueOnce(ok("d1@example.com"));
  expect(await compose.saveDraft()).toBe(true);
  expect(compose.saved).toBe(true);
  compose.edited();
  expect(compose.saved).toBe(false);
  compose.to = "broken";
  expect(await compose.saveDraft()).toBe(false);
  expect(compose.problem).toBe("invalid_address");
  expect(host.save).toHaveBeenCalledTimes(1);
});

test("a refused draft save is reported as not saved, and a later send failure as not sent", async () => {
  const compose = session();
  host.save.mockReturnValueOnce(err("missing_key"));
  expect(await compose.saveDraft()).toBe(false);
  expect(compose.state).toBe("failed");
  expect(compose.failure).toBe("missing_key");
  expect(compose.failedSave).toBe(true);
  host.send.mockReturnValueOnce(err("missing_key"));
  expect(await compose.send()).toBe(false);
  expect(compose.failedSave).toBe(false);
  // A quiet (automatic) save that fails leaves the visible failure alone.
  host.save.mockReturnValueOnce(err("missing_key"));
  expect(await compose.saveDraft({ quiet: true })).toBe(false);
  expect(compose.failedSave).toBe(false);
  expect(compose.autosaveFailed).toBe(true);
});

test("changing From swaps the signature; attachments are capped and removable", async () => {
  const compose = session();
  compose.setAccount("a2");
  expect(compose.account).toBe("a2");
  expect(compose.text).toContain("-- \nA2");
  expect(compose.text).not.toContain("A1");
  const file = new File([new Uint8Array([1, 2, 3])], "../evil/a.txt", { type: "text/plain" });
  expect(await compose.attach(file)).toBe(true);
  expect(compose.attachments[0]).toMatchObject({
    filename: ".._evil_a.txt",
    size: 3,
    data_base64: "AQID",
  });
  compose.detach(0);
  expect(compose.attachments).toEqual([]);
  const big = {
    size: 16 * 1024 * 1024,
    name: "b",
    type: "",
    arrayBuffer: () => Promise.reject(new Error("never")),
  } as unknown as File;
  expect(await compose.attach(big)).toBe(false);
  expect(compose.problem).toBe("attachment_too_large");
});

test("a quiet pause after an edit stores the draft, and the next save replaces that copy", async () => {
  vi.useFakeTimers();
  const compose = session();
  host.save.mockReturnValueOnce(ok("d1@example.com")).mockReturnValueOnce(ok("d2@example.com"));
  compose.edited();
  await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS - 100);
  expect(host.save).not.toHaveBeenCalled();
  compose.edited();
  await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS + 10);
  expect(host.save).toHaveBeenCalledTimes(1);
  expect(host.save.mock.calls[0]![2]).toBeNull();
  expect(compose.saved).toBe(true);
  expect(compose.state).toBe("editing");
  compose.text = "changed";
  compose.edited();
  await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS + 10);
  expect(host.save.mock.calls[1]![2]).toBe("d1@example.com");
  expect(compose.stored).toBe(true);
});

test("an automatic save that fails stays quiet and a manual save still works", async () => {
  vi.useFakeTimers();
  const compose = session();
  host.save.mockReturnValueOnce(err("unavailable")).mockReturnValueOnce(ok("d1@example.com"));
  compose.edited();
  await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS + 10);
  expect(compose.autosaveFailed).toBe(true);
  expect(compose.state).toBe("editing");
  expect(compose.failure).toBeNull();
  expect(await compose.saveDraft()).toBe(true);
  expect(compose.autosaveFailed).toBe(false);
});

test("closing stores unsaved text, discarding removes the stored copy, sending removes it too", async () => {
  const closing = session();
  host.save.mockReturnValueOnce(ok("d1@example.com"));
  expect(await closing.flush()).toBe(true);
  expect(host.save).toHaveBeenCalledTimes(1);
  expect(await closing.flush()).toBe(true);
  expect(host.save).toHaveBeenCalledTimes(1);

  host.remove.mockReturnValue(ok(null));
  await closing.discard();
  expect(host.remove).toHaveBeenCalledExactlyOnceWith("a1", "d1@example.com");
  expect(closing.stored).toBe(false);

  const sending = session();
  host.save.mockReturnValueOnce(ok("d2@example.com"));
  await sending.saveDraft();
  host.send.mockReturnValueOnce(ok({ sent: true, saved_copy: true }));
  expect(await sending.send()).toBe(true);
  expect(host.remove).toHaveBeenLastCalledWith("a1", "d2@example.com");
});

test("discarding a message that was never stored asks the server nothing", async () => {
  const compose = session();
  await compose.discard();
  expect(host.remove).not.toHaveBeenCalled();
});

test("an HTML signature is sent as its text in plain and Markdown messages", () => {
  const html = account("a1", {
    signature: "<p><b>Ann</b> &amp; Co<br>Tel&nbsp;1</p><script>x()</script><div>&#x263A;</div>",
    signature_format: "html",
  });
  expect(signatureText(html)).toBe("Ann & Co\nTel 1\n\u263a");
  expect(composeFor("new", html).text).toBe("\n-- \nAnn & Co\nTel 1\n\u263a\n");
  // Text and Markdown signatures are used as written.
  const markdown = account("a1", { signature: "**Ann**", signature_format: "markdown" });
  expect(signatureText(markdown)).toBe("**Ann**");
  expect(signatureText(account("a1", { signature: "<b>x</b>" }))).toBe("<b>x</b>");
});

test("Send waits the undo window: Undo keeps the message, the end of the wait sends it", async () => {
  vi.useFakeTimers();
  const undone = session();
  const waiting = undone.send({ undoSeconds: 5 });
  expect(undone.state).toBe("waiting");
  expect(undone.busy).toBe(true);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(undone.waitLeft).toBe(3);
  undone.undoSend();
  expect(await waiting).toBe(false);
  expect(undone.state).toBe("editing");
  await vi.advanceTimersByTimeAsync(10_000);
  expect(host.send).not.toHaveBeenCalled();

  const sent = session();
  host.send.mockReturnValueOnce(ok({ sent: true, saved_copy: true }));
  const later = sent.send({ undoSeconds: 5 });
  await vi.advanceTimersByTimeAsync(4_000);
  expect(host.send).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1_000);
  expect(await later).toBe(true);
  expect(host.send).toHaveBeenCalledOnce();
  expect(sent.state).toBe("sent");
  vi.useRealTimers();
});

test("closing during the undo window sends at once; disposing without closing never sends", async () => {
  vi.useFakeTimers();
  const closing = session();
  host.send.mockReturnValueOnce(ok({ sent: true, saved_copy: true }));
  void closing.send({ undoSeconds: 30 });
  expect(await closing.flush()).toBe(true);
  expect(host.send).toHaveBeenCalledOnce();
  expect(host.save).not.toHaveBeenCalled();

  const dropped = session();
  const waiting = dropped.send({ undoSeconds: 30 });
  dropped.dispose();
  expect(await waiting).toBe(false);
  await vi.advanceTimersByTimeAsync(31_000);
  expect(host.send).toHaveBeenCalledOnce();
  vi.useRealTimers();
});

test("Send later stores the message for its time and removes the draft copy", async () => {
  const compose = session();
  host.save.mockReturnValueOnce(ok("d3@example.com"));
  await compose.saveDraft();
  host.schedule.mockReturnValueOnce(ok("s1"));
  host.remove.mockReturnValue(ok(null));
  const at = new Date("2030-01-02T08:00:00Z");
  expect(await compose.schedule(at)).toBe(true);
  expect(host.schedule).toHaveBeenCalledWith(
    "a1",
    expect.objectContaining({ subject: "S" }),
    Math.floor(at.getTime() / 1000),
  );
  expect(compose.state).toBe("scheduled");
  expect(compose.scheduledAt).toBe(Math.floor(at.getTime() / 1000));
  expect(compose.done).toBe(true);
  expect(host.send).not.toHaveBeenCalled();
  expect(host.remove).toHaveBeenLastCalledWith("a1", "d3@example.com");

  const refused = session();
  host.schedule.mockReturnValueOnce(err("too_large"));
  expect(await refused.schedule(at)).toBe(false);
  expect(refused.state).toBe("failed");
  expect(refused.failure).toBe("too_large");
});

test("a stored draft goes back to the compose pane as written, plain unless it has its own HTML", () => {
  const header = message(9, {
    subject: "Plan",
    to: [{ name: "Bob", email: "bob@example.com" }],
    cc: [],
    in_reply_to: "<orig@x>",
    references: ["<orig@x>"],
  });
  const body = {
    header,
    reply_to: [],
    text: "Hi Bob,\r\n\r\nsee you & bye",
    html: "<html><body>Hi Bob,<br/><br/>see you &amp; bye</body></html>",
    truncated: false,
    attachments: [],
    inline_images: [],
    invitations: [],
  };
  const plain = draftCompose("a1", body);
  expect(plain).toMatchObject({
    account: "a1",
    subject: "Plan",
    text: "Hi Bob,\n\nsee you & bye",
    format: "plain",
    html: null,
    in_reply_to: "<orig@x>",
    references: ["<orig@x>"],
    draft_id: "<m9@x>",
  });
  expect(plain.to).toContain("bob@example.com");

  const rich = draftCompose("a1", {
    ...body,
    html: "<p>Hi <b>Bob</b>,</p><p>see you &amp; bye</p><p>PS: bring the plan</p>",
  });
  expect(rich.format).toBe("rich");
  expect(rich.html).toContain("<b>Bob</b>");

  const htmlOnly = draftCompose("a1", { ...body, text: null, html: "<p>Only <i>HTML</i></p>" });
  expect(htmlOnly).toMatchObject({ format: "rich", text: "Only HTML" });
});

test("a draft set to encrypt goes to the host with its protection, to be stored encrypted (T-751)", async () => {
  const compose = session();
  compose.protection = { protocol: "openpgp", sign: true, encrypt: true };
  host.save.mockReturnValueOnce(ok("d1@example.com"));
  expect(await compose.saveDraft()).toBe(true);
  expect(host.save.mock.calls[0]![1]).toMatchObject({
    protection: { protocol: "openpgp", sign: true, encrypt: true },
  });
});
