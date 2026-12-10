/**
 * The rich mail editor's document (T-698): the usual blocks and marks, plus
 * underline, highlight, one text colour from a fixed list, links that keep
 * only http(s) and mailto targets, and alignment of paragraphs and headings.
 * Anything pasted in that the schema does not know is dropped, so the HTML
 * the editor gives back is only what is listed here.
 */
import { Extension, Mark, Node, type Editor, type Extensions } from "@tiptap/core";
import Document from "@tiptap/extension-document";
import Paragraph from "@tiptap/extension-paragraph";
import Text from "@tiptap/extension-text";
import Heading from "@tiptap/extension-heading";
import Bold from "@tiptap/extension-bold";
import Italic from "@tiptap/extension-italic";
import Strike from "@tiptap/extension-strike";
import Code from "@tiptap/extension-code";
import Blockquote from "@tiptap/extension-blockquote";
import BulletList from "@tiptap/extension-bullet-list";
import OrderedList from "@tiptap/extension-ordered-list";
import ListItem from "@tiptap/extension-list-item";
import CodeBlock from "@tiptap/extension-code-block";
import HorizontalRule from "@tiptap/extension-horizontal-rule";
import HardBreak from "@tiptap/extension-hard-break";
import { history, redo, undo } from "@tiptap/pm/history";
import { safeColor, safeHref } from "./markdown";
import { cleanSignatureHtml } from "./signature";

/** Text colours offered in the toolbar: readable on light and dark mail. */
export const TEXT_COLORS = ["#d93025", "#e37400", "#188038", "#1a73e8", "#9334e6", "#5f6368"];

export type Align = "left" | "center" | "right" | "justify";
const ALIGNS: readonly Align[] = ["left", "center", "right", "justify"];

const Underline = Mark.create({
  name: "underline",
  parseHTML: () => [{ tag: "u" }, { style: "text-decoration=underline" }],
  renderHTML: () => ["u", 0],
  addKeyboardShortcuts() {
    return { "Mod-u": () => this.editor.commands.toggleMark(this.name) };
  },
});

const Highlight = Mark.create({
  name: "highlight",
  parseHTML: () => [{ tag: "mark" }],
  renderHTML: () => ["mark", 0],
});

const TextColor = Mark.create({
  name: "textColor",
  addAttributes: () => ({ color: { default: null } }),
  parseHTML: () => [
    {
      tag: "span[style]",
      getAttrs: (element) => {
        const color = safeColor(rgbToHex((element as HTMLElement).style.color));
        return color ? { color } : false;
      },
    },
  ],
  renderHTML: ({ HTMLAttributes }) => {
    const color = safeColor(String(HTMLAttributes.color ?? ""));
    return color ? ["span", { style: `color: ${color}` }, 0] : ["span", 0];
  },
});

const Link = Mark.create({
  name: "link",
  inclusive: false,
  addAttributes: () => ({ href: { default: null } }),
  parseHTML: () => [
    {
      tag: "a[href]",
      getAttrs: (element) => {
        const href = safeHref((element as HTMLElement).getAttribute("href") ?? "");
        return href ? { href } : false;
      },
    },
  ],
  renderHTML: ({ HTMLAttributes }) => {
    const href = safeHref(String(HTMLAttributes.href ?? ""));
    return href ? ["a", { href, rel: "noopener noreferrer" }, 0] : ["span", 0];
  },
});

/**
 * The account's signature (T-699): one block drawn from its cleaned HTML,
 * not edited here (it is set in Mail settings), and swapped when the From
 * account changes. `text` is its plain-text form for the text part.
 */
const Signature = Node.create({
  name: "signature",
  group: "block",
  atom: true,
  selectable: false,
  draggable: false,
  addAttributes: () => ({
    html: { default: "" },
    text: { default: "" },
  }),
  parseHTML: () => [
    {
      tag: "div[data-signature]",
      getAttrs: (element) => ({
        html: cleanSignatureHtml((element as HTMLElement).innerHTML),
        text: (element as HTMLElement).dataset.text ?? (element as HTMLElement).textContent ?? "",
      }),
    },
  ],
  renderHTML: ({ node }) => {
    const block = document.createElement("div");
    block.dataset.signature = "";
    const mark = document.createElement("p");
    mark.textContent = "-- ";
    const body = document.createElement("div");
    body.innerHTML = cleanSignatureHtml(String(node.attrs.html ?? ""));
    block.append(mark, body);
    return block;
  },
});

/** Puts `next` (or nothing) where the signature block is, or at the end. */
export function replaceSignature(editor: Editor, next: { html: string; text: string } | null) {
  let at: { from: number; to: number } | null = null;
  editor.state.doc.descendants((node, pos) => {
    if (at || node.type.name !== "signature") return !at;
    at = { from: pos, to: pos + node.nodeSize };
    return false;
  });
  const content = next ? { type: "signature", attrs: next } : null;
  const found = at as { from: number; to: number } | null;
  if (found) {
    if (content) editor.chain().insertContentAt(found, content).run();
    else editor.chain().deleteRange(found).run();
  } else if (content) {
    editor.chain().insertContentAt(editor.state.doc.content.size, content).run();
  }
}

/** `rgb(r, g, b)` as the browser reports a colour, as `#rrggbb`. */
function rgbToHex(value: string): string {
  const match = /^rgb\((\d{1,3}),\s*(\d{1,3}),\s*(\d{1,3})\)$/u.exec(value.trim());
  if (!match) return value;
  return `#${match
    .slice(1, 4)
    .map((part) => Math.min(255, Number(part)).toString(16).padStart(2, "0"))
    .join("")}`;
}

const Alignment = Extension.create({
  name: "alignment",
  addGlobalAttributes: () => [
    {
      types: ["paragraph", "heading"],
      attributes: {
        textAlign: {
          default: null,
          parseHTML: (element) => {
            const align = (element as HTMLElement).style.textAlign as Align;
            return ALIGNS.includes(align) && align !== "left" ? align : null;
          },
          renderHTML: (attributes) =>
            attributes.textAlign && ALIGNS.includes(attributes.textAlign as Align)
              ? { style: `text-align: ${String(attributes.textAlign)}` }
              : {},
        },
      },
    },
  ],
});

const History = Extension.create({
  name: "mailHistory",
  addProseMirrorPlugins: () => [history({ depth: 200, newGroupDelay: 600 })],
  addKeyboardShortcuts() {
    return {
      "Mod-z": () => undo(this.editor.state, this.editor.view.dispatch),
      "Mod-y": () => redo(this.editor.state, this.editor.view.dispatch),
      "Shift-Mod-z": () => redo(this.editor.state, this.editor.view.dispatch),
    };
  },
});

export function mailEditorExtensions(): Extensions {
  return [
    Document,
    Paragraph,
    Text,
    Heading.configure({ levels: [1, 2, 3] }),
    Bold,
    Italic,
    Strike,
    Code,
    Underline,
    Highlight,
    TextColor,
    Link,
    Blockquote,
    BulletList,
    OrderedList,
    ListItem,
    CodeBlock,
    HorizontalRule,
    HardBreak,
    Signature,
    Alignment,
    History,
  ];
}

/** Sets or clears the alignment of the blocks in the selection. */
export function setAlign(editor: Editor, align: Align) {
  const value = align === "left" ? null : align;
  return editor
    .chain()
    .focus()
    .updateAttributes("paragraph", { textAlign: value })
    .updateAttributes("heading", { textAlign: value })
    .run();
}

/** The alignment of the block at the cursor. */
export function currentAlign(editor: Editor): Align {
  for (const type of ["paragraph", "heading"]) {
    const align = editor.getAttributes(type).textAlign as Align | null | undefined;
    if (align) return align;
  }
  return "left";
}
