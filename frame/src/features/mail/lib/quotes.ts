/**
 * Folds the quoted history at the end of a plain-text message (T-707). Only
 * a trailing block is folded, so a reply written between quoted lines stays
 * whole. The quote starts at a reply header ("On … wrote:", its usual
 * translations, an Outlook "Original Message" line) or at a run of lines
 * that start with ">".
 */

/** Reply headers in the app's languages, matched on one line. */
const REPLY_HEADER = new RegExp(
  [
    String.raw`^On .{4,200} wrote:\s*$`,
    String.raw`^Am .{4,200} schrieb .{0,200}:\s*$`,
    String.raw`^Le .{4,200} a écrit\s*:\s*$`,
    String.raw`^El .{4,200} escribió:\s*$`,
    String.raw`^Il .{4,200} ha scritto:\s*$`,
    String.raw`^Em .{4,200} escreveu:\s*$`,
    String.raw`^-{2,}\s*(Original Message|Ursprüngliche Nachricht|Message d'origine|Mensaje original|Messaggio originale|Mensagem original)\s*-{2,}\s*$`,
    String.raw`^_{10,}\s*$`,
  ].join("|"),
  "iu",
);

/** Lines read when looking for a quote, so a huge body stays cheap. */
const MAX_SCAN_LINES = 4000;

export type SplitText = { fresh: string; quoted: string | null };

function quotedLine(line: string) {
  return line.trimStart().startsWith(">");
}

/** The new text and the trailing quoted history, or no quote. */
export function splitQuoted(text: string): SplitText {
  const lines = text.split(/\r?\n/u);
  if (lines.length > MAX_SCAN_LINES) return { fresh: text, quoted: null };
  let start = -1;
  for (let at = 0; at < lines.length; at++) {
    const line = lines[at]!;
    if (REPLY_HEADER.test(line.trim())) {
      start = at;
      break;
    }
    if (quotedLine(line)) {
      // A ">" run counts only when every non-blank line after it is quoted too.
      const rest = lines.slice(at);
      if (rest.every((later) => !later.trim() || quotedLine(later))) start = at;
      break;
    }
  }
  if (start <= 0) return { fresh: text, quoted: null };
  const fresh = lines.slice(0, start).join("\n").replace(/\s+$/u, "");
  const quoted = lines.slice(start).join("\n");
  if (!fresh.trim() || !quoted.trim()) return { fresh: text, quoted: null };
  return { fresh, quoted };
}
