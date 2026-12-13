import type { MailAttachmentV1 } from "$shared/ipc/bindings";

/** A Content-ID as the sanitiser matches it: without its angle brackets. */
const bare = (id: string) => id.trim().replace(/^<|>$/gu, "");

/** The `cid:` addresses the HTML points at, as the sanitiser reads them. */
function referencedIds(html: string): Set<string> {
  const ids = new Set<string>();
  for (const match of html.matchAll(/\bcid:<?([^\s"'<>]+)/giu)) {
    const id = bare(match[1] ?? "");
    if (id) ids.add(id);
  }
  return ids;
}

/**
 * The files to list under a message (T-799). A picture the HTML itself shows
 * by `cid:` (a signature logo, a pasted screenshot such as `image001.png`) is
 * part of the text, not a file, so it is left out; it is left out only when
 * the body really draws it, so nothing the person cannot see is ever hidden.
 * A picture with a Content-ID that the HTML does not use, or one the reader
 * cannot draw (too large, an unsafe type), stays listed.
 *
 * `drawn` holds the pictures the sanitiser can show, by bare Content-ID.
 */
export function listedAttachments(
  attachments: readonly MailAttachmentV1[],
  drawn: ReadonlyMap<string, unknown>,
  html: string | null,
): MailAttachmentV1[] {
  if (!html || drawn.size === 0) return [...attachments];
  const used = referencedIds(html);
  return attachments.filter((attachment) => {
    const id = attachment.content_id ? bare(attachment.content_id) : "";
    return !(id && drawn.has(id) && used.has(id));
  });
}
