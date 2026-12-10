import { describe, expect, test } from "vitest";
import { docToMarkdown, plainToHtml, renderMarkdown, safeHref } from "../lib/rich/markdown";
import { MAX_TEX, texToMathML } from "../lib/rich/tex";

describe("texToMathML", () => {
  test("scripts, fractions, roots and Greek letters become MathML", () => {
    const math = texToMathML("\\frac{a^2}{\\sqrt{b}} + \\alpha_i");
    expect(math).toMatch(/^<math xmlns="http:\/\/www\.w3\.org\/1998\/Math\/MathML">/u);
    expect(math).toContain(
      "<mfrac><msup><mi>a</mi><mn>2</mn></msup><msqrt><mi>b</mi></msqrt></mfrac>",
    );
    expect(math).toContain("<msub><mi>α</mi><mi>i</mi></msub>");
    expect(math).toContain('<annotation encoding="application/x-tex">');
  });

  test("display math is a block, and both scripts make msubsup", () => {
    const math = texToMathML("\\sum_{i=1}^{n} i", true);
    expect(math).toContain('display="block"');
    expect(math).toContain('<msubsup><mo largeop="true">∑</mo>');
  });

  test("markup in the source is escaped, never passed through", () => {
    const math = texToMathML('x<script>alert(1)</script>\\text{<b>"hi"</b>}');
    expect(math).not.toMatch(/<script|<b>/u);
    expect(math).toContain("&lt;");
    expect(math).toContain("<mtext>&lt;b&gt;&quot;hi&quot;&lt;/b&gt;</mtext>");
  });

  test("unknown commands, unbalanced braces and deep nesting still give well-formed output", () => {
    expect(texToMathML("\\unknown{x")).toContain("<mi>\\unknown</mi>");
    const deep = texToMathML("{".repeat(60) + "x" + "}".repeat(60));
    expect(deep.startsWith("<math")).toBe(true);
    expect(texToMathML("x".repeat(MAX_TEX + 1))).not.toContain("<math");
  });
});

describe("renderMarkdown", () => {
  test("common Markdown becomes HTML", () => {
    const html = renderMarkdown(
      "# Title\n\n**bold** _it_ ~~gone~~ `code`\n\n- one\n- two\n\n> quoted",
    );
    expect(html).toContain("<h1>Title</h1>");
    expect(html).toContain("<strong>bold</strong> <em>it</em> <s>gone</s> <code>code</code>");
    expect(html).toContain("<ul><li>one</li><li>two</li></ul>");
    expect(html).toContain("<blockquote><p>quoted</p></blockquote>");
  });

  test("single newlines stay line breaks, as plain mail expects", () => {
    expect(renderMarkdown("Hi Ann,\nthanks")).toBe("<p>Hi Ann,<br>thanks</p>");
  });

  test("raw HTML is escaped except the few inline tags the editor writes", () => {
    const html = renderMarkdown(
      '<script>alert(1)</script>\n\n<u>under</u> <span style="color: #1a73e8">blue</span> <img src=x onerror=alert(1)> <a href="javascript:x">a</a>',
    );
    expect(html).not.toMatch(/<script|<img|<a /u);
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain("<u>under</u>");
    expect(html).toContain('<span style="color: #1a73e8">blue</span>');
  });

  test("links keep only http(s) and mailto targets", () => {
    expect(renderMarkdown("[ok](https://example.org/a)")).toContain(
      '<a href="https://example.org/a">ok</a>',
    );
    expect(renderMarkdown("[mail](mailto:ann@example.org)")).toContain(
      'href="mailto:ann@example.org"',
    );
    const bad = renderMarkdown("[x](javascript:alert(1)) [y](data:text/html,hi)");
    expect(bad).not.toContain("href");
    expect(safeHref(" https://example.org ")).toBe("https://example.org");
    expect(safeHref("file:///c:/x")).toBeNull();
  });

  test("math, highlight and code blocks", () => {
    const html = renderMarkdown(
      "Area $\\pi r^2$ and ==this==\n\n$$\nE = mc^2\n$$\n\n```\n<b>x</b>\n```",
    );
    expect(html).toContain("<math");
    expect(html).toContain("<mi>π</mi>");
    expect(html).toContain('display="block"');
    expect(html).toContain("<mark>this</mark>");
    expect(html).toContain("<pre><code>&lt;b&gt;x&lt;/b&gt;</code></pre>");
  });

  test("a price is not math", () => {
    expect(renderMarkdown("It costs $5 and $10.")).not.toContain("<math");
  });
});

describe("docToMarkdown", () => {
  const text = (value: string, ...marks: { type: string; attrs?: Record<string, unknown> }[]) => ({
    type: "text",
    text: value,
    marks,
  });
  const paragraph = (...content: object[]) => ({ type: "paragraph", content });

  test("marks nest the same way and adjacent runs never collide", () => {
    const md = docToMarkdown({
      type: "doc",
      content: [
        paragraph(
          text("a", { type: "bold" }),
          text("b", { type: "bold" }, { type: "italic" }),
          text(" c "),
          text("u", { type: "underline" }),
          text("link", { type: "link", attrs: { href: "https://example.org" } }),
        ),
      ],
    });
    expect(md).toBe("**a*b*** c <u>u</u>[link](https://example.org)");
    expect(renderMarkdown(md)).toContain(
      '<strong>a<em>b</em></strong> c <u>u</u><a href="https://example.org">link</a>',
    );
  });

  test("text that looks like Markdown stays text", () => {
    const md = docToMarkdown({
      type: "doc",
      content: [
        paragraph(text("2 * 3 = 6, see [1] and snake_case")),
        paragraph(text("# not a heading")),
      ],
    });
    expect(md).toBe("2 \\* 3 = 6, see \\[1\\] and snake_case\n\n\\# not a heading");
    const html = renderMarkdown(md);
    expect(html).toContain("2 * 3 = 6, see [1] and snake_case");
    expect(html).toContain("<p># not a heading</p>");
  });

  test("headings, lists, quotes, code blocks and unsafe links", () => {
    const md = docToMarkdown({
      type: "doc",
      content: [
        { type: "heading", attrs: { level: 2 }, content: [text("Plan")] },
        {
          type: "bulletList",
          content: [
            { type: "listItem", content: [paragraph(text("one"))] },
            { type: "listItem", content: [paragraph(text("two"))] },
          ],
        },
        {
          type: "orderedList",
          attrs: { start: 3 },
          content: [{ type: "listItem", content: [paragraph(text("three"))] }],
        },
        { type: "blockquote", content: [paragraph(text("said"))] },
        { type: "codeBlock", content: [{ type: "text", text: "let x = 1;" }] },
        paragraph(text("bad", { type: "link", attrs: { href: "javascript:alert(1)" } })),
      ],
    });
    expect(md).toBe("## Plan\n\n- one\n- two\n\n3. three\n\n> said\n\n```\nlet x = 1;\n```\n\nbad");
  });
});

describe("plainToHtml", () => {
  test("keeps paragraphs, line breaks and quoted lines, escaping text", () => {
    expect(plainToHtml("Hi <Ann>,\nline two\n\n> quoted\n> more\n\n-- \nMe")).toBe(
      "<p>Hi &lt;Ann&gt;,<br>line two</p><blockquote><p>quoted<br>more</p></blockquote><p>-- <br>Me</p>",
    );
    expect(plainToHtml("")).toBe("<p></p>");
  });
});
