import { expect, test } from "vitest";
import { message } from "./fixtures";
import { mergeHits } from "../search-hits";
import { rowKey, type MailRow } from "../thread";

const row = (folder: string, uid: number, date: number): MailRow => ({
  key: rowKey("a1", folder, uid),
  account: "a1",
  folder,
  message: message(uid, { date }),
});

test("a folder's hits keep every shown row in place and go after them, newest first (T-777)", () => {
  const shown = [row("INBOX", 5, 50), row("INBOX", 4, 40)];
  const fresh = row("INBOX", 5, 50);
  const merged = mergeHits(shown, [row("Sent", 1, 10), fresh, row("Sent", 9, 90)]);
  expect(merged.map((r) => r.key)).toEqual(["a1/INBOX/5", "a1/INBOX/4", "a1/Sent/9", "a1/Sent/1"]);
  // The server's copy takes the saved row's place; the others stay as they were.
  expect(merged[0]).toBe(fresh);
  expect(merged[1]).toBe(shown[1]);
  // The shown rows are not changed in place.
  expect(shown.map((r) => r.key)).toEqual(["a1/INBOX/5", "a1/INBOX/4"]);
});

test("a hit named twice is one row, and no hits change nothing (T-777)", () => {
  expect(mergeHits([], [row("Sent", 2, 20), row("Sent", 2, 20)])).toHaveLength(1);
  const shown = [row("INBOX", 5, 50)];
  expect(mergeHits(shown, [])).toEqual(shown);
  expect(mergeHits([], [])).toEqual([]);
});
