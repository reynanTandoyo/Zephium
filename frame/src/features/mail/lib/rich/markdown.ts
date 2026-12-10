/**
 * Markdown and HTML for written mail (T-698). Everything here builds HTML
 * from parsed tokens and escapes all text, so the result is safe to show in
 * the app (the preview) and to send: no raw HTML from the writer passes
 * except a few inline tags (`u`, `mark`, `sub`, `sup`, `br` and a `span`
 * with one colour), and links keep only http(s) and mailto targets.
 */
import { Marked, type Token, type TokenizerExtension, type Tokens } from "marked";
import type { JSONContent } from "@tiptap/core";
import { MAX_TEX, texToMathML } from "./tex";

/** Longest Markdown source rendered; the rest is sent as written in the text part. */
const MAX_SOURCE = 400_000;

const escapeHtml = (text: string) =>
  text
    .replace(/&/gu, "&amp;")
    .replace(/</gu, "&lt;")
    .replace(/>/gu, "&gt;")
    .replace(/"/gu, "&quot;");

/** A link target that may be sent: http(s) or mailto, nothing else. */
export function safeHref(raw: string): string | null {
  const href = raw.trim();
  if (!/^(?:https?:\/\/|mailto:)/iu.test(href)) return null;
  try {
    const url = new URL(href);
    return url.protocol === "https:" || url.protocol === "http:" || url.protocol === "mailto:"
      ? href
      : null;
  } catch {
    return null;
  }
}

/** A colour the writer may give text: `#rrggbb` only. */
export const safeColor = (raw: string) => (/^#[0-9a-f]{6}$/iu.test(raw.trim()) ? raw.trim() : null);

const inlineMath: TokenizerExtension = {
  name: "inlineMath",
  level: "inline",
  start: (source) => {
    const at = source.indexOf("$");
    return at === -1 ? undefined : at;
  },
  tokenizer(source) {
    const match = /^\$(?!\s)([^$\n]{1,2000}?)(?<!\s)\$(?!\d)/u.exec(source);
    return match ? { type: "inlineMath", raw: match[0], text: match[1] } : undefined;
  },
};

const blockMath: TokenizerExtension = {
  name: "blockMath",
  level: "block",
  start: (source) => {
    const at = source.indexOf("$$");
    return at === -1 ? undefined : at;
  },
  tokenizer(source) {
    const match = /^\$\$([\s\S]{1,2000}?)\$\$[ \t]*(?:\n|$)/u.exec(source);
    return match ? { type: "blockMath", raw: match[0], text: match[1] } : undefined;
  },
};

const highlight: TokenizerExtension = {
  name: "highlight",
  level: "inline",
  start: (source) => {
    const at = source.indexOf("==");
    return at === -1 ? undefined : at;
  },
  tokenizer(source) {
    const match = /^==(?=\S)([\s\S]*?\S)==/u.exec(source);
    if (!match) return undefined;
    return {
      type: "highlight",
      raw: match[0],
      text: match[1],
      tokens: this.lexer.inlineTokens(match[1]!),
    };
  },
};

const lexer = new Marked({
  gfm: true,
  breaks: true,
  extensions: [blockMath, inlineMath, highlight],
});

/** Inline HTML the writer may use: the few tags the rich editor writes into Markdown. */
const INLINE_TAG =
  /^<(?:(\/?)(u|mark|sub|sup)|(br)\s*\/?|span\s+style="color:\s*(#[0-9a-f]{6});?"|(\/)span)>$/iu;

function inlineHtml(raw: string): string {
  const match = INLINE_TAG.exec(raw.trim());
  if (!match) return escapeHtml(raw);
  if (match[2]) return `<${match[1] ?? ""}${match[2].toLowerCase()}>`;
  if (match[3]) return "<br>";
  if (match[4]) return `<span style="color: ${match[4].toLowerCase()}">`;
  return "</span>";
}

function inline(tokens: readonly Token[] | undefined): string {
  let out = "";
  for (const token of tokens ?? []) {
    switch (token.type) {
      case "text": {
        const text = token as Tokens.Text;
        out += text.tokens?.length ? inline(text.tokens) : escapeHtml(text.text);
        break;
      }
      case "escape":
        out += escapeHtml((token as Tokens.Escape).text);
        break;
      case "strong":
        out += `<strong>${inline((token as Tokens.Strong).tokens)}</strong>`;
        break;
      case "em":
        out += `<em>${inline((token as Tokens.Em).tokens)}</em>`;
        break;
      case "del":
        out += `<s>${inline((token as Tokens.Del).tokens)}</s>`;
        break;
      case "codespan":
        out += `<code>${escapeHtml((token as Tokens.Codespan).text)}</code>`;
        break;
      case "br":
        out += "<br>";
        break;
      case "link": {
        const link = token as Tokens.Link;
        const href = safeHref(link.href);
        const label = inline(link.tokens);
        out += href ? `<a href="${escapeHtml(href)}">${label}</a>` : label;
        break;
      }
      case "image": {
        const image = token as Tokens.Image;
        out += escapeHtml(image.text || image.href);
        break;
      }
      case "html":
        out += inlineHtml((token as Tokens.HTML).raw);
        break;
      case "inlineMath":
        out += texToMathML((token as unknown as { text: string }).text);
        break;
      case "highlight":
        out += `<mark>${inline((token as unknown as { tokens: Token[] }).tokens)}</mark>`;
        break;
      default:
        out += escapeHtml(token.raw);
    }
  }
  return out;
}

function blocks(tokens: readonly Token[]): string {
  let out = "";
  for (const token of tokens) {
    switch (token.type) {
      case "space":
      case "def":
        break;
      case "paragraph":
        out += `<p>${inline((token as Tokens.Paragraph).tokens)}</p>`;
        break;
      case "text": {
        const text = token as Tokens.Text;
        out += text.tokens ? inline(text.tokens) : escapeHtml(text.text);
        break;
      }
      case "heading": {
        const heading = token as Tokens.Heading;
        const level = Math.min(Math.max(heading.depth, 1), 6);
        out += `<h${level}>${inline(heading.tokens)}</h${level}>`;
        break;
      }
      case "blockquote":
        out += `<blockquote>${blocks((token as Tokens.Blockquote).tokens)}</blockquote>`;
        break;
      case "list": {
        const list = token as Tokens.List;
        const tag = list.ordered ? "ol" : "ul";
        const start =
          list.ordered && typeof list.start === "number" && list.start !== 1
            ? ` start="${list.start}"`
            : "";
        const items = list.items.map((item) => {
          const body = blocks(item.tokens);
          return `<li>${item.task ? (item.checked ? "☑ " : "☐ ") : ""}${body}</li>`;
        });
        out += `<${tag}${start}>${items.join("")}</${tag}>`;
        break;
      }
      case "code": {
        const code = token as Tokens.Code;
        out += `<pre><code>${escapeHtml(code.text)}</code></pre>`;
        break;
      }
      case "hr":
        out += "<hr>";
        break;
      case "table": {
        const table = token as Tokens.Table;
        const cell = (tag: "th" | "td", content: Tokens.TableCell) =>
          `<${tag}>${inline(content.tokens)}</${tag}>`;
        const head = `<tr>${table.header.map((c) => cell("th", c)).join("")}</tr>`;
        const rows = table.rows.map((r) => `<tr>${r.map((c) => cell("td", c)).join("")}</tr>`);
        out += `<table><thead>${head}</thead><tbody>${rows.join("")}</tbody></table>`;
        break;
      }
      case "blockMath":
        out += texToMathML((token as unknown as { text: string }).text, true);
        break;
      default:
        out += `<p>${escapeHtml(token.raw)}</p>`;
    }
  }
  return out;
}

/** Safe HTML for Markdown source. */
export function renderMarkdown(source: string): string {
  return blocks(lexer.lexer(source.slice(0, MAX_SOURCE)));
}

// --- The rich editor's document as Markdown -----------------------------------

type Mark = NonNullable<JSONContent["marks"]>[number];

/** Marks open outermost first, so runs nest the same way every time. */
const ORDER = ["link", "textColor", "highlight", "underline", "strike", "bold", "italic", "code"];

const markKey = (mark: Mark) =>
  mark.type === "link"
    ? `link:${String(mark.attrs?.href ?? "")}`
    : mark.type === "textColor"
      ? `color:${String(mark.attrs?.color ?? "")}`
      : mark.type;

function opening(mark: Mark): string {
  switch (mark.type) {
    case "bold":
      return "**";
    case "italic":
      return "*";
    case "strike":
      return "~~";
    case "code":
      return "`";
    case "underline":
      return "<u>";
    case "highlight":
      return "==";
    case "textColor": {
      const color = safeColor(String(mark.attrs?.color ?? ""));
      return color ? `<span style="color: ${color.toLowerCase()}">` : "";
    }
    case "link":
      return safeHref(String(mark.attrs?.href ?? "")) ? "[" : "";
    default:
      return "";
  }
}

function closing(mark: Mark): string {
  switch (mark.type) {
    case "bold":
      return "**";
    case "italic":
      return "*";
    case "strike":
      return "~~";
    case "code":
      return "`";
    case "underline":
      return "</u>";
    case "highlight":
      return "==";
    case "textColor":
      return safeColor(String(mark.attrs?.color ?? "")) ? "</span>" : "";
    case "link": {
      const href = safeHref(String(mark.attrs?.href ?? ""));
      return href ? `](${href.replace(/[()\s]/gu, encodeURIComponent)})` : "";
    }
    default:
      return "";
  }
}

/**
 * Markdown that would otherwise turn plain text into formatting is escaped,
 * and only that: the text part stays readable (`snake_case`, `a = b`).
 */
const escapeText = (text: string) =>
  text
    .replace(/([\\`*[\]<])/gu, "\\$1")
    .replace(/(^|[^\p{L}\p{N}])_|_(?=[^\p{L}\p{N}]|$)/gu, (match) => match.replace("_", "\\_"))
    .replace(/~~/gu, "\\~\\~")
    .replace(/==/gu, "\\=\\=");

function inlineMarkdown(nodes: readonly JSONContent[] | undefined): string {
  let out = "";
  const open: Mark[] = [];
  const close = (from: number) => {
    while (open.length > from) out += closing(open.pop()!);
  };
  for (const node of nodes ?? []) {
    if (node.type === "hardBreak") {
      close(0);
      // The Markdown here keeps single newlines as line breaks (`breaks`).
      out += "\n";
      continue;
    }
    if (node.type !== "text" || !node.text) continue;
    const want = [...(node.marks ?? [])]
      .filter((mark) => ORDER.includes(mark.type))
      .sort((a, b) => ORDER.indexOf(a.type) - ORDER.indexOf(b.type));
    let same = 0;
    while (
      same < open.length &&
      same < want.length &&
      markKey(open[same]!) === markKey(want[same]!)
    ) {
      same += 1;
    }
    close(same);
    for (const mark of want.slice(same)) {
      out += opening(mark);
      open.push(mark);
    }
    const code = want.some((mark) => mark.type === "code");
    // Typing in the editor can leave no-break spaces; the text part wants plain ones.
    const value = node.text.replace(/\u00a0/gu, " ");
    out += code ? value.replace(/`/gu, "ˋ") : escapeText(value);
  }
  close(0);
  return out;
}

const indent = (text: string, by: string) =>
  text
    .split("\n")
    .map((line, at) => (at === 0 || !line ? line : by + line))
    .join("\n");

function blockMarkdown(node: JSONContent): string {
  const children = node.content ?? [];
  switch (node.type) {
    case "paragraph": {
      const text = inlineMarkdown(children);
      // A line that starts like a block construct stays a paragraph.
      return text.replace(/^(\s*)([#>+-]|\d+\.)(\s)/u, "$1\\$2$3");
    }
    case "heading": {
      const level = Math.min(Math.max(Number(node.attrs?.level ?? 1), 1), 6);
      return `${"#".repeat(level)} ${inlineMarkdown(children)}`;
    }
    case "blockquote":
      return children
        .map(blockMarkdown)
        .join("\n\n")
        .split("\n")
        .map((line) => (line ? `> ${line}` : ">"))
        .join("\n");
    case "bulletList":
      return children.map((item) => `- ${indent(listItem(item), "  ")}`).join("\n");
    case "orderedList": {
      const start = Number(node.attrs?.start ?? 1) || 1;
      return children
        .map((item, at) => {
          const marker = `${start + at}. `;
          return marker + indent(listItem(item), " ".repeat(marker.length));
        })
        .join("\n");
    }
    case "codeBlock": {
      const text = children.map((child) => child.text ?? "").join("");
      const fence = text.includes("```") ? "~~~" : "```";
      return `${fence}\n${text}\n${fence}`;
    }
    case "horizontalRule":
      return "---";
    case "signature": {
      const text = String(node.attrs?.text ?? "").trim();
      return text ? `-- \n${text}` : "";
    }
    default:
      return inlineMarkdown(children);
  }
}

function listItem(item: JSONContent): string {
  return (item.content ?? []).map(blockMarkdown).join("\n");
}

/** The rich editor's document as Markdown: the plain-text part of a rich message. */
export function docToMarkdown(doc: JSONContent): string {
  return (doc.content ?? [])
    .map(blockMarkdown)
    .join("\n\n")
    .replace(/\n{3,}/gu, "\n\n");
}

// --- Plain text into the rich editor -------------------------------------------

/**
 * Plain text as editor HTML, kept literally: blank lines part paragraphs,
 * single newlines stay line breaks, and `>`-quoted lines become a quote.
 */
export function plainToHtml(text: string, depth = 0): string {
  const lines = text.replace(/\r\n?/gu, "\n").split("\n");
  let out = "";
  let paragraph: string[] = [];
  let quote: string[] = [];
  const flushParagraph = () => {
    if (paragraph.length) out += `<p>${paragraph.map(escapeHtml).join("<br>")}</p>`;
    paragraph = [];
  };
  const flushQuote = () => {
    if (quote.length) {
      out +=
        depth < 8 ? `<blockquote>${plainToHtml(quote.join("\n"), depth + 1)}</blockquote>` : "";
    }
    quote = [];
  };
  for (const line of lines) {
    if (/^>/u.test(line)) {
      flushParagraph();
      quote.push(line.replace(/^> ?/u, ""));
    } else if (!line.trim()) {
      flushQuote();
      flushParagraph();
    } else {
      flushQuote();
      paragraph.push(line);
    }
  }
  flushQuote();
  flushParagraph();
  return out || "<p></p>";
}

// --- Math in the rich editor's HTML --------------------------------------------

const MATH = /\$\$([^$]{1,2000}?)\$\$|\$(?!\s)([^$\n]{1,2000}?)(?<!\s)\$(?!\d)/gu;

/**
 * Turns `$...$` and `$$...$$` written in the rich editor into MathML, outside
 * code. The editor's HTML is parsed into an inert document; nothing runs.
 */
export function withMath(html: string): string {
  if (!html.includes("$")) return html;
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (parent?.closest("code, pre")) continue;
    if ((node.textContent ?? "").includes("$")) texts.push(node as Text);
  }
  for (const node of texts) {
    const text = node.textContent ?? "";
    let html = "";
    let last = 0;
    for (const match of text.matchAll(MATH)) {
      const at = match.index ?? 0;
      const source = match[1] ?? match[2] ?? "";
      if (source.length > MAX_TEX) continue;
      html += escapeHtml(text.slice(last, at)) + texToMathML(source, match[1] !== undefined);
      last = at + match[0].length;
    }
    if (last === 0) continue;
    html += escapeHtml(text.slice(last));
    const template = doc.createElement("template");
    template.innerHTML = html;
    node.replaceWith(template.content);
  }
  return doc.body.innerHTML;
}

/** The HTML part of a sent message: the written content in a plain frame. */
export function outgoingHtml(inner: string): string {
  return `<!DOCTYPE html><html><head><meta charset="utf-8"></head><body><div style="font-family: -apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; font-size: 14px; line-height: 1.5;">${inner}</div></body></html>`;
}
