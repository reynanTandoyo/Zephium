/**
 * Signatures written as text, Markdown or HTML (T-699). An HTML signature is
 * the person's own, but it is drawn inside the app (the settings preview and
 * the rich editor) and sent to others, so it is cleaned first: it is parsed
 * into an inert document and only a short list of tags and attributes is
 * kept. No script, style, form, frame or event handler survives; links keep
 * http(s) and mailto targets; pictures keep https and small data: images.
 */
import type { MailAccountV1 } from "$shared/ipc/bindings";
import { renderMarkdown, safeColor, safeHref } from "./markdown";

const escapeHtml = (text: string) =>
  text
    .replace(/&/gu, "&amp;")
    .replace(/</gu, "&lt;")
    .replace(/>/gu, "&gt;")
    .replace(/"/gu, "&quot;");

/** Kept with their children; every attribute but the listed ones goes. */
const KEPT = new Set([
  "a",
  "b",
  "strong",
  "i",
  "em",
  "u",
  "s",
  "br",
  "p",
  "div",
  "span",
  "img",
  "table",
  "tbody",
  "thead",
  "tr",
  "td",
  "th",
  "ul",
  "ol",
  "li",
  "hr",
  "small",
  "sub",
  "sup",
  "blockquote",
  "h1",
  "h2",
  "h3",
  "h4",
  "font",
]);
/** Removed with everything inside them. */
const DROPPED = new Set([
  "script",
  "style",
  "iframe",
  "frame",
  "frameset",
  "object",
  "embed",
  "form",
  "input",
  "button",
  "select",
  "textarea",
  "template",
  "noscript",
  "svg",
  "math",
  "link",
  "meta",
  "base",
  "head",
  "title",
  "audio",
  "video",
  "canvas",
]);
const IMAGE = /^(?:https:\/\/|data:image\/(?:png|jpeg|gif|webp);base64,[a-z0-9+/=\s]+$)/iu;
const SIZE = /^\d{1,4}$/u;

function cleanNode(node: Element, doc: Document): Node[] {
  const tag = node.tagName.toLowerCase();
  if (DROPPED.has(tag)) return [];
  const children = [...node.childNodes].flatMap((child) => cleanChild(child, doc));
  if (!KEPT.has(tag)) return children;
  const out = doc.createElement(tag === "font" ? "span" : tag);
  if (tag === "a") {
    const href = safeHref(node.getAttribute("href") ?? "");
    if (href) out.setAttribute("href", href);
  }
  if (tag === "img") {
    const src = (node.getAttribute("src") ?? "").trim();
    if (!IMAGE.test(src)) return [];
    out.setAttribute("src", src);
    out.setAttribute("alt", node.getAttribute("alt") ?? "");
    for (const name of ["width", "height"]) {
      const value = node.getAttribute(name) ?? "";
      if (SIZE.test(value)) out.setAttribute(name, value);
    }
  }
  const color = safeColor(
    toHex((node as HTMLElement).style?.color ?? "") || (node.getAttribute("color") ?? ""),
  );
  if (color && (tag === "span" || tag === "font" || tag === "p" || tag === "div" || tag === "td")) {
    out.setAttribute("style", `color: ${color}`);
  }
  out.append(...children);
  return [out];
}

function cleanChild(child: ChildNode, doc: Document): Node[] {
  if (child.nodeType === Node.TEXT_NODE) return [doc.createTextNode(child.textContent ?? "")];
  if (child.nodeType === Node.ELEMENT_NODE) return cleanNode(child as Element, doc);
  return [];
}

function toHex(value: string): string {
  const match = /^rgb\((\d{1,3}),\s*(\d{1,3}),\s*(\d{1,3})\)$/u.exec(value.trim());
  if (!match) return "";
  return `#${match
    .slice(1, 4)
    .map((part) => Math.min(255, Number(part)).toString(16).padStart(2, "0"))
    .join("")}`;
}

/** The HTML signature with only the kept tags and attributes. */
export function cleanSignatureHtml(html: string): string {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  const holder = doc.createElement("div");
  holder.append(...[...doc.body.childNodes].flatMap((child) => cleanChild(child, doc)));
  return holder.innerHTML;
}

/** An account's signature as safe HTML, whatever it is written in. */
export function signatureHtml(account: Pick<MailAccountV1, "signature" | "signature_format">) {
  const signature = account.signature.trim();
  if (!signature) return "";
  switch (account.signature_format) {
    case "markdown":
      return renderMarkdown(signature);
    case "html":
      return cleanSignatureHtml(signature);
    default:
      return `<p>${signature.split("\n").map(escapeHtml).join("<br>")}</p>`;
  }
}

/** The rich editor's signature block: drawn as is, kept apart from the text. */
export function signatureBlock(html: string, text: string): string {
  return `<div data-signature="" data-text="${escapeHtml(text)}">${html}</div>`;
}
