import { expect, test } from "vitest";
import { splitQuoted } from "../lib/quotes";

test("a trailing reply header folds everything after it", () => {
  const text =
    "Sounds good.\n\nOn Mon, 1 Jan 2024 at 10:00, Ann <ann@example.org> wrote:\n> Lunch?\n> A";
  expect(splitQuoted(text)).toEqual({
    fresh: "Sounds good.",
    quoted: "On Mon, 1 Jan 2024 at 10:00, Ann <ann@example.org> wrote:\n> Lunch?\n> A",
  });
});

test("translated headers and Outlook separators are found", () => {
  expect(splitQuoted("Ja.\nAm 1. Jan. 2024 schrieb Ann <a@b.de>:\n> x").quoted).toMatch(/^Am/u);
  expect(splitQuoted("Oui.\nLe lun. 1 janv. 2024, Ann a écrit :\n> x").quoted).toMatch(/^Le/u);
  expect(splitQuoted("OK\r\n-----Original Message-----\r\nFrom: Ann\r\nSubject: x").quoted).toMatch(
    /^-----Original/u,
  );
});

test("a trailing run of quoted lines folds; an interleaved reply stays whole", () => {
  expect(splitQuoted("Yes.\n\n> Are you coming?\n>\n> Ann").fresh).toBe("Yes.");
  const inline = "> Question one?\nAnswer one.\n> Question two?\nAnswer two.";
  expect(splitQuoted(inline)).toEqual({ fresh: inline, quoted: null });
});

test("a message that is only a quote, or has none, is left alone", () => {
  expect(splitQuoted("> only quoted\n> text")).toEqual({
    fresh: "> only quoted\n> text",
    quoted: null,
  });
  expect(splitQuoted("Just text.\nTwo lines.")).toEqual({
    fresh: "Just text.\nTwo lines.",
    quoted: null,
  });
});
