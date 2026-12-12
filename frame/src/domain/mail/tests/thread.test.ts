import { expect, test } from "vitest";
import type { MailMessageV1 } from "$shared/ipc/bindings";
import { message } from "./fixtures";
import { baseSubject, buildThreads, rowKey, ThreadIndex, type MailRow } from "../thread";

const row = (
  uid: number,
  over: Partial<MailMessageV1> = {},
  account = "a1",
  folder = "INBOX",
): MailRow => ({
  key: rowKey(account, folder, uid),
  account,
  folder,
  message: message(uid, over),
});

test("replies join their parent through In-Reply-To and References", () => {
  const rows = [
    row(1),
    row(2, { in_reply_to: "<m1@x>", references: ["<m1@x>"], subject: "Re: Subject 1" }),
    row(3, {
      references: ["<m1@x>", "<m2@x>"],
      in_reply_to: "<m2@x>",
      subject: "RE: Re: Subject 1",
    }),
    row(4),
  ];
  const threads = buildThreads(rows);
  expect(threads.map((t) => t.rows.map((r) => r.message.uid))).toEqual([[4], [1, 2, 3]]);
  expect(threads[1]!.subject).toBe("Subject 1");
  expect(threads[1]!.latest.message.uid).toBe(3);
});

test("a missing middle message still joins the ends through References", () => {
  const threads = buildThreads([
    row(1),
    row(3, { references: ["<m1@x>", "<gone@x>"], in_reply_to: "<gone@x>" }),
  ]);
  expect(threads).toHaveLength(1);
});

test("threads never cross accounts and unrelated equal subjects stay apart", () => {
  const threads = buildThreads([
    row(1, { subject: "Hello", message_id: "<same@x>" }, "a1"),
    row(2, { subject: "Hello", message_id: "<same@x>" }, "a2"),
    row(3, { subject: "Hello" }),
  ]);
  expect(threads).toHaveLength(3);
});

test("a copy of one message in two folders is one entry, and cycles terminate", () => {
  const copy = buildThreads([row(1, {}, "a1", "INBOX"), row(1, {}, "a1", "Sent")]);
  expect(copy).toHaveLength(1);
  const loop = buildThreads([
    row(1, { in_reply_to: "<m2@x>" }),
    row(2, { in_reply_to: "<m1@x>" }),
    row(3, { in_reply_to: "<m3@x>" }),
  ]);
  expect(loop.map((t) => t.rows.length).sort()).toEqual([1, 2]);
});

test("a thread counts unread, flags and attachments across its messages", () => {
  const [thread] = buildThreads([
    row(1, {
      flags: { seen: false, flagged: false, answered: false, draft: false, deleted: false },
    }),
    row(2, {
      in_reply_to: "<m1@x>",
      has_attachments: true,
      flags: { seen: true, flagged: true, answered: false, draft: false, deleted: false },
    }),
  ]);
  expect(thread).toMatchObject({ unread: 1, flagged: true, attachments: true });
});

test("threads sort newest first and ignore case and brackets in ids", () => {
  const threads = buildThreads([
    row(1, { message_id: "<AbC@x>" }),
    row(9, { date: 5 }),
    row(2, { in_reply_to: "abc@X" }),
  ]);
  expect(threads.map((t) => t.latest.message.uid)).toEqual([2, 9]);
});

test("added in five pages, the index gives the threads a full build gives after every page", () => {
  // A fixed pseudo-random sequence (Park-Miller), so a failure is the same on every run.
  let seed = 7;
  const random = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  const pick = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)]!;
  const ids = Array.from({ length: 25 }, (_, n) => `<p${n}@x>`);
  const all: MailRow[] = [];
  const index = new ThreadIndex();
  let uid = 0;
  for (let page = 0; page < 5; page++) {
    const next: MailRow[] = [];
    for (let n = 0; n < 40; n++) {
      uid += 1;
      next.push(
        row(
          uid,
          {
            message_id: random() < 0.8 ? pick(ids) : null,
            in_reply_to: random() < 0.4 ? pick(ids) : null,
            references: random() < 0.3 ? [pick(ids), pick(ids)] : [],
            date: 50 + Math.floor(random() * 20),
            has_attachments: random() < 0.2,
            flags: {
              seen: random() < 0.5,
              flagged: random() < 0.1,
              answered: false,
              draft: false,
              deleted: false,
            },
          },
          random() < 0.5 ? "a1" : "a2",
          random() < 0.2 ? "Sent" : "INBOX",
        ),
      );
    }
    all.push(...next);
    index.add(next);
    expect(index.threads()).toEqual(buildThreads(all));
  }
});

test("adding a 50-row page to 10000 rows is fast (median, slack scaled)", () => {
  const slack = Number(process.env.PERF_SLACK ?? "3") || 3;
  const index = new ThreadIndex();
  index.add(
    Array.from({ length: 10_000 }, (_, n) =>
      row(n + 1, {
        message_id: `<b${n}@x>`,
        in_reply_to: n > 0 && n % 5 !== 0 ? `<b${n - 1}@x>` : null,
        date: 1000 + n,
      }),
    ),
  );
  index.threads();
  let next = 10_001;
  const samples: number[] = [];
  for (let run = 0; run < 7; run++) {
    const page = Array.from({ length: 50 }, () => {
      const id = next++;
      return row(id, { message_id: `<n${id}@x>`, date: 20_000 + id });
    });
    const started = performance.now();
    index.add(page);
    index.threads();
    samples.push(performance.now() - started);
  }
  samples.sort((a, b) => a - b);
  const median = samples[Math.floor(samples.length / 2)]!;
  expect(median, `50-row page median ${median.toFixed(2)} ms`).toBeLessThan(25 * slack);
});

test("sync adds the rows it has not seen and starts again when a row is gone", () => {
  const index = new ThreadIndex();
  const first = row(1);
  const reply = row(2, { in_reply_to: "<m1@x>" });
  expect(index.sync([first, reply])).toEqual(buildThreads([first, reply]));
  expect(index.sync([first])).toEqual(buildThreads([first]));
  expect(index.sync([first, reply])).toEqual(buildThreads([first, reply]));
  index.reset();
  expect(index.threads()).toEqual([]);
});

test("reply prefixes are removed in several languages", () => {
  expect(baseSubject("Re: AW: Fwd: Hello")).toBe("Hello");
  expect(baseSubject("WG: RE[2]: x")).toBe("x");
  expect(baseSubject("Reply to all")).toBe("Reply to all");
});

test("arrival order keeps threads as their rows came; newest first sorts them again (T-777)", () => {
  const index = new ThreadIndex();
  const inbox = [row(5, { date: 50 }), row(4, { date: 40 })];
  const keys = (order: "arrival" | "newest", rows: MailRow[]) =>
    index.sync(rows, order).map((thread) => thread.key);
  expect(keys("arrival", inbox)).toEqual(["a1/INBOX/5", "a1/INBOX/4"]);
  // A later folder's hits, newer than those shown, go below them.
  const sent = [...inbox, row(9, { date: 90 }, "a1", "Sent")];
  expect(keys("arrival", sent)).toEqual(["a1/INBOX/5", "a1/INBOX/4", "a1/Sent/9"]);
  // A reply that arrives later joins its thread, which keeps its place.
  const reply = row(10, { date: 100, in_reply_to: "<m4@x>" }, "a1", "Sent");
  const joined = index.sync([...sent, reply], "arrival");
  expect(joined.map((thread) => thread.rows.length)).toEqual([1, 2, 1]);
  expect(joined[1]!.latest.key).toBe("a1/Sent/10");
  // Without a search the same rows read newest first.
  expect(keys("newest", [...sent, reply])).toEqual(["a1/Sent/10", "a1/Sent/9", "a1/INBOX/5"]);
});
