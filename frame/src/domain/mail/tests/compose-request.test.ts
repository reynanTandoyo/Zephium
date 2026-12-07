import { expect, test } from "vitest";
import { ComposeRequest, cutToBytes, MAX_COMPOSE_TEXT_BYTES } from "../compose-request.svelte";

const bytes = (text: string) => new TextEncoder().encode(text).byteLength;

test("a set text waits until it is taken, and taking it leaves none", () => {
  const request = new ComposeRequest();
  expect(request.pending()).toBeNull();
  expect(request.take()).toBeNull();

  request.set({ text: "Thanks, Friday works." });
  expect(request.pending()).toBe("Thanks, Friday works.");
  expect(request.pending()).toBe("Thanks, Friday works.");

  expect(request.take()).toBe("Thanks, Friday works.");
  expect(request.pending()).toBeNull();
  expect(request.take()).toBeNull();
});

test("a second set replaces the first before it is taken", () => {
  const request = new ComposeRequest();
  request.set({ text: "first draft" });
  request.set({ text: "second draft" });
  expect(request.take()).toBe("second draft");
  expect(request.take()).toBeNull();
});

test("text is cut at 24 KiB of UTF-8", () => {
  const request = new ComposeRequest();
  request.set({ text: "a".repeat(MAX_COMPOSE_TEXT_BYTES + 10) });
  expect(request.take()).toHaveLength(MAX_COMPOSE_TEXT_BYTES);
  expect(MAX_COMPOSE_TEXT_BYTES).toBe(24 * 1024);
});

test("text that fits is kept whole", () => {
  const text = "b".repeat(MAX_COMPOSE_TEXT_BYTES);
  expect(cutToBytes(text, MAX_COMPOSE_TEXT_BYTES)).toBe(text);
});

test("the cut counts bytes, so two-byte characters stop at the limit", () => {
  // Half the limit in "é" (two bytes each) is exactly 24 KiB of UTF-8.
  const text = "é".repeat(MAX_COMPOSE_TEXT_BYTES / 2);
  const cut = cutToBytes(text, MAX_COMPOSE_TEXT_BYTES);
  expect(bytes(cut)).toBe(MAX_COMPOSE_TEXT_BYTES);
  expect(cut).toBe(text);
  expect(cutToBytes(text + "é", MAX_COMPOSE_TEXT_BYTES)).toBe(text);
});

test("a character is never split by the cut", () => {
  // One ASCII byte short of the limit: the two-byte "é" after it does not fit whole.
  const text = "a".repeat(MAX_COMPOSE_TEXT_BYTES - 1) + "é" + "x";
  const cut = cutToBytes(text, MAX_COMPOSE_TEXT_BYTES);
  expect(cut).toBe("a".repeat(MAX_COMPOSE_TEXT_BYTES - 1));
  expect(bytes(cut)).toBeLessThanOrEqual(MAX_COMPOSE_TEXT_BYTES);
});

test("a four-byte character is kept whole or left out, never half", () => {
  const emoji = "😀";
  const text = "a".repeat(MAX_COMPOSE_TEXT_BYTES - 3) + emoji;
  const cut = cutToBytes(text, MAX_COMPOSE_TEXT_BYTES);
  expect(cut).toBe("a".repeat(MAX_COMPOSE_TEXT_BYTES - 3));
  expect(cutToBytes(text, MAX_COMPOSE_TEXT_BYTES + 4)).toBe(text);
});
