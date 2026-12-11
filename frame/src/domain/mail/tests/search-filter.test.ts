import { expect, test } from "vitest";
import {
  activeFilters,
  combinedQuery,
  emptySearchFilter,
  filterQuery,
  keepsThread,
} from "../search-filter";

test("the filter becomes the search operators, quoted and in a fixed order (T-746)", () => {
  const filter = {
    ...emptySearchFilter(),
    from: "ann",
    to: "Bob Smith",
    subject: 'Q3 "plan"',
    body: "budget",
    attachments: true,
    after: "2026-12-01",
    before: "2026-12-31",
  };
  expect(filterQuery(filter)).toBe(
    'from:ann to:"Bob Smith" subject:"Q3 plan" body:budget has:attachment after:2026-12-01 before:2027-01-01',
  );
  expect(combinedQuery("  invoice ", { ...emptySearchFilter(), from: "ann" })).toBe(
    "invoice from:ann",
  );
  expect(combinedQuery("invoice", emptySearchFilter())).toBe("invoice");
  expect(combinedQuery("", emptySearchFilter())).toBe("");
});

test("blank words and malformed days add nothing, and a word is bounded", () => {
  const filter = { ...emptySearchFilter(), from: "  ", after: "1.12.2026", before: "x" };
  expect(filterQuery(filter)).toBe("");
  expect(filterQuery({ ...emptySearchFilter(), body: "a".repeat(100) })).toBe(
    `body:${"a".repeat(64)}`,
  );
});

test("the count names each part once, the date range as one", () => {
  expect(activeFilters(emptySearchFilter())).toBe(0);
  expect(
    activeFilters({
      ...emptySearchFilter(),
      from: "ann",
      after: "2026-12-01",
      before: "2026-12-31",
      unread: true,
    }),
  ).toBe(3);
});

test("unread and flagged keep only such conversations", () => {
  const unread = { ...emptySearchFilter(), unread: true };
  const flagged = { ...emptySearchFilter(), flagged: true };
  expect(keepsThread(unread, { unread: 1, flagged: false })).toBe(true);
  expect(keepsThread(unread, { unread: 0, flagged: true })).toBe(false);
  expect(keepsThread(flagged, { unread: 0, flagged: true })).toBe(true);
  expect(keepsThread(flagged, { unread: 2, flagged: false })).toBe(false);
  expect(keepsThread(emptySearchFilter(), { unread: 0, flagged: false })).toBe(true);
});
