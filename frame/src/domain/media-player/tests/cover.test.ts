import { describe, expect, it } from "vitest";
import { COVER_SIDE, decodeCover } from "../cover";

const BYTES = COVER_SIDE * COVER_SIDE * 4;

function encode(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

describe("decodeCover", () => {
  it("round-trips an exact 64x64 raster", () => {
    const raster = Uint8Array.from({ length: BYTES }, (_, index) => index % 251);
    const encoded = encode(raster);
    expect(encoded).toHaveLength(21848);
    const decoded = decodeCover(encoded);
    expect(decoded).toBeInstanceOf(Uint8ClampedArray);
    expect(decoded).toHaveLength(BYTES);
    expect(Array.from(decoded!.slice(0, 8))).toEqual(Array.from(raster.slice(0, 8)));
    expect(decoded![BYTES - 1]).toBe(raster[BYTES - 1]);
  });

  it("refuses anything but the exact length and valid base64", () => {
    expect(decodeCover(encode(new Uint8Array(BYTES - 4)))).toBeNull();
    expect(decodeCover(encode(new Uint8Array(BYTES + 4)))).toBeNull();
    expect(decodeCover("!".repeat(21848))).toBeNull();
    expect(decodeCover(null)).toBeNull();
    expect(decodeCover(undefined)).toBeNull();
    expect(decodeCover("")).toBeNull();
  });
});
