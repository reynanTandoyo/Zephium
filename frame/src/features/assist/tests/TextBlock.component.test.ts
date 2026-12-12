import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
// The app's styles, Tailwind preflight included: it is what stripped the markers.
import "$styles/global.css";
import TextBlock from "../components/blocks/TextBlock.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings();
});

async function answer(text: string) {
  const { container } = await render(TextBlock, {
    text,
    cites: [],
    oncite: async () => true,
  });
  const root = container.querySelector<HTMLElement>(".text");
  if (!root) throw new Error("no answer rendered");
  root.style.inlineSize = "320px";
  return root;
}

test("a numbered list shows its numbers, from the number it starts at", async () => {
  const root = await answer("1. First\n2. Second\n3. Third");
  const list = root.querySelector("ol")!;
  expect(list).not.toBeNull();
  expect(list.start).toBe(1);
  expect(getComputedStyle(list).listStyleType).toBe("decimal");
  for (const item of list.querySelectorAll("li"))
    expect(getComputedStyle(item).display).toBe("list-item");

  const later = await answer("3. Third\n4. Fourth");
  const continued = later.querySelector("ol")!;
  expect(continued.getAttribute("start")).toBe("3");
  expect(continued.start).toBe(3);
  expect(getComputedStyle(continued).listStyleType).toBe("decimal");
});

test("a long numbered list leaves room for its widest number", async () => {
  const short = (await answer("1. a\n2. b")).querySelector("ol")!;
  const long = (
    await answer(Array.from({ length: 40 }, (_, index) => `${index + 1}. fact`).join("\n"))
  ).querySelector("ol")!;
  expect(long.querySelectorAll("li")).toHaveLength(40);
  expect(parseFloat(getComputedStyle(long).paddingInlineStart)).toBeGreaterThan(
    parseFloat(getComputedStyle(short).paddingInlineStart),
  );
});

test("a bulleted list shows its bullets, nested ones too", async () => {
  const root = await answer("- One\n- Two\n  - Inner");
  const list = root.querySelector("ul")!;
  expect(getComputedStyle(list).listStyleType).toBe("disc");
  expect(getComputedStyle(list.querySelector("ul")!).listStyleType).toBe("circle");
  expect(getComputedStyle(list.querySelector("li")!).display).toBe("list-item");
});

test("two lines separated by one newline render on two lines", async () => {
  const root = await answer("First line\nSecond line");
  const paragraphs = root.querySelectorAll("p");
  expect(paragraphs).toHaveLength(1);
  const paragraph = paragraphs[0]!;
  expect(paragraph.querySelectorAll("br")).toHaveLength(1);
  const [first, second] = [...paragraph.childNodes].filter(
    (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
  );
  const top = (node: ChildNode) => {
    const range = document.createRange();
    range.selectNodeContents(node);
    return range.getBoundingClientRect().top;
  };
  expect(first!.textContent).toBe("First line");
  expect(second!.textContent).toBe("Second line");
  expect(top(second!)).toBeGreaterThan(top(first!));
});

test("a code block keeps its own newlines and gains no line breaks", async () => {
  const root = await answer("```\nlet a = 1;\nlet b = 2;\n```");
  const code = root.querySelector("pre code")!;
  expect(code.textContent).toBe("let a = 1;\nlet b = 2;");
  expect(root.querySelector("br")).toBeNull();
});
