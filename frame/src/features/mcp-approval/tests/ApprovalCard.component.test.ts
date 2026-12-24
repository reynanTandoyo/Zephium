import "$styles/global.css";
import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import * as runtime from "$shared/i18n/runtime";
import type { McpServerApprovalV1, McpServerDecisionV1 } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import ApprovalCard from "../components/ApprovalCard.svelte";

const native = vi.hoisted(() => ({
  approvals: vi.fn<() => Promise<McpServerApprovalV1[]>>(),
  decide: vi.fn<(decision: McpServerDecisionV1) => Promise<boolean>>(),
  stopAll: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mcpServerApprovals: native.approvals,
    mcpServerDecide: native.decide,
    mcpServerStopAll: native.stopAll,
  });
});

const BODY = '<img src="x" onerror="alert(1)"><b>Hello</b>\nSecond line';

const request = (id: string, extra: Partial<McpServerApprovalV1> = {}): McpServerApprovalV1 => ({
  id,
  app_label: "Claude Code",
  area: "calendar",
  risk: "outward",
  label: `Delete event ${id}`,
  rows: [
    { label: "Title", value: "<i>Dentist</i>" },
    { label: "When", value: "Friday 10:00" },
  ],
  body: BODY,
  expires_in_ms: 120_000,
  ...extra,
});

// Answers in the first half second after a request appears are ignored.
const settle = () => new Promise((resolve) => setTimeout(resolve, 550));

beforeEach(() => {
  vi.clearAllMocks();
  native.approvals.mockResolvedValue([request("a")]);
  native.decide.mockResolvedValue(true);
});

async function show() {
  const onclose = vi.fn();
  const screen = await render(ApprovalCard, { onclose });
  await expect.element(screen.getByRole("alertdialog")).toBeVisible();
  return { screen, onclose };
}

test("shows the app, the label, the rows and the body as plain text", async () => {
  const { screen, onclose } = await show();
  const card = screen.getByRole("alertdialog");
  await expect.element(card).toHaveAccessibleName("Claude Code wants to delete event a");
  await expect.element(screen.getByText("Area: Calendar")).toBeVisible();
  const cells = [...card.element().querySelectorAll("dt, dd")].map((cell) => cell.textContent);
  expect(cells).toEqual(["Title", "<i>Dentist</i>", "When", "Friday 10:00"]);
  const body = card.element().querySelector<HTMLElement>("[data-mcp-approval-body]")!;
  expect(body.textContent).toBe(BODY);
  expect(card.element().querySelector("img, b, i")).toBeNull();
  expect(getComputedStyle(body).whiteSpace).toBe("pre-wrap");
  expect(onclose).not.toHaveBeenCalled();
});

test("a request without a body shows no body", async () => {
  native.approvals.mockResolvedValue([request("a", { body: null })]);
  const { screen } = await show();
  await expect.element(screen.getByText("Exactly this will be used:")).not.toBeInTheDocument();
});

test("a very long request scrolls inside and keeps the buttons within the window", async () => {
  native.approvals.mockResolvedValue([
    request("a", {
      body: "line\n".repeat(400),
      rows: Array.from({ length: 60 }, (_, at) => ({ label: `Row ${at}`, value: "value" })),
    }),
  ]);
  const { screen } = await show();
  const card = screen.getByRole("alertdialog").element();
  expect(card.getBoundingClientRect().height).toBeLessThanOrEqual(720);
  const body = card.querySelector<HTMLElement>("[data-mcp-approval-body]")!;
  expect(body.getBoundingClientRect().height).toBeLessThanOrEqual(240);
});

test("Deny has the focus, and nothing within the first half second is an answer", async () => {
  const { screen } = await show();
  const deny = screen.getByRole("button", { name: "Deny" });
  const approve = screen.getByRole("button", { name: "Approve" });
  await expect.element(deny).toHaveFocus();
  // Start the half second again, so a slow test host cannot use it up.
  window.dispatchEvent(new FocusEvent("focus"));
  (approve.element() as HTMLButtonElement).click();
  (deny.element() as HTMLButtonElement).click();
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true }));
  expect(native.decide).not.toHaveBeenCalled();
});

test("Escape denies", async () => {
  await show();
  await settle();
  await userEvent.keyboard("{Escape}");
  expect(native.decide).toHaveBeenCalledExactlyOnceWith({ id: "a", approve: false });
});

test("Approve approves", async () => {
  const { screen } = await show();
  await settle();
  await screen.getByRole("button", { name: "Approve" }).click();
  expect(native.decide).toHaveBeenCalledExactlyOnceWith({ id: "a", approve: true });
});

test("the next request replaces the card and starts over", async () => {
  native.approvals.mockResolvedValue([request("a"), request("b")]);
  const { screen, onclose } = await show();
  await expect.element(screen.getByText("+1 waiting")).toBeVisible();
  await settle();
  (screen.getByRole("button", { name: "Approve" }).element() as HTMLElement).focus();

  emitNativeEvent("mcpServerApprovals", [request("b")]);
  await expect
    .element(screen.getByRole("alertdialog"))
    .toHaveAccessibleName("Claude Code wants to delete event b");
  await expect.element(screen.getByText("+1 waiting")).not.toBeInTheDocument();
  await expect.element(screen.getByRole("button", { name: "Deny" })).toHaveFocus();
  expect(onclose).not.toHaveBeenCalled();

  await settle();
  await screen.getByRole("button", { name: "Deny" }).click();
  expect(native.decide).toHaveBeenCalledExactlyOnceWith({ id: "b", approve: false });
});

test("closes when nothing waits any more, and when nothing waited at all", async () => {
  const { onclose } = await show();
  emitNativeEvent("mcpServerApprovals", []);
  await expect.poll(() => onclose.mock.calls.length).toBe(1);

  native.approvals.mockResolvedValue([]);
  const empty = vi.fn();
  await render(ApprovalCard, { onclose: empty });
  await expect.poll(() => empty.mock.calls.length).toBe(1);
});

test("an answer that did not get through says so without moving the buttons", async () => {
  native.decide.mockResolvedValue(false);
  const { screen, onclose } = await show();
  await settle();
  const deny = screen.getByRole("button", { name: "Deny" });
  const before = deny.element().getBoundingClientRect().top;
  await deny.click();
  await expect.element(screen.getByRole("alert")).toBeVisible();
  expect(deny.element().getBoundingClientRect().top).toBe(before);
  expect(onclose).not.toHaveBeenCalled();
});

test("Stop all AI apps stops them", async () => {
  const { screen } = await show();
  await settle();
  await screen.getByRole("button", { name: "Stop all AI apps" }).click();
  expect(native.stopAll).toHaveBeenCalledOnce();
  expect(native.decide).not.toHaveBeenCalled();
});

const LONG_ADDRESS = `${"a".repeat(200)}@example.com`;

const email = (body: string): McpServerApprovalV1 =>
  request("a", {
    area: "mail",
    label: "Send this email",
    rows: [
      { label: "Subject", value: "Hello" },
      { label: "Cc", value: "bob@example.org" },
      { label: "To", value: LONG_ADDRESS },
      { label: "From", value: "me@example.net" },
      { label: "In reply to", value: "Lunch" },
    ],
    body,
  });

test("an email shows From, To, Cc, Subject in order and the body literally", async () => {
  native.approvals.mockResolvedValue([email("<b>Hi</b>")]);
  const { screen } = await show();
  const card = screen.getByRole("alertdialog").element();
  const header = card.querySelector<HTMLElement>("[data-mcp-approval-email]")!;
  const names = [...header.querySelectorAll("dt")].map((cell) => cell.textContent);
  expect(names).toEqual(["From", "To", "Cc", "Subject"]);
  const subject = [...header.querySelectorAll("dd")].at(-1)!;
  expect(subject.textContent).toBe("Hello");
  expect(getComputedStyle(subject).fontWeight).toBe("600");
  await expect.element(screen.getByText("In reply to")).toBeVisible();
  const body = card.querySelector<HTMLElement>("[data-mcp-approval-body]")!;
  expect(body.textContent).toBe("<b>Hi</b>");
  expect(body.querySelector("b")).toBeNull();
  expect(getComputedStyle(body).borderTopStyle).toBe("solid");
  expect(header.scrollWidth).toBeLessThanOrEqual(header.clientWidth);
});

test("a 20 000 character body scrolls inside its box", async () => {
  native.approvals.mockResolvedValue([email("word ".repeat(4000))]);
  const { screen } = await show();
  const card = screen.getByRole("alertdialog").element();
  const body = card.querySelector<HTMLElement>("[data-mcp-approval-body]")!;
  expect(body.scrollHeight).toBeGreaterThan(body.clientHeight);
  expect(body.getBoundingClientRect().height).toBeLessThanOrEqual(240);
  expect(card.getBoundingClientRect().height).toBeLessThanOrEqual(720);
});

test("an email fits the 420px window in German", async () => {
  const original = runtime.getLocale;
  runtime.overwriteGetLocale(() => "de" as typeof runtime.baseLocale);
  try {
    native.approvals.mockResolvedValue([email("Hallo")]);
    const { screen } = await show();
    const card = screen.getByRole("alertdialog").element() as HTMLElement;
    card.style.inlineSize = "420px";
    expect(card.scrollWidth).toBeLessThanOrEqual(card.clientWidth);
    const right = card.getBoundingClientRect().right;
    for (const element of card.querySelectorAll("dd, footer button")) {
      expect(element.getBoundingClientRect().right).toBeLessThanOrEqual(right);
    }
  } finally {
    runtime.overwriteGetLocale(original);
  }
});
