import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PageAssistBlockV1, PageAssistRiskV1, PageAssistToolV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import ToolBlock from "../components/blocks/ToolBlock.svelte";
import { AssistSession } from "../lib/assist-session.svelte";

const decideCommand = vi.hoisted(() => vi.fn());
const undoCommand = vi.hoisted(() => vi.fn());
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pageAssistDecide: decideCommand,
    assistUndoChange: undoCommand,
  });
});

type Tool = PageAssistToolV1;
type Card = Extract<PageAssistBlockV1, { kind: "tool" }>;

const SEND_ROWS = [
  { label: "From", value: "me@example.com" },
  { label: "To", value: "ann@example.com" },
  { label: "Subject", value: "Lunch on Friday" },
  { label: "Attachments", value: "None" },
];

/** A tool block; by default an email the assistant wants to send. */
function card(tool: Partial<Tool> = {}): Card {
  return {
    kind: "tool",
    tool: {
      name: "mail_send",
      source: "mail",
      risk: "outward",
      label: "Send this email?",
      rows: SEND_ROWS,
      body: "See you at noon.",
      state: "asking",
      ...tool,
    },
  };
}

const session = new AssistSession("profile");
const placed: Element[] = [];
const savedTheme = document.documentElement.dataset.theme;

beforeEach(() => {
  decideCommand.mockReset().mockResolvedValue(true);
  undoCommand.mockReset().mockResolvedValue(true);
  session.space = "space-1";
  session.conversation = { id: "conversation", title: null, messages: [], seq: 0 };
});

afterEach(async () => {
  for (const element of placed.splice(0)) element.remove();
  await applyLanguage("en");
  if (savedTheme === undefined) delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = savedTheme;
});

function mount(tool: Partial<Tool> = {}, inert = false) {
  return render(ToolBlock, {
    props: { block: card(tool), reply: 2, index: 1, inert, session },
  });
}

/** The card's own element, the one with the state word and the answers. */
const cardOf = (container: HTMLElement) => container.querySelector("section") as HTMLElement;
const button = (name: string) => page.getByRole("button", { name, exact: true });
const labels = (section: HTMLElement) =>
  [...section.querySelectorAll("dt")].map((element) => element.textContent?.trim());
const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

/** Two fixed neighbours, one above the card and one below it, in the same column. */
function beside(container: HTMLElement) {
  const above = document.createElement("div");
  const below = document.createElement("div");
  for (const [element, text] of [
    [above, "above"],
    [below, "below"],
  ] as const) {
    element.textContent = text;
    element.style.cssText = "block-size: 40px; inline-size: 360px;";
    placed.push(element);
  }
  container.style.inlineSize = "360px";
  container.before(above);
  container.after(below);
  return { above, below };
}

/** Text that fits its box, or ends in an ellipsis inside it. */
function fitsOrEllipsis(element: HTMLElement) {
  const fits = element.scrollWidth <= element.clientWidth + 1;
  const ellipsis = getComputedStyle(element).textOverflow === "ellipsis";
  expect(fits || ellipsis, element.textContent ?? "").toBe(true);
}

test("each state shows its word, and only an asking card has answers", async () => {
  const screen = await mount();
  await expect.element(button("Send")).toBeEnabled();
  await expect.element(button("Don't send")).toBeEnabled();
  const states: [Tool["state"], string][] = [
    ["running", "Working"],
    ["done", "Done"],
    ["declined", "Not allowed"],
    ["refused", "Refused"],
    ["failed", "Did not work"],
  ];
  for (const [state, word] of states) {
    await screen.rerender({ block: card({ state }) });
    await expect.element(page.getByText(word, { exact: true })).toBeVisible();
    expect(cardOf(screen.container).querySelectorAll("button")).toHaveLength(0);
  }
});

test("one click sends one decision, then both answers wait for Rust", async () => {
  const screen = await mount();
  await button("Send").click();
  expect(decideCommand).toHaveBeenCalledExactlyOnceWith("conversation", 2, 1, "approve");
  await expect.element(button("Send")).toBeDisabled();
  await expect.element(button("Don't send")).toBeDisabled();
  // Rust's next state for the block brings the card back to its word.
  await screen.rerender({ block: card({ state: "running" }) });
  await expect.element(page.getByText("Working", { exact: true })).toBeVisible();
  expect(decideCommand).toHaveBeenCalledTimes(1);
});

test("Don't send sends the decline, never the approval", async () => {
  await mount();
  await button("Don't send").click();
  expect(decideCommand).toHaveBeenCalledExactlyOnceWith("conversation", 2, 1, "decline");
});

test("a decision that never reaches Rust brings the card back with an alert", async () => {
  decideCommand.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  await mount();
  await button("Send").click();
  await expect
    .element(page.getByRole("alert"))
    .toHaveTextContent("Couldn’t send your choice. Try again.");
  await expect.element(button("Send")).toBeEnabled();
  await button("Send").click();
  expect(decideCommand).toHaveBeenCalledTimes(2);
  await expect.element(page.getByRole("alert")).not.toBeInTheDocument();
  await expect.element(button("Send")).toBeDisabled();
});

test("a reply that is not waiting shows its answers disabled and sends nothing", async () => {
  await mount({}, true);
  await expect.element(button("Send")).toBeDisabled();
  await expect.element(button("Don't send")).toBeDisabled();
  expect(decideCommand).not.toHaveBeenCalled();
});

test("a mail_send card shows the email rows, the body as plain text and the send words", async () => {
  const screen = await mount({ body: "Hi <script>window.hit = true</script> **not bold**" });
  const section = cardOf(screen.container);
  await expect
    .element(page.getByRole("heading", { name: "Send this email?", exact: true }))
    .toBeVisible();
  await expect
    .element(page.getByText("The assistant wrote this. Check the recipients before you send."))
    .toBeVisible();
  expect(labels(section)).toEqual(["From", "To", "Subject", "Attachments"]);
  const values = [...section.querySelectorAll("dd")].map((element) => element.textContent);
  expect(values.at(-1)).toBe("None");
  const body = section.querySelector("textarea") as HTMLTextAreaElement;
  expect(body.readOnly).toBe(true);
  expect(body.value).toBe("Hi <script>window.hit = true</script> **not bold**");
  expect(section.querySelector("script, strong")).toBeNull();
  expect(Reflect.get(window, "hit")).toBeUndefined();
  await expect.element(button("Send")).toBeVisible();
  await expect.element(button("Don't send")).toBeVisible();
});

test("a Cc row shows only when Rust sends one", async () => {
  const withCc = await mount({
    rows: [
      { label: "From", value: "me@example.com" },
      { label: "To", value: "ann@example.com" },
      { label: "Cc", value: "bob@example.com" },
      { label: "Subject", value: "Lunch on Friday" },
      { label: "Attachments", value: "None" },
    ],
  });
  expect(labels(cardOf(withCc.container))).toEqual(["From", "To", "Cc", "Subject", "Attachments"]);
  const without = await mount();
  expect(labels(cardOf(without.container))).toEqual(["From", "To", "Subject", "Attachments"]);
});

test("only a mail_send card uses the email words, in every language", async () => {
  await applyLanguage("de");
  const screen = await mount({
    name: "mail_read",
    source: "mail",
    risk: "read_private",
    label: "Read a message",
    rows: [{ label: "From", value: "Ann" }],
    body: null,
    state: "asking",
  });
  expect(labels(cardOf(screen.container))).toEqual(["From"]);
  await expect
    .element(page.getByRole("heading", { name: "E-Mail lesen", exact: true }))
    .toBeVisible();
  await expect.element(button("Erlauben")).toBeEnabled();
  await expect.element(button("Nicht erlauben")).toBeEnabled();
  await expect.element(button("Senden")).not.toBeInTheDocument();
});

test("a 24 KiB body scrolls inside a fixed height", async () => {
  const body = "Line of the message text, kept as typed.\n".repeat(600);
  expect(body.length).toBeGreaterThanOrEqual(24 * 1024);
  const screen = await mount({ body });
  const area = cardOf(screen.container).querySelector("textarea") as HTMLElement;
  expect(area.scrollHeight).toBeGreaterThan(area.clientHeight);
  expect(rect(area).height).toBeLessThanOrEqual(180);
  area.scrollTop = 10_000;
  expect(area.scrollTop).toBeGreaterThan(0);
});

test("destructive, outward and change risks show their tag, reads show none", async () => {
  const cases: [PageAssistRiskV1, string | null][] = [
    ["destructive", "Cannot be undone"],
    ["outward", "Leaves this computer"],
    ["change", "Changes something"],
    ["read_private", null],
  ];
  const screen = await mount();
  for (const [risk, text] of cases) {
    await screen.rerender({ block: card({ risk }) });
    expect(cardOf(screen.container).querySelector(".tag")?.textContent ?? null).toBe(text);
  }
});

test("a very long value does not widen the card", async () => {
  const screen = await mount({ rows: [{ label: "Subject", value: "short" }] });
  screen.container.style.inlineSize = "320px";
  const section = cardOf(screen.container);
  const before = rect(section);
  await screen.rerender({
    block: card({ rows: [{ label: "Subject", value: "x".repeat(4000) }] }),
  });
  await frame();
  expect(rect(section).width).toBe(before.width);
  expect(rect(section).width).toBeLessThanOrEqual(320);
  const value = section.querySelector("dd") as HTMLElement;
  expect(rect(value).width).toBeLessThanOrEqual(rect(section).width);
  expect(value.title.length).toBe(4000);
});

test("state changes and a failed delivery move nothing outside the card", async () => {
  decideCommand.mockResolvedValueOnce(false);
  const screen = await mount();
  const { above, below } = beside(screen.container);
  const section = cardOf(screen.container);
  const measure = () => ({ above: rect(above), card: rect(section), below: rect(below) });
  const before = measure();

  for (const state of ["running", "done", "declined", "asking"] as const) {
    await screen.rerender({ block: card({ state }) });
    await frame();
    expect(measure(), state).toEqual(before);
  }

  // The first click is not delivered: the alert floats over what follows.
  await button("Send").click();
  await expect.element(page.getByRole("alert")).toBeVisible();
  await frame();
  expect(measure()).toEqual(before);

  // A delivered click disables the answers without changing the layout.
  await button("Send").click();
  await expect.element(button("Send")).toBeDisabled();
  await frame();
  expect(measure()).toEqual(before);
  await expect.element(page.getByRole("alert")).not.toBeInTheDocument();
});

for (const locale of ["de", "ru"] as const) {
  test(`${locale}: labels fit the card, its answers and its rows`, async () => {
    await applyLanguage(locale);
    const screen = await mount({
      rows: [
        { label: "From", value: "ann.long.address.with.many.parts@example-organisation.example" },
        { label: "To", value: "x".repeat(200) },
        {
          label: "Subject",
          value:
            "Ein sehr langer Betreff, der in keiner Sprache in eine Zeile passt und trotzdem sauber bleibt",
        },
        { label: "Attachments", value: "None" },
      ],
    });
    const container = screen.container;
    container.style.inlineSize = "300px";
    const section = cardOf(container);
    const right = () => rect(section).x + rect(section).width;
    expect(rect(section).width).toBeLessThanOrEqual(300);
    expect(right()).toBeLessThanOrEqual(rect(container).x + 301);

    for (const element of section.querySelectorAll<HTMLElement>("dt, button, .tag, .source")) {
      fitsOrEllipsis(element);
      expect(rect(element).x + rect(element).width).toBeLessThanOrEqual(right() + 1);
    }
    for (const value of section.querySelectorAll("dd")) {
      expect(rect(value).x + rect(value).width).toBeLessThanOrEqual(right() + 1);
    }
    const body = section.querySelector("textarea") as HTMLElement;
    expect(rect(body).width).toBeLessThanOrEqual(rect(section).width);
  });
}

test("the card paints in the dark theme and in the light theme", async () => {
  document.documentElement.dataset.theme = "dark";
  const screen = await mount();
  const read = () => {
    const section = cardOf(screen.container);
    const body = section.querySelector("textarea") as HTMLElement;
    return {
      text: getComputedStyle(section).color,
      surface: getComputedStyle(body).backgroundColor,
    };
  };
  await frame();
  const dark = read();
  document.documentElement.dataset.theme = "light";
  await frame();
  const light = read();
  expect(dark.text).not.toBe("rgba(0, 0, 0, 0)");
  expect(light.text).not.toBe(dark.text);
  expect(light.surface).not.toBe(dark.surface);
});

test("the keyboard reaches the answers in order and decides once", async () => {
  const screen = await mount();
  const section = cardOf(screen.container);
  const decline = button("Don't send").element() as HTMLElement;
  const allow = button("Send").element() as HTMLElement;
  // Nothing is focused when the card appears: Allow is never focused by itself.
  expect(document.activeElement).not.toBe(allow);

  (section.querySelector("textarea") as HTMLElement).focus();
  await userEvent.tab();
  expect(document.activeElement).toBe(decline);
  await userEvent.tab();
  expect(document.activeElement).toBe(allow);

  // Escape and arrows do nothing here; focus stays on the answer.
  await userEvent.keyboard("{Escape}");
  await userEvent.keyboard("{ArrowLeft}{ArrowRight}");
  expect(decideCommand).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(allow);
  expect(section.contains(document.activeElement)).toBe(true);

  await userEvent.keyboard("{Enter}");
  expect(decideCommand).toHaveBeenCalledExactlyOnceWith("conversation", 2, 1, "approve");
  await expect.element(button("Send")).toBeDisabled();
  await userEvent.keyboard("{Enter}");
  expect(decideCommand).toHaveBeenCalledTimes(1);
});

test("Space on Don't send declines once, and the answer keeps its focus", async () => {
  const screen = await mount();
  const decline = button("Don't send").element() as HTMLElement;
  (cardOf(screen.container).querySelector("textarea") as HTMLElement).focus();
  await userEvent.tab();
  expect(document.activeElement).toBe(decline);
  await userEvent.keyboard(" ");
  expect(decideCommand).toHaveBeenCalledExactlyOnceWith("conversation", 2, 1, "decline");
  await expect.element(button("Don't send")).toBeDisabled();
  await userEvent.keyboard(" ");
  expect(decideCommand).toHaveBeenCalledTimes(1);
});

test("reversible Change tool shows Undo without shifting neighbours and refuses double-undo", async () => {
  const screen = await mount({
    name: "bookmark_add",
    source: "bookmarks",
    risk: "change",
    label: "Add bookmark",
    rows: [
      { label: "Site", value: "example.com" },
      { label: "undo_id", value: "undo-7" },
    ],
    body: null,
    state: "done",
  });
  // The id is for the button, never for the person.
  expect(screen.container.textContent).not.toContain("undo-7");
  const { above, below } = beside(screen.container);
  await frame();
  const beforeAbove = rect(above);
  const beforeBelow = rect(below);

  const undoBtn = button("Undo");
  await expect.element(undoBtn).toBeVisible();
  await userEvent.click(undoBtn);
  expect(undoCommand).toHaveBeenCalledExactlyOnceWith("space-1", "conversation", "undo-7");

  await expect.element(button("Undone")).toBeDisabled();
  expect(rect(above)).toEqual(beforeAbove);
  expect(rect(below)).toEqual(beforeBelow);

  // Destructive and Outward tools never show Undo
  const destructive = await mount({
    name: "tab_close",
    source: "browser",
    risk: "destructive",
    label: "Close tab",
    rows: [],
    body: null,
    state: "done",
  });
  expect(destructive.container.querySelector("[data-tool-undo]")).toBeNull();
});

test("only a call that names an undo record offers Undo, also when it stopped halfway", async () => {
  const card = (state: "done" | "failed", rows: { label: string; value: string }[]) =>
    mount({
      name: "mail_trash",
      source: "mail",
      risk: "change",
      label: "Move to Trash",
      rows,
      body: null,
      state,
    });
  const plain = await card("done", [{ label: "Messages", value: "2" }]);
  expect(plain.container.querySelector("[data-tool-undo]")).toBeNull();
  await plain.unmount();

  await card("failed", [
    { label: "Done", value: "50" },
    { label: "undo_id", value: "undo-8" },
  ]);
  await userEvent.click(button("Undo"));
  expect(undoCommand).toHaveBeenCalledExactlyOnceWith("space-1", "conversation", "undo-8");
});

test("a yes that came too late asks again: the buttons work and the card says why", async () => {
  const screen = await mount();
  const again = "You answered after more than 2 minutes. Please confirm again.";
  await button("Send").click();
  await expect.element(button("Send")).toBeDisabled();
  expect(screen.container.textContent).not.toContain(again);
  // Rust shows the same card anew, still asking.
  await screen.rerender({ block: card() });
  await expect.element(button("Send")).toBeEnabled();
  expect(screen.container.textContent).toContain(again);
  await button("Send").click();
  expect(decideCommand).toHaveBeenCalledTimes(2);
  await screen.rerender({ block: card({ state: "running" }) });
  await expect.poll(() => screen.container.textContent).not.toContain(again);
});
