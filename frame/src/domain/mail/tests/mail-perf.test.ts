import { expect, test } from "vitest";
import { sanitizeMailHtml, type MailRow } from "..";
import { buildThreads } from "../thread";
import { MAIL_PERF_BUDGETS } from "./perf-budgets";

const SLACK = Number(process.env.PERF_SLACK ?? "3") || 3;

function medianMs(runs: number, fn: () => void): number {
  const samples: number[] = [];
  for (let i = 0; i < runs; i++) {
    const t0 = performance.now();
    fn();
    samples.push(performance.now() - t0);
  }
  samples.sort((a, b) => a - b);
  return samples[Math.floor(samples.length / 2)]!;
}

function makeRows(count: number): MailRow[] {
  const rows: MailRow[] = new Array(count);
  for (let i = 0; i < count; i++) {
    rows[i] = {
      key: `a1:INBOX:${i + 1}`,
      account: "a1",
      folder: "INBOX",
      message: {
        uid: i + 1,
        message_id: `<m${i}@example.com>`,
        in_reply_to: i > 0 && i % 5 !== 0 ? `<m${i - 1}@example.com>` : null,
        references: [],
        subject: `Subject ${Math.floor(i / 5)}`,
        from: [{ name: "Sender", address: "sender@example.com" }],
        to: [{ name: "Me", address: "me@example.com" }],
        cc: [],
        date: 1_700_000_000 + i * 60,
        size: 1024,
        flags: { seen: i % 2 === 0, flagged: false, answered: false, draft: false, deleted: false },
        has_attachments: false,
        snippet: "",
      },
    };
  }
  return rows;
}

test("buildThreads on 10000 rows meets budget", () => {
  const rows = makeRows(MAIL_PERF_BUDGETS.listRows);
  const med = medianMs(5, () => {
    const threads = buildThreads(rows);
    expect(threads.length).toBeGreaterThan(0);
  });
  console.info(`mail-perf buildThreads(10000) median=${med.toFixed(2)}ms`);
  expect(med).toBeLessThan(MAIL_PERF_BUDGETS.folderOpenFromCacheMs * SLACK);
});

test("sanitizeMailHtml on 500 KB HTML meets budget", () => {
  const chunk = '<p>Hello <strong>world</strong> <a href="https://example.com">link</a></p>';
  const html = chunk.repeat(Math.ceil((500 * 1024) / chunk.length));
  const med = medianMs(5, () => {
    const res = sanitizeMailHtml(html);
    expect(res.html.length).toBeGreaterThan(0);
  });
  console.info(`mail-perf sanitizeMailHtml(500KB) median=${med.toFixed(2)}ms`);
  expect(med).toBeLessThan(MAIL_PERF_BUDGETS.messageOpenCachedMs * SLACK);
});
