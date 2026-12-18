import { describe, expect, it } from "vitest";
import {
  IPC_BODY_LIMIT_BYTES,
  IPC_PIECE_UNITS,
  IPC_SAFE_BODY_BYTES,
  IpcPayloadTooLargeError,
  assertIpcPayload,
  fitsIpcLimit,
  ipcPayloadBytes,
  ipcTextPieces,
} from "./payload-limit";

describe("ipcPayloadBytes", () => {
  it("counts the JSON text in UTF-8 bytes", () => {
    expect(ipcPayloadBytes({ a: "x" })).toBe(JSON.stringify({ a: "x" }).length);
    expect(ipcPayloadBytes({ a: "é" })).toBe(new TextEncoder().encode('{"a":"é"}').length);
    expect(ipcPayloadBytes({ a: "😀" })).toBe(new TextEncoder().encode('{"a":"😀"}').length);
  });

  it("counts a lone surrogate as three bytes like the encoder does", () => {
    const text = JSON.stringify({ a: "\ud800" });
    expect(ipcPayloadBytes({ a: "\ud800" })).toBe(new TextEncoder().encode(text).length);
  });

  it("counts binary arguments as they are", () => {
    expect(ipcPayloadBytes(new Uint8Array(1234))).toBe(1234);
    expect(ipcPayloadBytes(new ArrayBuffer(99))).toBe(99);
  });

  it("treats missing arguments as an empty object", () => {
    expect(ipcPayloadBytes(undefined)).toBe(2);
  });
});

describe("assertIpcPayload", () => {
  it("accepts a body under the safe ceiling", () => {
    expect(fitsIpcLimit({ text: "a".repeat(1000) })).toBe(true);
    expect(() => assertIpcPayload("mail_send", { text: "a" })).not.toThrow();
  });

  it("refuses a body over the safe ceiling with the command named", () => {
    const args = { dataBase64: "A".repeat(IPC_BODY_LIMIT_BYTES) };
    expect(fitsIpcLimit(args)).toBe(false);
    expect(() => assertIpcPayload("calendar_invitation_parse", args)).toThrow(
      IpcPayloadTooLargeError,
    );
    try {
      assertIpcPayload("calendar_invitation_parse", args);
    } catch (error) {
      expect(error).toBeInstanceOf(IpcPayloadTooLargeError);
      expect((error as IpcPayloadTooLargeError).command).toBe("calendar_invitation_parse");
      expect((error as IpcPayloadTooLargeError).limit).toBe(IPC_SAFE_BODY_BYTES);
    }
  });

  it("keeps the safe ceiling under the host's hard limit", () => {
    expect(IPC_SAFE_BODY_BYTES).toBeLessThan(IPC_BODY_LIMIT_BYTES);
  });
});

describe("ipcTextPieces", () => {
  it("returns no pieces for empty text", () => {
    expect(ipcTextPieces("")).toEqual([]);
  });

  it("joins back to the input and keeps each piece within one command", () => {
    const text = "abcdef".repeat(20_000);
    const pieces = ipcTextPieces(text);
    expect(pieces.join("")).toBe(text);
    expect(pieces.length).toBeGreaterThan(1);
    for (const piece of pieces) {
      expect(piece.length).toBeLessThanOrEqual(IPC_PIECE_UNITS);
      expect(fitsIpcLimit({ piece })).toBe(true);
    }
  });

  it("never splits a surrogate pair", () => {
    const text = "😀".repeat(10);
    const pieces = ipcTextPieces(text, 3);
    expect(pieces.join("")).toBe(text);
    for (const piece of pieces) {
      expect(piece.charCodeAt(piece.length - 1) & 0xfc00).not.toBe(0xd800);
    }
  });

  it("refuses a piece size that cannot hold a pair", () => {
    expect(() => ipcTextPieces("abc", 1)).toThrow(RangeError);
  });
});
