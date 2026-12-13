// T-799: a conversation reads as one card per message in date order, the open
// message's header right above its own full-height body; recipients fold,
// files line up, and the pictures the HTML draws are not listed as files.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { MailAddressV1, MailBodyV1, MailMessageV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  images: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailFetchRemoteImages: native.images,
  });
});

/** The page's own box, as the app gives Mail a window-sized area. */
let stage: HTMLDivElement | null = null;

afterEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
  stage?.remove();
  stage = null;
});

const NOW = Math.floor(Date.now() / 1000);

/** A chain of three: Ann starts it, Bob answers, Cy answers last (the open one). */
const first = message(1, {
  subject: "Meeting minutes",
  date: NOW - 3 * 86400,
  snippet: "First words",
  from: [{ name: "Ann Example", email: "ann@example.org" }],
});
const second = message(2, {
  subject: "Re: Meeting minutes",
  date: NOW - 2 * 86400,
  snippet: "Second words",
  from: [{ name: "Bob Builder", email: "bob@example.org" }],
  in_reply_to: "<m1@x>",
  references: ["<m1@x>"],
});
const third = message(3, {
  subject: "Re: Meeting minutes",
  date: NOW - 86400,
  snippet: "Third words",
  from: [{ name: "Cy Twombly", email: "cy@example.org" }],
  in_reply_to: "<m2@x>",
  references: ["<m1@x>", "<m2@x>"],
});

async function openChain(
  over: Partial<Record<number, Partial<MailBodyV1>>> = {},
  messages: MailMessageV1[] = [third, second, first],
) {
  await page.viewport(1400, 900);
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(messages));
  native.setFlags.mockResolvedValue(ok(null));
  native.message.mockImplementation(async (_a: string, _f: string, uid: number) => {
    const header = messages.find((candidate) => candidate.uid === uid)!;
    return ok(body(header, { text: `Body of message ${uid}`, ...over[uid] }));
  });
  stage = document.createElement("div");
  stage.style.width = "1400px";
  stage.style.height = "900px";
  document.body.appendChild(stage);
  render(MailPage, { target: stage });
  await page
    .getByRole("button", { name: /Meeting minutes/u })
    .first()
    .click();
}

const conversation = () => page.getByRole("region", { name: /messages in this conversation/u });
const cards = () => [...document.querySelectorAll<HTMLElement>(".conversation > ol > li")];
const rect = (el: Element) => {
  const { x, y, width, height, right, bottom } = el.getBoundingClientRect();
  return { x, y, width, height, right, bottom };
};

test("every message of the chain is its own card, oldest first, the open one last", async () => {
  await openChain();
  await expect.element(conversation()).toBeVisible();
  await expect.element(page.getByText("Body of message 3")).toBeVisible();
  const list = cards();
  expect(list).toHaveLength(3);
  expect(list.map((card) => card.querySelector(".who")?.textContent)).toEqual([
    "Ann Example",
    "Bob Builder",
    "Cy Twombly",
  ]);
  // Only the open message is drawn open and marked current.
  expect(list.map((card) => card.getAttribute("aria-current"))).toEqual([null, null, "true"]);
  // The subject heads the pane once, above the cards.
  expect(document.querySelectorAll("article h2")).toHaveLength(1);
  // A folded card is one button: avatar letters, sender, short date and one line of text.
  const folded = conversation().getByRole("button", { name: /Ann Example.*First words/u });
  await expect.element(folded).toHaveAttribute("aria-expanded", "false");
  expect(list[0]!.querySelector(".avatar")?.textContent).toBe("AE");
  expect(list[0]!.querySelector(".avatar")?.getAttribute("aria-hidden")).toBe("true");
  // Folded cards are the same height and evenly spaced.
  const [a, b, c] = list.map(rect);
  expect(a!.height).toBeCloseTo(b!.height, 0);
  expect(b!.y - a!.bottom).toBeCloseTo(c!.y - b!.bottom, 0);
});

test("the open message's header sits directly above its own body", async () => {
  await openChain({
    3: {
      header: {
        ...third,
        to: [{ name: "Me", email: "me@example.com" }],
        cc: [{ name: "Dee", email: "dee@example.org" }],
      },
    },
  });
  await expect.element(page.getByText("Body of message 3")).toBeVisible();
  const open = document.querySelector<HTMLElement>("[data-open-card]")!;
  const head = open.querySelector<HTMLElement>(".head")!;
  const recipients = open.querySelector<HTMLElement>(".recipients")!;
  const text = open.querySelector<HTMLElement>(".text")!;
  expect(head.textContent).toContain("Cy Twombly");
  expect(head.textContent).toContain("cy@example.org");
  expect(recipients.textContent).toContain("Me");
  expect(recipients.textContent).toContain("Dee");
  // Header, recipients, body: in that order, inside one card, nothing between.
  const senderLine = head.querySelector<HTMLElement>(".sub")!;
  expect(rect(senderLine).bottom).toBeLessThanOrEqual(rect(recipients).y + 0.5);
  expect(rect(recipients).bottom).toBeLessThanOrEqual(rect(text).y + 0.5);
  expect(rect(text).y - rect(recipients).bottom).toBeLessThan(24);
  expect(open.contains(text)).toBe(true);
  // No other card stands between the open header and its body.
  expect(cards().indexOf(open)).toBe(2);
});

test("a folded card opens and closes with the keyboard, and its header does not move", async () => {
  await openChain();
  const button = conversation().getByRole("button", { name: /Bob Builder/u });
  await expect.element(button).toHaveAttribute("aria-expanded", "false");
  const element = button.element() as HTMLElement;
  const before = rect(element);
  const thirdCard = rect(cards()[2]!);
  element.focus();
  await userEvent.keyboard("{Enter}");
  await expect.element(button).toHaveAttribute("aria-expanded", "true");
  await expect.element(conversation().getByText("Body of message 2")).toBeVisible();
  expect(native.message).toHaveBeenCalledWith("acc-1", "INBOX", 2);
  // The clicked header and everything above it stay where they were.
  expect(rect(element).y).toBe(before.y);
  expect(rect(element).height).toBe(before.height);
  expect(rect(cards()[2]!).y).toBeGreaterThan(thirdCard.y);
  await userEvent.keyboard(" ");
  await expect.element(button).toHaveAttribute("aria-expanded", "false");
  await expect.element(conversation().getByText("Body of message 2")).not.toBeInTheDocument();
  expect(rect(cards()[2]!).y).toBeCloseTo(thirdCard.y, 0);
});

test("the HTML body grows to its content: no scroll bar of its own, the pane scrolls", async () => {
  const paragraphs = Array.from({ length: 80 }, (_, at) => `<p>Line ${at} of a long report</p>`);
  await openChain({ 3: { text: null, html: `<div>${paragraphs.join("")}</div>` } });
  const host = () => document.querySelector<HTMLElement>("[data-open-card] .html");
  await vi.waitFor(() => expect(host()?.shadowRoot?.textContent).toContain("Line 79"));
  const sheet = host()!;
  const pane = document.querySelector<HTMLElement>("article.pane")!;
  expect(getComputedStyle(sheet).overflowY).toBe("hidden");
  // As tall as what it holds: nothing is cut off and nothing scrolls inside it.
  expect(sheet.scrollHeight).toBeLessThanOrEqual(sheet.clientHeight + 1);
  expect(sheet.clientHeight).toBeGreaterThan(pane.clientHeight);
  expect(pane.scrollHeight).toBeGreaterThan(pane.clientHeight);
  // The sheet keeps its rounded corners inside the card.
  expect(getComputedStyle(sheet).borderTopLeftRadius).not.toBe("0px");
});

function people(count: number): MailAddressV1[] {
  return Array.from({ length: count }, (_, at) => ({
    name: `Person ${at + 1}`,
    email: `p${at + 1}@example.org`,
  }));
}

test("a long To list shows its first names and folds the rest behind 'and N more'", async () => {
  await openChain({ 3: { header: { ...third, to: people(8) } } });
  await expect.element(page.getByText("Body of message 3")).toBeVisible();
  const line = document.querySelector<HTMLElement>("[data-open-card] .recipients dd")!;
  expect(line.querySelector(".names")!.textContent).toContain("Person 3");
  expect(line.querySelector(".names")!.textContent).not.toContain("Person 4");
  // Names are separated by a comma and a space, not a bare comma.
  expect(line.querySelector(".names")!.textContent).toContain("Person 1, Person 2, Person 3");
  const more = page.getByRole("button", { name: "and 5 more" });
  await expect.element(more).toHaveAttribute("aria-expanded", "false");
  // The full address is on hover.
  expect(line.querySelector(".person")!.getAttribute("title")).toBe("Person 1 <p1@example.org>");
  // On paper every address is written out (lib/print.ts drops the folded names).
  expect(line.querySelector(".names")!.hasAttribute("data-print-skip")).toBe(true);
  expect(line.querySelector(".print-all")!.textContent).toContain("Person 8 <p8@example.org>");
  await more.click();
  expect(line.querySelector(".names")!.textContent).toContain("Person 8");
  const fewer = page.getByRole("button", { name: "Show fewer" });
  await expect.element(fewer).toHaveAttribute("aria-expanded", "true");
  await fewer.click();
  expect(line.querySelector(".names")!.textContent).not.toContain("Person 8");
});

test("a short To list is never folded: 'and 1 more' would hide a single name", async () => {
  await openChain({ 3: { header: { ...third, to: people(4) } } });
  await expect.element(page.getByText("Body of message 3")).toBeVisible();
  const line = document.querySelector<HTMLElement>("[data-open-card] .recipients dd")!;
  expect(line.querySelector(".names")!.textContent).toContain("Person 4");
  expect(line.querySelector("button.more")).toBeNull();
});

const file = (part: number, filename: string, content_type: string, content_id: string | null) => ({
  part,
  filename,
  content_type,
  size: 2048 * part,
  content_id,
  inline: content_id !== null,
});

test("files line up in equal chips, and the pictures the HTML draws are not listed", async () => {
  await openChain({
    3: {
      text: null,
      html: '<p>See the logo</p><img src="cid:image001.png@01D9">',
      inline_images: [
        {
          content_id: "<image001.png@01D9>",
          content_type: "image/png",
          data_base64: "iVBORw0KGgo=",
        },
      ],
      attachments: [
        file(2, "image001.png", "image/png", "<image001.png@01D9>"),
        file(3, "a.pdf", "application/pdf", null),
        file(4, "quarterly-report-with-a-very-long-name-final-v2.pdf", "application/pdf", null),
        file(5, "notes.txt", "text/plain", null),
        file(6, "unused.png", "image/png", "<unused@x>"),
      ],
    },
  });
  await expect.element(page.getByText("a.pdf", { exact: true })).toBeVisible();
  const chips = [...document.querySelectorAll<HTMLElement>("[data-open-card] .chip")];
  const names = chips.map((chip) => chip.querySelector(".file")!.textContent);
  // The picture in the text is part of the text; the unused one is still a file.
  expect(names).toEqual([
    "a.pdf",
    "quarterly-report-with-a-very-long-name-final-v2.pdf",
    "notes.txt",
    "unused.png",
  ]);
  const boxes = chips.map(rect);
  // Equal widths, so every column lines up from chip to chip.
  for (const box of boxes) expect(box.width).toBeCloseTo(boxes[0]!.width, 0);
  const saves = chips.map((chip) => rect(chip.querySelector("button:last-of-type")!));
  const starts = chips.map((chip) => rect(chip.querySelector(".file")!).x - rect(chip).x);
  const ends = saves.map((save, at) => boxes[at]!.right - save.right);
  for (const value of starts) expect(value).toBeCloseTo(starts[0]!, 0);
  for (const value of ends) expect(value).toBeCloseTo(ends[0]!, 0);
  // A long name is cut with an ellipsis instead of pushing Preview and Save.
  const long = chips[1]!.querySelector<HTMLElement>(".file")!;
  expect(long.scrollWidth).toBeGreaterThan(long.clientWidth);
  expect(rect(chips[1]!).height).toBeCloseTo(rect(chips[2]!).height, 0);
});

test("the image notice keeps its place after Load images, so the body does not jump", async () => {
  native.images.mockResolvedValue(
    ok([{ url: "https://a.example/a.png", data_url: "data:image/png;base64,iVBORw0KGgo=" }]),
  );
  await openChain({ 3: { text: null, html: '<p>Hi</p><img src="https://a.example/a.png">' } });
  await expect.element(page.getByText("Remote images are blocked.")).toBeVisible();
  const sheet = () => document.querySelector<HTMLElement>("[data-open-card] .html")!;
  await vi.waitFor(() => expect(sheet()?.shadowRoot).not.toBeNull());
  const top = rect(sheet()).y;
  await page.getByRole("button", { name: "Load images" }).click();
  await expect.element(page.getByText("Remote images are shown.")).toBeVisible();
  expect(rect(sheet()).y).toBe(top);
});

test("a narrow pane keeps every card inside it, in German and Russian too", async () => {
  await openChain({ 3: { header: { ...third, to: people(9), cc: people(6) } } });
  await expect.element(page.getByText("Body of message 3")).toBeVisible();
  const column = document.querySelector<HTMLElement>("article .column")!;
  column.style.inlineSize = "420px";
  for (const locale of ["en", "de", "ru"]) {
    await applyLanguage(locale);
    await vi.waitFor(() => {
      for (const card of cards()) {
        expect(rect(card).right).toBeLessThanOrEqual(rect(column).right + 0.5);
        const head = card.querySelector<HTMLElement>(".head")!;
        expect(head.scrollWidth).toBeLessThanOrEqual(head.clientWidth + 1);
      }
    });
    // Folded cards keep one height in every language: sender and date share one line.
    const [a, b] = cards().map(rect);
    expect(a!.height).toBeCloseTo(b!.height, 0);
  }
  column.style.inlineSize = "";
});
