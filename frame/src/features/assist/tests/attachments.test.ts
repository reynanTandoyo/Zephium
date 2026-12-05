import { expect, test } from "vitest";
import type { PageAssistAttachmentV1 } from "$shared/ipc/bindings";
import { attachmentText, mailLabel } from "../lib/attachments";

test("a sent mail chip says how much mail, per scope", () => {
  expect(mailLabel("message", 1)).toBe("This email");
  expect(mailLabel("thread", 7)).toBe("This conversation");
  expect(mailLabel("selection", 12)).toBe("Emails: 12");
});

test("a mail chip carries no mail text, only its scope and count", () => {
  const mail: PageAssistAttachmentV1 = { kind: "mail", scope: "selection", count: 3 };
  // The contract has no subject, sender or body field to show.
  expect(Object.keys(mail).sort()).toEqual(["count", "kind", "scope"]);
  expect(attachmentText(mail)).toBe("Emails: 3");
});

test("page, element and selection chips keep their own words", () => {
  expect(attachmentText({ kind: "page", tab: "t1", host: "a.example", title: "A page" })).toBe(
    "A page",
  );
  expect(
    attachmentText({ kind: "element", tab: "t1", pick: "p1", label: "Story list", host: "a" }),
  ).toBe("Story list");
  expect(attachmentText({ kind: "selection", tab: "t1", excerpt: "The start", host: "a" })).toBe(
    "The start",
  );
});
