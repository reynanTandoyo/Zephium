import { describe, expect, test } from "vitest";
import { Ecc, QrCode, qrSvgPath } from "./index";

describe("QR code generator (Project Nayuki)", () => {
  test("encodes 'Hello, world!' at ECC LOW as version 1 (21x21) with valid finder and timing patterns", () => {
    const qr = QrCode.encodeText("Hello, world!", Ecc.LOW);
    expect(qr.version).toBe(1);
    expect(qr.size).toBe(21);

    // Top-left 7x7 finder pattern border is dark, inner 5x5 ring is light, center 3x3 is dark.
    for (let i = 0; i < 7; i++) {
      expect(qr.getModule(i, 0)).toBe(true);
      expect(qr.getModule(i, 6)).toBe(true);
      expect(qr.getModule(0, i)).toBe(true);
      expect(qr.getModule(6, i)).toBe(true);
    }
    expect(qr.getModule(3, 3)).toBe(true);
    expect(qr.getModule(1, 1)).toBe(false);

    // Timing patterns on row 6 and column 6 alternate starting with dark at (6, 8) / (8, 6).
    expect(qr.getModule(8, 6)).toBe(true);
    expect(qr.getModule(9, 6)).toBe(false);
    expect(qr.getModule(10, 6)).toBe(true);

    // Dark module is always set at (8, 4 * version + 9) = (8, 13).
    expect(qr.getModule(8, 13)).toBe(true);
  });

  test("encodes numeric and alphanumeric strings into compact version 1", () => {
    const num = QrCode.encodeText("0123456789", Ecc.HIGH);
    expect(num.version).toBe(1);
    const alpha = QrCode.encodeText("HELLO WORLD", Ecc.QUARTILE);
    expect(alpha.version).toBe(1);
  });

  test("qrSvgPath returns SVG path for https URL and null for empty or oversized input", () => {
    const svg = qrSvgPath("https://example.com/path?a=1&b=2");
    expect(svg).not.toBeNull();
    expect(svg!.size).toBeGreaterThanOrEqual(21);
    expect(svg!.path).toContain("M0,0h1v1h-1z");

    expect(qrSvgPath("")).toBeNull();
    expect(qrSvgPath("x".repeat(4000))).toBeNull();
  });
});
