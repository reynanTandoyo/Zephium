import { expect, test } from "vitest";
import type { MailAttachmentV1 } from "$shared/ipc/bindings";
import { listedAttachments } from "../lib/attachments";

const file = (part: number, filename: string, content_id: string | null = null, inline = false) =>
  ({
    part,
    filename,
    content_type: "image/png",
    size: 2048,
    content_id,
    inline,
  }) satisfies MailAttachmentV1;

const drawn = new Map([
  ["image001.png@01D9", "data:image/png;base64,AA=="],
  ["logo@x", "data:image/png;base64,AA=="],
]);

test("a picture the HTML draws by cid is not listed as a file (T-799)", () => {
  const files = [
    file(2, "image001.png", "<image001.png@01D9>"),
    file(3, "image.png", "logo@x", true),
    file(4, "report.pdf"),
  ];
  const html = "<p>Hi</p><img src=\"cid:image001.png@01D9\"><img src='CID:<logo@x>'>";
  expect(listedAttachments(files, drawn, html).map((f) => f.filename)).toEqual(["report.pdf"]);
});

test("a picture with a Content-ID that the HTML does not use stays listed", () => {
  const files = [file(2, "image001.png", "<image001.png@01D9>", true), file(3, "a.pdf")];
  expect(listedAttachments(files, drawn, "<p>No pictures</p>")).toEqual(files);
});

test("a referenced picture the reader cannot draw stays listed, so it is never lost", () => {
  const files = [file(2, "huge.png", "<big@x>", true)];
  expect(listedAttachments(files, drawn, '<img src="cid:big@x">')).toEqual(files);
  // No drawable pictures at all, or a plain-text message: everything is listed.
  expect(listedAttachments(files, new Map(), '<img src="cid:big@x">')).toEqual(files);
  expect(
    listedAttachments([file(2, "image001.png", "image001.png@01D9")], drawn, null),
  ).toHaveLength(1);
});

test("malformed Content-IDs and cid references hide nothing", () => {
  const files = [file(2, "a.png", "<>"), file(3, "b.png", "   "), file(4, "c.png", null)];
  expect(
    listedAttachments(files, new Map([["", "x"]]), '<img src="cid:"><img src="cid:<>">'),
  ).toEqual(files);
});
